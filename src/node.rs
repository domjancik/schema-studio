//! A remote publication stays independent from the local, capture-only editor.
//! Check out a revision to edit, then explicitly send one guarded transaction.
use crate::*;
use schema_rs::runtime::Published;
mod archive;
mod http;
mod pairing;
mod panel;
mod preview;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod sharing;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq)]
enum Request {
    Discover,
    Pair,
    Output,
    Catalog,
    Recipes,
    Revoke,
    Login,
    Logout,
    Capabilities,
    Devices,
    State,
    Send,
    Probe,
    Begin,
    Update,
    Renew,
    Cancel,
    Commit,
    Capture,
    Manage(archive::Route, bool),
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Access {
    #[default]
    Open,
    Pair,
    Portal,
    Engine,
}

#[derive(Default, Deserialize)]
struct Capabilities {
    #[serde(default)]
    scene_editing: Option<bool>,
    #[serde(default)]
    network_output: Option<bool>,
    #[serde(default)]
    usb_output: Option<bool>,
}
impl Capabilities {
    fn capture(&self) -> bool {
        self.network_output == Some(false) && self.usb_output == Some(false)
    }
}
struct Checkout {
    project: Project,
    revision: u64,
}
impl Checkout {
    // Only the local preview forces output off. Never diff that flag into a command.
    fn local_project(&self) -> Project {
        let mut local = self.project.clone();
        local.output.enabled = false;
        local
    }
    fn differs(&self, project: &Project) -> bool {
        if self.project.output.enabled {
            self.local_project() != *project
        } else {
            self.project != *project
        }
    }
}
struct Proposal {
    serial: u64,
    revision: u64,
    body: String,
    details: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Connection {
    pub address: String,
    active: bool,
    access: Access,
    credential: String,
    pairing_pin: String,
    scanned: bool,
    host_output: Option<bool>,
    // Ephemeral, per pairing. Only share compatible recipe IDs and the node's order.
    catalog: Option<BTreeMap<String,Value>>,
    recipes: BTreeSet<String>,
    cooldown: f64,
    http: http::Http,
    pending: Option<Request>,
    capabilities: Capabilities,
    pub(crate) devices: crate::transport::Devices,
    latest: Option<Published>,
    last_ok: f64,
    next: f64,
    failures: u32,
    pub notice: String,
    error: String,
    checkout: Option<Checkout>,
    changes: Option<(u64, u64, bool)>,
    proposal: Option<Proposal>,
    sending: Option<Project>,
    expected: Option<Checkout>,
    confirm_pull: Option<(u64, u64)>,
    preview: preview::Preview,
    archive: archive::Archive,
    compact: bool,
    following: Option<u64>,
    incoming: bool,
    swatches: Vec<Option<u32>>,
}

fn endpoint(raw: &str) -> Result<String, String> {
    let raw = raw.trim().trim_end_matches('/');
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .ok_or("Start the address with http:// or https://")?;
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty()
        || raw.len() > 2048
        || !raw.is_ascii()
        || raw
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "@?#\\".contains(c))
        || authority.contains('%')
        || rest.split('/').any(|part| matches!(part, "." | ".."))
    {
        return Err("Use a node URL without credentials, spaces or query".into());
    }
    let port = if authority.starts_with('[') {
        let (ip, suffix) = authority[1..]
            .split_once(']')
            .ok_or("Invalid IPv6 address")?;
        ip.parse::<std::net::Ipv6Addr>()
            .map_err(|_| "Invalid IPv6 address")?;
        if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':').ok_or("Invalid port")?)
        }
    } else {
        let (host, port) = authority
            .split_once(':')
            .map_or((authority, None), |(h, p)| (h, Some(p)));
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        {
            return Err("Invalid node host".into());
        }
        port
    };
    if port.is_some_and(|s| {
        !s.bytes().all(|b| b.is_ascii_digit()) || s.parse::<u16>().unwrap_or(0) == 0
    }) {
        return Err("Port must be 1–65535".into());
    }
    Ok(raw.strip_suffix("/api").unwrap_or(raw).to_owned())
}

impl Connection {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn diagnostics(&self) -> Value {
        json!({"status":self.badge().0,"revision":self.latest.as_ref().map(|f|f.snapshot.revision),"frame":self.latest.as_ref().map(|f|f.snapshot.frame),"message":self.notice,"error":self.error,"write":self.writable()&&self.ready(),"dirty":self.has_changes(),"editing":self.editing(),"preview":self.preview_status(),"supported":self.preview.supported,"recipes":self.recipes.len()})
    }
    fn ready(&self) -> bool {
        self.active
            && self.latest.is_some()
            && self.failures == 0
            && self.sending.is_none()
            && self.expected.is_none()
            && (self.previewing() || now() - self.last_ok < 7.)
    }
    pub fn badge(&self) -> (&'static str, u32) {
        if !self.active && !self.error.is_empty() {
            ("Denied", GOLD)
        } else if !self.active {
            ("Local", DIM)
        } else if matches!(
            self.pending,
            Some(Request::Login | Request::Discover | Request::Pair)
        ) {
            ("Signing in", BLUE)
        } else if matches!(self.pending, Some(Request::Logout | Request::Revoke)) {
            ("Signing out", DIM)
        } else if self.failures > 0 {
            ("Retrying", GOLD)
        } else if self.sending.is_some() || self.expected.is_some() {
            ("Sending", BLUE)
        } else if self.ready() {
            ("Connected", MINT)
        } else {
            ("Connecting", BLUE)
        }
    }
    pub fn configure(&mut self, address: &str) -> Result<(), String> {
        if self.active {
            return Err("Disconnect before changing address".into());
        }
        self.address = address.trim().to_owned();
        self.scanned = false;
        self.notice.clear();
        self.error.clear();
        Ok(())
    }
    fn stop(&mut self) {
        self.http.cancel();
        let address = std::mem::take(&mut self.address);
        *self = Self {
            address,
            access: self.access,
            scanned: self.scanned,
            cooldown: self.cooldown,
            ..Default::default()
        };
    }
    fn start(&mut self, kind: Request, body: String) {
        if self.pending == Some(Request::Devices) && kind != Request::Devices {
            self.devices = crate::transport::Devices::Unavailable("Scan interrupted · retry");
        }
        let path = match kind {
            Request::Discover | Request::Pair => "api/remote/login",
            Request::Revoke => "api/remote/logout",
            Request::Output => "api/remote/output",
            Request::Catalog => "api/catalog",
            Request::Recipes => "api/recipes",
            Request::Login => "login",
            Request::Logout => "portal/logout",
            Request::Capabilities => "api/capabilities",
            Request::Devices => "api/output/devices",
            Request::State if self.compact => "api/state/compact",
            Request::State => "api/state",
            Request::Send => "api/command",
            Request::Probe
            | Request::Begin
            | Request::Update
            | Request::Renew
            | Request::Cancel
            | Request::Commit
            | Request::Capture => "api/preview",
            Request::Manage(route, _) => route.path(),
        };
        self.pending = Some(kind);
        self.http.start(http::Job {
            url: format!("{}/{path}", self.address),
            body,
            kind,
            access: self.access,
            credential: self.credential.clone(),
        });
    }
    fn check_address(&self) -> Result<String, String> {
        if self.active {
            return Err("Already connected".into());
        }
        if now() < self.cooldown {
            return Err("Too many attempts. Wait before retrying.".into());
        }
        let address = endpoint(&self.address)?;
        #[cfg(target_arch = "wasm32")]
        if self.access == Access::Portal && !http::same_origin(&address) {
            return Err(
                "Portal PIN requires the Windows app or Schéma Studio served by the node.".into(),
            );
        }
        Ok(address)
    }
    fn connect(&mut self) -> Result<(), String> {
        self.authenticate(String::new())
    }
    fn authenticate(&mut self, secret: String) -> Result<(), String> {
        let address = self.check_address()?;
        match self.access {
            Access::Pair if secret.len() == 4 && secret.bytes().all(|b| b.is_ascii_digit()) => {}
            Access::Pair if self.scanned => return Err("Enter the four-digit pairing PIN".into()),
            Access::Pair
                if !(16..=512).contains(&secret.len())
                    || !secret.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                return Err("Enter a four-digit PIN or the node token".into());
            }
            Access::Pair if address.starts_with("http://") => {
                return Err("Use trusted HTTPS when pairing with a long-lived token".into());
            }
            Access::Portal
                if !matches!(secret.len(), 4 | 6)
                    || !secret.bytes().all(|v| v.is_ascii_digit()) =>
            {
                return Err("Enter the 4 or 6 digits on the device.".into());
            }
            Access::Engine
                if secret.is_empty()
                    || secret.len() > 1024
                    || !secret.bytes().all(|v| v.is_ascii_graphic()) =>
            {
                return Err("Enter the engine PIN or token without spaces.".into());
            }
            Access::Open if !secret.is_empty() => {
                return Err("Select a sign-in method first.".into());
            }
            _ => {}
        }
        self.stop();
        self.address = address;
        self.active = true;
        self.compact = true;
        if self.access == Access::Pair {
            self.pairing_pin = secret;
            self.start(Request::Discover, String::new());
        } else if self.access == Access::Portal {
            self.start(Request::Login, secret)
        } else {
            self.credential = secret;
            self.start(Request::Capabilities, String::new())
        }
        Ok(())
    }
    fn disconnect(&mut self) {
        self.devices = Default::default();
        if self.access == Access::Pair && self.active && !self.credential.is_empty() {
            self.http.cancel();
            self.latest = None;
            self.following = None;
            self.proposal = None;
            self.start(Request::Revoke, "{}".into());
        } else if self.access == Access::Portal
            && self.active
            && self.pending != Some(Request::Login)
        {
            self.http.cancel();
            self.following = None;
            self.latest = None;
            self.proposal = None;
            self.start(Request::Logout, String::new());
        } else {
            self.stop()
        }
    }
    fn failed(&mut self, reason: &str) {
        self.archive.edit();
        self.preview.confirm = None;
        self.following = None;
        self.incoming = false;
        self.failures = (self.failures + 1).min(5);
        self.next = now() + f64::from(1u32 << (self.failures - 1));
        self.error = reason.into();
        self.confirm_pull = None;
        self.proposal = None;
    }
    pub(crate) fn devices_remote(&self) -> bool {
        self.active
    }
    pub(crate) fn scan_devices(&mut self) {
        use crate::transport::Devices;
        if self.devices.busy() {
            return;
        }
        self.devices = if self.access == Access::Pair && self.active {
            Devices::Unavailable("Hardware stays on the host")
        } else if !self.active {
            Devices::local()
        } else if self.previewing() {
            Devices::Unavailable("Scan after live preview")
        } else if !self.ready() {
            Devices::Unavailable("Node not ready · retry")
        } else {
            Devices::Queued
        };
    }
    pub(crate) fn tick(&mut self) {
        if !self.active {
            return;
        }
        if let Some(kind) = self.pending {
            let Some(http::Reply(code, text)) = self.http.poll() else {
                return;
            };
            self.pending = None;
            self.receive(kind, code, &text);
        }
        self.flush_gain();
        if self.pending.is_none() && matches!(self.devices, crate::transport::Devices::Queued) {
            if self.ready() && !self.previewing() {
                self.devices = crate::transport::Devices::Reading;
                self.start(Request::Devices, String::new());
            } else {
                self.devices = crate::transport::Devices::Unavailable("Node busy · retry");
            }
        }
        if self.active && !self.previewing() && self.pending.is_none() && now() >= self.next {
            self.start(
                if self.access == Access::Pair {
                    Request::Output
                } else if self.failures > 0 && self.access != Access::Portal {
                    Request::Capabilities
                } else {
                    Request::State
                },
                String::new(),
            );
        }
    }
    fn receive(&mut self, kind: Request, code: u16, text: &str) {
        if kind == Request::Devices {
            // A restricted or older discovery endpoint does not end a state session.
            self.devices = crate::transport::Devices::remote(code, text);
            return;
        }
        if matches!(kind, Request::Discover | Request::Pair | Request::Revoke)
            || (kind == Request::Output && !matches!(code, 401 | 403 | 429))
        {
            self.pair_reply(kind, code, text);
            return;
        }
        if kind == Request::Logout {
            self.stop();
            if code != 200 {
                self.notice = "Disconnected. Portal logout unconfirmed.".into()
            }
            return;
        }
        if kind == Request::Login && code == 200 {
            // Only the desktop client holds the HttpOnly session cookie here.
            self.credential = text.into();
            self.start(Request::Probe, String::new());
            return;
        }
        if kind == Request::Probe {
            self.preview.probe(code, text);
            self.start(
                if self.access == Access::Pair {
                    Request::Catalog
                } else {
                    Request::State
                },
                String::new(),
            );
            return;
        }
        if kind == Request::Login || matches!(code, 401 | 403 | 429) {
            let had_session = self.latest.is_some();
            let was_preview = self.previewing();
            self.stop();
            if code == 429 {
                self.cooldown = now() + 60.;
            }
            self.error = match (code, self.access) {
                _ if kind == Request::Commit => {
                    "Commit unconfirmed. Reconnect and check the project."
                }
                _ if was_preview => "Access lost. Preview will expire on the node.",
                (429, _) => "Too many attempts. Wait one minute (429).",
                (_, _) if kind == Request::Send => "Edit refused. Reconnect and pull to review.",
                (401 | 403, Access::Open) => {
                    "Access refused. Choose Portal PIN or Engine for a protected node."
                }
                (401 | 403, Access::Pair) => "Pairing expired or revoked. Enter the current PIN.",
                (401, Access::Engine) => "Engine PIN or token rejected (401).",
                (403, Access::Engine) => {
                    "Engine refused access. Check the token and editor origin (403)."
                }
                (401, Access::Portal) if kind == Request::Login => "Incorrect portal PIN (401).",
                (403, Access::Portal) if kind == Request::Login => {
                    "Portal rejected the origin or login challenge (403)."
                }
                (401 | 403, Access::Portal) if had_session => {
                    "Portal session expired or revoked. Sign in again."
                }
                (401 | 403, Access::Portal) => {
                    "Portal session rejected. Check cookie and node access."
                }
                (0, _) => "Sign-in failed. Check the address and connection.",
                (400, _) => "Portal rejected the login form (400).",
                _ => "Portal login unavailable. Check the address or select Engine.",
            }
            .into();
            return;
        }
        if kind == Request::Catalog {
            // Older hosts may omit these optional endpoints. Preserve the session.
            self.catalog = (code==200).then(||serde_json::from_str::<Vec<Value>>(text).ok()).flatten()
                .map(|rows| rows.into_iter().filter_map(|mut row| {
                    let key=row["key"].as_str()?.to_owned();
                    let mut targets = row.get_mut("driver_targets")?.take();
                    if row["parameter_prefix"] == "param." && row["parameter_target"].is_object() {
                        targets.as_object_mut()?.insert("param.".into(), row["parameter_target"].take());
                    }
                    Some((key, targets))
                }).collect());
            self.start(if self.catalog.is_some() {Request::Recipes} else {Request::Output},String::new());
            return;
        }
        if kind == Request::Recipes {
            self.recipes.clear();
            if code==200 && let Ok(data)=serde_json::from_str::<Value>(text) && data["version"]==1
                && let Some(list)=data["recipes"].as_array() {
                for item in list {
                    if let Some(id)=item["id"].as_str()
                        && let Ok(root)=schema_rs::recipes::instantiate(id)
                        && item["root"]==json!(root) {
                        self.recipes.insert(id.to_owned());
                    }
                }
            }
            self.start(Request::Output,String::new());
            return;
        }
        if let Request::Manage(route, write) = kind {
            self.manage_reply(route, write, code, text);
            return;
        }
        if matches!(
            kind,
            Request::Begin
                | Request::Capture
                | Request::Renew
                | Request::Update
                | Request::Cancel
                | Request::Commit
        ) {
            self.preview_reply(kind, code, text);
            return;
        }
        if kind == Request::Send {
            let project = self.sending.take().unwrap();
            let revision = serde_json::from_str::<Value>(text)
                .ok()
                .and_then(|v| v["revision"].as_u64());
            if let (200, Some(revision)) = (code, revision) {
                self.expected = Some(Checkout { project, revision });
                self.notice = "Verifying node revision…".into();
            } else {
                self.checkout = None;
                self.notice = match code {
                    409 | 412 => "Revision conflict. Pull the latest project.",
                    0 | 200 | 500..=599 => "Send unconfirmed. Check node before retrying.",
                    _ => "Node rejected edit. Pull before retrying.",
                }
                .into();
            }
            self.next = 0.;
            return;
        }
        if kind == Request::Capabilities && matches!(code, 200 | 404 | 405 | 501) {
            self.capabilities = if code == 200 {
                serde_json::from_str(text).unwrap_or_default()
            } else {
                Default::default()
            };
            self.start(
                if matches!(self.access, Access::Engine | Access::Pair) {
                    Request::Probe
                } else {
                    Request::State
                },
                String::new(),
            );
            return;
        }
        if kind == Request::State && self.compact && matches!(code, 404 | 405 | 501) {
            self.compact = false;
            self.start(Request::State, String::new());
            return;
        }
        if code != 200 {
            self.failed(&match code {
                #[cfg(target_arch = "wasm32")]
                0 => "Cannot reach node. Allow local network access, check the Studio origin on the node, or use trusted HTTPS.".into(),
                #[cfg(not(target_arch = "wasm32"))]
                0 => "Unreachable. Check URL, TLS and browser access.".into(),
                413 => "Invalid or oversized response (16 MiB limit)".into(),
                _ => format!("Node returned HTTP {code}"),
            });
            return;
        }
        let Ok(frame) = serde_json::from_str::<Published>(text) else {
            self.failed("Incompatible node state");
            return;
        };
        if frame.project.validate().is_err() {
            self.failed("Unsupported or invalid node project");
            return;
        }
        let revision = frame.snapshot.revision;
        if self.archive.metadata_revision.take() == Some(revision)
            && let Some(b) = self.checkout.as_mut()
            && b.project == frame.project
            && b.revision.checked_add(1) == Some(revision)
        {
            b.revision = revision;
        }
        self.archive.observe(revision);
        if let Some(sent) = self.expected.take() {
            if sent.revision == revision && sent.project == frame.project {
                self.notice = format!("Verified on node · revision {revision}");
                self.checkout = Some(sent)
            } else {
                self.checkout = None;
                self.notice = "State differs after send. Pull to review.".into()
            }
        }
        if self
            .checkout
            .as_ref()
            .is_some_and(|b| b.revision != revision || b.project != frame.project)
        {
            self.incoming = self.following.is_some()
                && self
                    .checkout
                    .as_ref()
                    .is_some_and(|b| revision > b.revision && b.project.name == frame.project.name);
            if !self.incoming {
                self.following = None
            }
            self.checkout = None;
            self.preview.confirm = None;
            self.proposal = None;
            self.notice =
                "Node changed. Your edits are local. Reopen the latest revision to continue."
                    .into();
        }
        if self.confirm_pull.is_some_and(|(_, rev)| rev != revision) {
            self.confirm_pull = None
        }
        self.swatches = frame
            .snapshot
            .fixtures
            .iter()
            .map(|item| {
                let capture =
                    crate::capture::Light::read(&frame.project, &frame.snapshot, item, None);
                capture.captured.then(|| {
                    let [r, g, b] = capture.rgb.first().copied().unwrap_or_default();
                    u32::from_be_bytes([0, r, g, b])
                })
            })
            .collect();
        self.latest = Some(frame);
        self.last_ok = now();
        self.next = self.last_ok + 0.5 + (text.len() as f64 / 500_000.).min(5.);
        self.failures = 0;
        self.error.clear();
    }
    pub(crate) fn signed_in(&self) -> bool {
        self.active && self.access != Access::Open && self.latest.is_some()
    }
    fn writable(&self) -> bool {
        let Some(frame) = self.latest.as_ref() else {
            return false;
        };
        // The device portal and stock API expose /api/command without a
        // capabilities route. An explicit read-only declaration still wins.
        match self.access {
            Access::Open => {
                self.capabilities.scene_editing == Some(true)
                    && self.capabilities.capture()
                    && !frame.project.output.enabled
            }
            Access::Pair | Access::Portal | Access::Engine => {
                self.capabilities.scene_editing != Some(false)
            }
        }
    }
    pub(crate) fn recipe_order(&self,n:&Node,key:&str,id:&str)->Option<usize> {
        if self.access!=Access::Pair || !self.editing() {return Some(0)}
        if !self.recipes.contains(id){return None}
        let targets=self.catalog.as_ref()?.get(&n.behavior)?;
        let key = if schema_rs::recipes::parameter(&n.behavior, key) { "param." } else { key };
        targets.get(key)?.get("suggestions")?.as_array()?.iter().position(|v| v == id)
    }
    fn editing(&self) -> bool {
        self.writable() && self.checkout.is_some() && self.following.is_none()
    }
    pub(crate) fn has_changes(&self) -> bool {
        self.ready() && self.editing() && self.changes.is_some_and(|(_, _, dirty)| dirty)
    }
    pub(crate) fn edit_badge(&self) -> Option<&'static str> {
        if self.previewing() {
            return Some(self.preview_status());
        }
        if !self.ready() {
            return None;
        }
        if self.following.is_some() {
            return Some("Following");
        }
        if !self.editing() {
            return None;
        }
        Some(if self.has_changes() {
            "Review edits"
        } else {
            "Editing node"
        })
    }
    fn refresh_changes(&mut self, doc: &Doc, serial: u64) {
        if self.proposal.as_ref().is_some_and(|p| p.serial != serial) {
            self.proposal = None;
            self.notice = "Local edits changed. Review again.".into();
        }
        let Some(base) = &self.checkout else {
            self.changes = None;
            return;
        };
        if !self
            .changes
            .is_some_and(|(s, r, _)| s == serial && r == base.revision)
        {
            self.changes = Some((
                serial,
                base.revision,
                doc.authored().map_or(true, |p| base.differs(&p)),
            ));
        }
    }
    fn delta(old: &Project, next: &Project, extras: bool) -> Result<Option<Command>, String> {
        if extras || next.output != old.output || next.map_images != old.map_images {
            return Err("Output, resource and image changes stay local".into());
        }
        if old == next {
            return Ok(None);
        }
        let command = engine::changes::plan(old, next).ok_or("Unsupported project changes")?;
        if matches!(command, Command::ReplaceProject { .. }) {
            return Err("Full project replacement is disabled".into());
        }
        let mut check = EngineSession::new(old.clone())?;
        check.command(command.clone(), Some(0))?;
        if check.publication().project != *next {
            return Err("Edits cannot be sent losslessly".into());
        }
        Ok(Some(command))
    }
    fn prepare(&self, doc: &Doc, serial: u64) -> Result<Proposal, String> {
        let base = self
            .checkout
            .as_ref()
            .ok_or("Pull the node project first")?;
        if !self.ready() || !self.writable() {
            return Err("Node is read-only".into());
        }
        let delta = if self.access == Access::Pair {
            Self::preview_delta
        } else {
            Self::delta
        };
        let command = delta(
            &base.local_project(),
            &doc.authored()?,
            doc.extras.is_some(),
        )?
        .ok_or("No node changes to commit")?;
        let mut details = vec![];
        describe(&command, &base.project, &mut details);
        let body =
            serde_json::to_string(&json!({"expected_revision":base.revision,"command":command}))
                .map_err(|e| e.to_string())?;
        if body.len() > 16 * 1024 * 1024 {
            return Err("Command exceeds 16 MiB".into());
        }
        Ok(Proposal {
            serial,
            revision: base.revision,
            details,
            body,
        })
    }
}
fn describe(command: &Command, base: &Project, details: &mut Vec<String>) {
    let name = |id: &str| {
        base.fixtures
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.name.clone())
            .unwrap_or_else(|| id.into())
    };
    match command {
        Command::Batch { commands } => {
            for sub in commands {
                describe(sub, base, details)
            }
        }
        Command::SetFixture { fixture } => {
            details.push(format!("Update fixture · {}", fixture.name))
        }
        Command::AddFixture { fixture } => details.push(format!("Add fixture · {}", fixture.name)),
        Command::RemoveFixture { fixture } => {
            details.push(format!("Remove fixture · {}", name(fixture)))
        }
        Command::ApplyContent { entries } => {
            for e in entries {
                details.push(format!(
                    "{} · {} · Layer {}",
                    if e.stack.is_some() {
                        "Set Stack"
                    } else {
                        "Clear Stack"
                    },
                    name(&e.fixture),
                    e.layer + 1
                ))
            }
        }
        Command::SetAuthoring { .. } => details.push("Update Show and LED definitions".into()),
        Command::SetDimming { .. } => details.push("Change dimming schedule".into()),
        Command::UpsertDmxModel { id, .. } => details.push(format!("Update DMX model · {id}")),
        Command::RemoveDmxModel { id } => details.push(format!("Remove DMX model · {id}")),
        _ => details.push("Update project".into()),
    }
}
impl Studio {
    pub(crate) fn sign_in(&mut self, secret: String) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.sharing.busy() {
            self.node.notice = "Stop sharing before connecting".into();
            return;
        }
        if self.output_state().busy() {
            self.node.notice = "Stop local output before connecting to a node".into();
            return;
        }
        if let Err(e) = self.node.authenticate(secret) {
            self.node.notice = e;
        }
    }
    pub(crate) fn sync_node(&mut self) {
        self.node.devices.poll();
        if !self.node.active {
            return;
        }
        if self.node.following.is_some_and(|v| v != self.serial) {
            self.node.following = None;
            self.node.incoming = false;
            self.node.notice = "Local changes · following stopped".into();
        }
        if self.field.as_ref().is_none_or(|f| f.key != "nodemark") {
            self.node.archive.dismiss_name();
        }
        self.node.tick();
        self.node.refresh_changes(&self.doc, self.serial);
        self.node
            .drive_preview(&self.doc, self.serial, self.drag.is_some());
        if !self.node.incoming || self.node.following.is_none() || !self.node.ready() {
            return;
        }
        if self.drag.is_some()
            || self.field.is_some()
            || self.popup.is_some()
            || self.picker.is_some()
            || self.desk.open
        {
            return;
        }
        self.node.incoming = false;
        let frame = self.node.latest.as_ref().unwrap();
        let revision = frame.snapshot.revision;
        let project = frame.project.clone();
        let mut draft = self.doc.clone();
        draft.project = project.clone();
        if draft.read_authoring().is_err() {
            self.node.following = None;
            self.node.notice = "Unsupported Show or LED data".into();
            return;
        }
        if self.commit(draft, "Follow node revision").is_ok() {
            self.node.checkout = Some(Checkout { revision, project });
            self.node.following = Some(self.serial);
            self.node.notice = format!("Following edits · revision {revision}");
        } else {
            self.node.following = None;
            self.node.notice = "Follow stopped. Review node state.".into()
        }
    }
    pub(crate) fn node_action(&mut self, action: &str) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.sharing.busy() && action == "connect" {
            return Err("Stop sharing before connecting".into());
        }
        if action == "connect" && self.output_state().busy() {
            return Err("Stop local output before connecting to a node".into());
        }
        if action == "snapshots" {
            self.action("open:Node");
            return self.manage_node("history");
        }
        if let Some(key) = action.strip_prefix("vault:") {
            return self.manage_node(key);
        }
        if self.node.archive.busy(self.node.pending) && action != "disconnect" {
            return Err("Waiting for node acknowledgement".into());
        }
        if action == "stack" && self.node.editing() {
            if phone::compact(self.size) {
                self.phone_open("Stack")
            } else if !self.reuse_widget("Stack", 0) {
                self.show_from("Stack", None);
            }
            self.action("keystack");
            return Ok(());
        }
        if action == "changes" {
            self.node.archive.edit();
            self.action("open:Node");
            for (&id, kind) in &self.layout.items {
                if kind == "Node" {
                    self.scroll.insert(id, 0.);
                }
            }
            if self.node.previewing() {
                return Ok(());
            }
            return self.node_action("review");
        }
        let conn = &mut self.node;
        if conn.previewing()
            && matches!(
                action,
                "pull" | "accept" | "follow" | "retry" | "preview" | "arm"
            )
        {
            return Err("Stop preview first".into());
        }
        match action {
            "preview" | "arm" => conn.begin_preview(&self.doc, self.serial, action == "arm")?,
            "stop" => conn.end_preview(false),
            "disconnect" if conn.previewing() => conn.end_preview(true),
            "open" | "portal" | "engine" | "pair" if !conn.active => {
                conn.access = match action {
                    "pair" => Access::Pair,
                    "portal" => Access::Portal,
                    "engine" => Access::Engine,
                    _ => Access::Open,
                };
                conn.error.clear();
                conn.notice.clear();
            }
            "connect" if conn.access == Access::Open => conn.connect()?,
            "connect" => {
                conn.check_address()?;
                let label = if conn.access == Access::Pair && !conn.scanned {
                    "Pairing PIN or token"
                } else if conn.access == Access::Pair {
                    "Pairing PIN"
                } else if conn.access == Access::Portal {
                    "Portal PIN"
                } else {
                    "Engine PIN or token"
                };
                self.begin("nodeauth", label, String::new())
            }
            "disconnect" if conn.archive.busy(conn.pending) => {
                return Err("Wait for the pending node write".into());
            }
            "disconnect"
                if conn.sending.is_none()
                    && !matches!(conn.pending, Some(Request::Logout | Request::Revoke)) =>
            {
                conn.disconnect()
            }
            "retry" if conn.active && conn.pending.is_none() => conn.next = 0.,
            "cancel" => {
                conn.preview.confirm = None;
                conn.confirm_pull = None;
                conn.proposal = None;
                conn.notice.clear()
            }
            "unfollow" => {
                conn.following = None;
                conn.incoming = false;
                conn.notice = "Local copy · following stopped".into()
            }
            "follow" if conn.ready() => {
                let base = conn
                    .checkout
                    .as_ref()
                    .ok_or("Pull the node project first")?;
                if base.differs(&self.doc.authored()?) || self.doc.extras.is_some() {
                    return Err("Pull a fresh copy before following".into());
                }
                conn.following = Some(self.serial);
                conn.notice = "Following edits · local editing stops follow".into()
            }
            "pull" if conn.ready() => {
                conn.following = None;
                conn.incoming = false;
                let frame = conn.latest.as_ref().unwrap();
                conn.proposal = None;
                conn.preview.confirm = None;
                conn.confirm_pull = Some((self.serial, frame.snapshot.revision));
            }
            "accept" if conn.ready() => {
                let frame = conn.latest.as_ref().unwrap();
                let revision = frame.snapshot.revision;
                if conn.confirm_pull.take() != Some((self.serial, revision)) {
                    return Err("Project changed. Review again.".into());
                }
                let project = frame.project.clone();
                self.commit(Doc::new(project.clone()), "Opened node copy")?;
                self.node.checkout = Some(Checkout { revision, project });
                self.node.changes = Some((self.serial, revision, false));
                self.node.notice = if self.node.writable() {
                    format!("Editing revision {revision} · Save stays local")
                } else {
                    format!("Local copy · revision {revision}")
                };
            }
            "review" if conn.following.is_none() => {
                conn.archive.edit();
                conn.preview.confirm = None;
                conn.confirm_pull = None;
                conn.proposal = None;
                conn.proposal = Some(conn.prepare(&self.doc, self.serial)?);
                conn.notice.clear();
            }
            "send" if conn.ready() && conn.writable() => {
                let proposal = conn
                    .proposal
                    .take()
                    .ok_or("Review changes before sending")?;
                if proposal.serial != self.serial
                    || !conn
                        .checkout
                        .as_ref()
                        .is_some_and(|b| b.revision == proposal.revision)
                {
                    return Err("Local edits changed. Review again.".into());
                }
                if conn.previewing() {
                    return conn.commit_preview(&self.doc, self.serial);
                }
                if conn.pending.is_some() {
                    conn.http.cancel()
                }
                let mut expected = self.doc.authored()?;
                // Compare the acknowledgement against the node's original transport
                // configuration, even when its enabled flag differs from our preview.
                expected.output = conn.checkout.as_ref().unwrap().project.output.clone();
                conn.sending = Some(expected);
                conn.start(Request::Send, proposal.body);
            }
            _ => return Err("Wait for a fresh node snapshot".into()),
        }
        Ok(())
    }
}
