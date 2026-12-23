//! Native settings for the engine's embedded server. This object owns only
//! pairing presentation and the request to share. No socket, project or runtime.
use super::*;
use qrcode::{Color, QrCode};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::mpsc;

// Use the same approved sites for the embedded listener and its QR code.
pub(crate) fn origins() -> Vec<String> {
    let mut sites = vec!["https://schema-preview.domj.net".into()];
    if option_env!("SCHEMA_PREVIEW").is_none() {
        sites.push("https://schema-studio.domj.net".into());
    }
    sites
}

pub(crate) struct Start {
    pub addr: SocketAddrV4,
    pub pin: String,
    pub ready: mpsc::Sender<Result<std::net::SocketAddr, String>>,
}
#[derive(Default)]
pub(crate) struct Sharing {
    settings: bool,
    interfaces: Vec<Ipv4Addr>,
    selected: Option<Ipv4Addr>,
    pending: Option<mpsc::Receiver<Result<std::net::SocketAddr, String>>>,
    running: bool,
    notice: String,
    pairing: Option<Pairing>,
    hidden: bool,
}
struct Pairing {
    addr: SocketAddrV4,
    pin: String,
    qr: QrCode,
}
impl Pairing {
    fn new(addr: SocketAddrV4) -> Result<Self, String> {
        let pin = loop {
            let n = getrandom::u32().map_err(|_| "Cannot generate an access PIN")?;
            if n < 4_294_960_000 {
                break format!("{:04}", n % 10000);
            }
        };
        let url = schema_rs::remote::pairing_url(addr.into(), &origins())
            .ok_or("Choose a private IPv4 address for pairing")?;
        let qr = QrCode::new(url.as_bytes()).map_err(|_| "Cannot create a pairing code")?;
        Ok(Self { addr, pin, qr })
    }
    fn paint(&self, c: &mut Canvas, w: f32, row: &mut impl FnMut(f32) -> Box2) {
        let count = self.qr.width();
        let step = (w.min(208.) / (count + 8) as f32).floor().max(1.);
        let size = (count + 8) as f32 * step;
        let q = row(size + 12.);
        let r = rect(
            (q.x + (q.w - size) * 0.5).round(),
            q.y.round() + 5.,
            size,
            size,
        );
        c.fill(r, 4., 0xffffff);
        for y in 0..count {
            let mut x = 0;
            while x < count {
                if self.qr[(x, y)] == Color::Light {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < count && self.qr[(x, y)] == Color::Dark {
                    x += 1;
                }
                c.fill(
                    r.part(
                        (start + 4) as f32 * step,
                        (y + 4) as f32 * step,
                        (x - start) as f32 * step,
                        step,
                    ),
                    0.,
                    0x060b10,
                );
            }
        }
    }
}
impl Sharing {
    pub(crate) fn busy(&self) -> bool {
        self.running || self.pending.is_some()
    }
    fn scan(&mut self) {
        self.interfaces = if_addrs::get_if_addrs()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|i| match i.ip() {
                std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
                _ => None,
            })
            .collect();
        self.interfaces.sort_by_key(|ip| (ip.is_link_local(), *ip));
        self.interfaces.dedup();
        self.selected = self
            .selected
            .filter(|ip| self.interfaces.contains(ip))
            .or_else(|| self.interfaces.first().copied());
        self.notice.clear();
    }
    pub(crate) fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        let status = match rx.try_recv() {
            Ok(s) => s,
            Err(mpsc::TryRecvError::Disconnected) => Err("Remote access unavailable".into()),
            Err(mpsc::TryRecvError::Empty) => return,
        };
        self.pending = None;
        self.running = status.is_ok();
        if let Err(e) = status {
            self.pairing = None;
            self.notice = e;
        }
    }
    pub(crate) fn close(&mut self, link: &Link) {
        if self.busy() {
            let _ = link.host.send(None);
        }
        *self = Self::default();
    }
    pub(crate) fn panel(&self, c: &mut Canvas, w: f32, row: &mut impl FnMut(f32) -> Box2) -> bool {
        if !self.settings {
            c.action(
                row(33.),
                "share:settings",
                "scan",
                "Remote access  ·  Off",
                WHITE,
            );
            row(9.);
            return false;
        }
        let note = |c: &mut Canvas, row: &mut dyn FnMut(f32) -> Box2, text: &str, color| {
            for line in ui_core::interaction::wrap(text, w - 5., |t| panel_kit::width(t, 12.)) {
                c.caption(row(20.), &line, 12., color);
            }
        };
        if !self.busy() {
            c.action(
                row(34.),
                "share:back",
                "workflow",
                "Connect to another node",
                WHITE,
            );
            row(9.);
        }
        c.section(
            row(29.),
            "scan",
            "Remote access",
            if self.running { "Sharing" } else { "Desktop" },
        );
        if let Some(pair) = &self.pairing {
            c.action(
                row(38.),
                "share:stop",
                "x",
                "Stop sharing and revoke PIN",
                GOLD,
            );
            row(6.);
            if !self.running {
                c.caption(row(26.), "Starting the node…", 13., DIM);
                return true;
            }
            c.caption(row(27.), &format!("http://{}", pair.addr), 14., WHITE);
            if self.hidden {
                c.action(row(36.), "share:toggle", "eye", "Show pairing code", MINT);
            } else {
                let q = row(44.);
                c.outline(q, 6., BASE, EDGE);
                c.bold(
                    q.at() + p(12., 10.),
                    format!("PIN   {}", pair.pin),
                    18.,
                    MINT,
                );
                c.action(
                    q.part(w - 73., 5., 68., 34.),
                    "share:toggle",
                    "eye",
                    "Hide",
                    WHITE,
                );
                pair.paint(c, w, row);
                note(
                    c,
                    row,
                    "On the same Wi-Fi, scan the code or open the address above. Check the address in Studio, then enter the PIN.",
                    DIM,
                );
            }
            row(8.);
            note(
                c,
                row,
                "Anyone with the PIN can control this session. Stop sharing to disconnect all controllers.",
                GOLD,
            );
        } else {
            note(
                c,
                row,
                "Share this running session with another device. Controllers can edit and perform, including changing live lights.",
                WHITE,
            );
            row(9.);
            c.section(row(25.), "workflow", "Network address", "Port 8787");
            for ip in &self.interfaces {
                c.btn(
                    row(39.).inset(2.),
                    format!("share:ip:{ip}"),
                    &ip.to_string(),
                    Some(*ip) == self.selected,
                );
            }
            if self.interfaces.is_empty() {
                note(
                    c,
                    row,
                    "No private IPv4 address found. Connect to a trusted LAN.",
                    GOLD,
                );
            }
            c.action(
                row(34.),
                "share:refresh",
                "rotate-ccw",
                "Refresh addresses",
                WHITE,
            );
            row(8.);
            note(
                c,
                row,
                "Trusted LAN only. HTTP sends the PIN and project without encryption. Only share on a network you control.",
                GOLD,
            );
            row(9.);
            if self.selected.is_some() {
                c.action(
                    row(41.),
                    "share:start",
                    "scan",
                    "Enable remote access",
                    MINT,
                );
            }
            if !self.notice.is_empty() {
                note(c, row, &self.notice, GOLD);
            }
        }
        true
    }
}

impl Studio {
    pub(crate) fn share_action(&mut self, key: &str) -> Result<(), String> {
        if self.node.active {
            return Err("Disconnect from the other node before hosting".into());
        }
        let share = &mut self.sharing;
        match key {
            "settings" => {
                if !share.busy() {
                    share.scan();
                }
                share.settings = true;
                self.action("open:Node");
            }
            "stop" => self.sharing.close(&self.link),
            "toggle" if share.running => share.hidden = !share.hidden,
            _ if share.busy() => return Err("Stop sharing before changing the host".into()),
            "back" => share.settings = false,
            "refresh" => share.scan(),
            "start" if share.settings => {
                let ip = share.selected.ok_or("Choose a local network")?;
                let pair = Pairing::new(SocketAddrV4::new(ip, 8787))?;
                let (tx, rx) = mpsc::channel();
                self.link
                    .host
                    .send(Some(Start {
                        addr: pair.addr,
                        pin: pair.pin.clone(),
                        ready: tx,
                    }))
                    .map_err(|_| "Engine unavailable")?;
                share.pending = Some(rx);
                share.pairing = Some(pair);
                share.hidden = false;
                share.notice.clear();
            }
            _ if key.starts_with("ip:") => {
                let ip = key[3..].parse().map_err(|_| "Choose a network")?;
                if !share.interfaces.contains(&ip) {
                    return Err("Refresh network addresses".into());
                }
                share.selected = Some(ip);
            }
            _ => return Err("Open remote access settings first".into()),
        }
        for (&id, kind) in &self.layout.items {
            if kind == "Node" {
                self.scroll.insert(id, 0.);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait(mut check: impl FnMut() -> bool) {
        let begin = Instant::now();
        while !check() {
            assert!(begin.elapsed() < Duration::from_secs(8), "timed out");
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    fn local(s: &Studio) -> String {
        let (ready, rx) = mpsc::channel();
        s.link
            .host
            .send(Some(Start {
                addr: "127.0.0.1:0".parse().unwrap(),
                pin: "0042".into(),
                ready,
            }))
            .unwrap();
        let addr = rx.recv_timeout(Duration::from_secs(4)).unwrap().unwrap();
        assert!(addr.ip().is_loopback());
        format!("http://{addr}")
    }
    fn pair(url: &str) -> Studio {
        let mut s = Studio::new();
        s.node.configure(url).unwrap();
        s.node_action("pair").unwrap();
        s.node.authenticate("0042".into()).unwrap();
        wait(|| {
            s.sync_node();
            s.node.ready() || !s.node.active
        });
        assert!(s.node.ready(), "{} {}", s.node.notice, s.node.error);
        assert!(s.node.pairing_pin.is_empty() && s.node.credential.len() >= 16);
        assert_eq!(s.node.host_output, Some(false));
        assert!(s.node.recipes.contains("group.sweep"));
        assert_eq!(s.node.catalog.as_ref().unwrap()["Script.Value"]["param."]["kind"], "value");
        assert_eq!(s.node.catalog.as_ref().unwrap()["Create.Color"]["Color.R"]["kind"],"value");
        s
    }
    #[test]
    fn address_bar_and_qr_use_the_same_credential_free_destination() {
        let site = if option_env!("SCHEMA_PREVIEW").is_some() {
            "schema-preview.domj.net"
        } else {
            "schema-studio.domj.net"
        };
        for address in ["192.168.7.3:8787", "10.20.3.45:8787", "169.254.2.3:8787"] {
            let addr: SocketAddrV4 = address.parse().unwrap();
            let target = schema_rs::remote::pairing_url(addr.into(), &origins()).unwrap();
            assert_eq!(target, format!("https://{site}/#connect={address}"));
            let expected = QrCode::new(target.as_bytes()).unwrap();
            let pair = Pairing::new(addr).unwrap();
            assert_eq!(pair.qr.to_colors(), expected.to_colors());
        }
        for invalid in [
            "0.0.0.0:8787",
            "127.0.0.1:8787",
            "10.1.2.3:0",
            "8.8.8.8:8787",
        ] {
            assert!(Pairing::new(invalid.parse().unwrap()).is_err());
        }
    }

    #[test]
    fn pairing_does_not_enable_a_listener_by_default_or_echo_the_pin() {
        let mut s = Studio::new();
        assert!(!s.sharing.busy());
        assert!(s.share_action("start").is_err());
        s.sharing.settings = true;
        s.sharing.running = true;
        let pair = Pairing::new("192.168.1.5:8787".parse().unwrap()).unwrap();
        assert_eq!(pair.pin.len(), 4);
        let pin = pair.pin.clone();
        s.sharing.pairing = Some(pair);
        s.action("open:Node");
        s.frame(p(1360., 840.));
        assert!(s.canvas.hits.iter().any(|h| h.key == "share:stop"));
        assert!(
            !serde_json::to_string(&s.controls())
                .unwrap()
                .contains(&format!("PIN   {pin}"))
        );
        s.share_action("toggle").unwrap();
        s.frame(p(1360., 840.));
        assert!(
            !s.canvas
                .ops
                .iter()
                .any(|op| matches!(op,Shape::Text(_,t,..) if t.contains(&format!("PIN   {pin}"))))
        );
        s.share_action("stop").unwrap();
        assert!(s.sharing.pairing.is_none());
    }

    #[test]
    fn pin_rejection_does_not_fall_back_or_persist() {
        let desktop = Studio::new();
        let mut s = Studio::new();
        s.node.configure(&local(&desktop)).unwrap();
        s.node_action("pair").unwrap();
        s.node.authenticate("1234".into()).unwrap();
        wait(|| {
            s.sync_node();
            !s.node.active
        });
        assert!(s.node.error.contains("PIN rejected"), "{}", s.node.error);
        assert!(s.node.credential.is_empty() && s.node.pairing_pin.is_empty());
        assert!(s.node.pending.is_none());
    }

    #[test]
    fn paired_performance_gain_reaches_the_same_worker_without_a_project_edit() {
        let mut desktop = Studio::new();
        let url = local(&desktop);
        let mut controller = pair(&url);
        let id = desktop.doc.project.fixtures[0].id.clone();
        let original = desktop.doc.project.clone();
        controller.node_action("vault:history").unwrap();
        wait(|| {
            controller.sync_node();
            controller.node.pending.is_none()
        });
        assert!(controller.node.ready());
        controller.node_action("vault:perform").unwrap();
        wait(|| {
            controller.sync_node();
            controller.node.pending.is_none()
        });
        controller.node_action("vault:arm").unwrap();
        controller.node.queue_gain(&id, 0.334).unwrap();
        wait(|| {
            controller.sync_node();
            desktop.frame(p(1280., 800.));
            desktop.live_gain(&id) == Some(0.334)
        });
        assert_eq!(desktop.doc.project, original);
        assert!(desktop.undo.is_empty() && !desktop.output_state().busy());
        desktop.link.host.send(None).unwrap();
    }

    #[test]
    fn paired_picker_and_handheld_stream_before_commit() {
        use winit::event::TouchPhase::*;
        let mut desktop = Studio::new();
        let original = desktop.doc.project.clone();
        let mut s = pair(&local(&desktop));
        for key in ["pull", "accept"] {
            s.node_action(key).unwrap();
        }
        s.doc.switch("fixture-1".into(), 0);
        s.doc.selection = 7;
        s.frame(p(1360., 840.));
        s.action("field:prop:Color");
        s.commit_text("coral");
        s.frame(s.size);
        assert!(s.audition.is_none() && !s.node.previewing());
        s.key("escape", false);
        for key in ["preview", "arm"] {
            s.node_action(key).unwrap();
        }
        // Change the draft first. Cancel must return to this, not the host's seed.
        s.edit("Plain color", |doc| {
            let mut color = scenic::new_node("Create.Color", 1)?;
            color.properties.insert("Color".into(), json!("#803040"));
            doc.set_root(Some(color))?;
            doc.selection = 1;
            Ok(())
        })
        .unwrap();
        let rgb = |s: &mut Studio, desktop: &mut Studio, expected: [u8; 3]| {
            wait(|| {
                s.frame(s.size);
                desktop.frame(p(1360., 840.));
                assert!(s.node.previewing(), "{} {}", s.node.notice, s.node.error);
                desktop.rig.remote_preview
                    && desktop.rig.channels.get(..3) == Some(&expected[..])
                    && s.node.pending.is_none()
            });
        };
        rgb(&mut s, &mut desktop, [128, 48, 64]);
        let draft = s.doc.project.clone();
        let before = (s.serial, s.undo.len());
        s.action("field:prop:Color");
        s.commit_text("coral");
        rgb(&mut s, &mut desktop, [255, 127, 80]);
        assert!(!s.node.can_commit(s.serial));
        let at = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "color:compare")
            .unwrap()
            .r
            .center();
        s.down(at, false);
        rgb(&mut s, &mut desktop, [128, 48, 64]);
        s.up(at);
        rgb(&mut s, &mut desktop, [255, 127, 80]);
        s.key("escape", false);
        rgb(&mut s, &mut desktop, [128, 48, 64]);
        assert_eq!(s.doc.project, draft);
        assert_eq!((s.serial, s.undo.len()), before);
        s.frame(p(390., 844.));
        s.action("dial:hand");
        s.frame(s.size);
        s.action("dial:next");
        s.frame(s.size);
        assert_eq!(s.dial_target().as_deref(), Some("rgb:Red:Color"));
        let at = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "dial:turn")
            .unwrap()
            .r
            .center();
        let mut t = touch::Contacts::default();
        for (i, phase) in [(1, Cancelled), (2, Ended)] {
            let time = i as f64;
            t.contact(&mut s, i, Started, at, time);
            let mut red = 128;
            for dx in [12., 32.] {
                let q = at + p(dx, 0.);
                t.contact(&mut s, i, Moved, q, time + dx as f64 / 200.);
                let value = s.drag.as_ref().unwrap().change.round() as u8;
                assert_ne!(value, red);
                red = value;
                rgb(&mut s, &mut desktop, [red, 48, 64]);
                assert_eq!(s.doc.project, draft);
                assert_eq!((s.serial, s.undo.len()), before);
                assert!(!s.node.can_commit(s.serial));
            }
            t.contact(&mut s, i, phase, at + p(32., 0.), time + 0.3);
            if phase == Cancelled {
                rgb(&mut s, &mut desktop, [128, 48, 64]);
                assert_eq!(s.doc.project, draft);
                assert_eq!((s.serial, s.undo.len()), before);
            } else {
                rgb(&mut s, &mut desktop, [red, 48, 64]);
                assert_eq!(s.read("rgb:Red:Color"), json!(red));
                assert_eq!(s.undo.len(), before.1 + 1);
            }
        }
        // The last wheel sample can already be on the host. Allow the next
        // preview tick to confirm the newly authored draft is identical.
        wait(|| {
            s.frame(s.size);
            s.node.can_commit(s.serial)
        });
        s.action("dial:close");
        s.frame(p(1360., 840.));
        s.action("field:prop:Color");
        s.commit_text("lime");
        rgb(&mut s, &mut desktop, [0, 255, 0]);
        s.key("enter", false);
        wait(|| {
            s.frame(s.size);
            desktop.frame(p(1360., 840.));
            s.node.can_commit(s.serial)
        });
        assert_eq!(s.read("prop:Color"), "#00ff00");
        assert_eq!(s.undo.len(), before.1 + 2);
        assert_eq!(desktop.doc.project, original);
        assert!(desktop.undo.is_empty() && !desktop.output_state().busy());
        s.node_action("stop").unwrap();
        wait(|| {
            s.sync_node();
            !s.node.previewing()
        });
    }
    #[test]
    fn two_controllers_share_desktop_preview_commit_and_revocation() {
        let mut desktop = Studio::new();
        let url = local(&desktop);
        let mut a = pair(&url);
        let mut b = pair(&url);
        assert_ne!(a.node.credential, b.node.credential);
        let original = desktop.doc.project.fixtures[0].dimmer;
        assert_ne!(original, 0.231);
        for key in ["pull", "accept", "preview", "arm"] {
            a.node_action(key).unwrap()
        }
        a.edit("Adjust dimmer", |d| {
            d.project.fixtures[0].dimmer = 0.231;
            Ok(())
        })
        .unwrap();
        wait(|| {
            a.sync_node();
            desktop.frame(p(1360., 840.));
            a.node.can_commit(a.serial) && desktop.rig.remote_preview
        });
        assert_eq!(desktop.doc.project.fixtures[0].dimmer, original);
        assert!(!desktop.output_state().busy());
        a.node_action("review").unwrap();
        a.node_action("send").unwrap();
        wait(|| {
            a.sync_node();
            b.sync_node();
            desktop.frame(p(1360., 840.));
            a.node.notice.starts_with("Verified")
                && b.node
                    .latest
                    .as_ref()
                    .is_some_and(|p| p.project.fixtures[0].dimmer == 0.231)
                && desktop.doc.project.fixtures[0].dimmer == 0.231
                && !desktop.rig.remote_preview
        });
        assert_eq!(desktop.undo.last().unwrap().1, "Remote controller");
        desktop.action("undo");
        wait(|| {
            desktop.frame(p(1360., 840.));
            b.sync_node();
            b.node
                .latest
                .as_ref()
                .is_some_and(|p| p.project.fixtures[0].dimmer == original)
        });
        a.node_action("disconnect").unwrap();
        wait(|| {
            a.sync_node();
            !a.node.active
        });
        assert_eq!(a.node.notice, "Signed out");
        assert!(a.node.credential.is_empty());
        desktop.link.host.send(None).unwrap();
        wait(|| {
            b.sync_node();
            b.node.failures > 0 || !b.node.active
        });
        assert!(!desktop.output_state().busy());
    }

    #[test]
    #[ignore = "Explicit Chrome integration only. Disposable loopback, no hardware."]
    fn browser_against_desktop() {
        let desktop = Studio::new();
        let url = local(&desktop);
        let result = std::process::Command::new("node")
            .args(["--test", "release/pairing.test.cjs"])
            .env("STUDIO_TEST_DESKTOP", url)
            .status()
            .unwrap();
        assert!(result.success());
        assert!(!desktop.output_state().busy());
    }
}
