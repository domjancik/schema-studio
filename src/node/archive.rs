//! Installation commands never use the local project as the source of truth.
use super::*;
mod panel;
mod parameters;
mod show;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Route {
    History,
    Startup,
    Performance,
}
use Route::*;
impl Route {
    pub(super) fn path(self) -> &'static str {
        match self {
            History => "api/history",
            Startup => "api/startup",
            Performance => "api/performance",
        }
    }
}
struct Decision {
    target: Route,
    body: Value,
    label: String,
    revision: u64,
}
#[derive(Default)]
pub(super) struct Archive {
    pub(super) page: String,
    history: Value,
    startup: Value,
    performance: Value,
    message: String,
    decision: Option<Decision>,
    name_for: Option<(String, u64, u64)>,
    selected: BTreeSet<String>,
    parameters: bool,
    cues: bool,
    parameter: Option<Value>,
    layer: Option<(String, usize)>,
    armed: bool,
    queued: BTreeMap<String, Value>,
    duration: f64,
    revision: Option<u64>,
    refresh: bool,
    pub(super) metadata_revision: Option<u64>,
    refresh_at: f64,
    last_command: String,
}
impl Archive {
    pub(super) fn busy(&self, pending: Option<Request>) -> bool {
        matches!(pending, Some(Request::Manage(_, true)))
    }
    pub(super) fn edit(&mut self) {
        self.page.clear();
        self.cues = false;
        self.parameters = false;
        self.armed = false;
        self.decision = None;
        self.name_for = None;
        self.selected.clear();
        self.refresh_at = 0.;
        self.queued.clear();
    }
    pub(super) fn observe(&mut self, revision: u64) {
        if self
            .revision
            .replace(revision)
            .is_some_and(|old| old != revision)
        {
            self.decision = None;
            self.armed = false;
            self.queued.clear();
            self.selected.clear();
            if !self.page.is_empty() {
                self.refresh = true;
            }
        }
    }
    fn can_rollback(&self) -> bool {
        self.startup["generation"].is_u64()
            && (self.startup["previous"].is_object() || self.startup["current"].is_object())
    }
    pub(super) fn dismiss_name(&mut self) {
        self.name_for = None;
    }
    fn active(&self, id: &str) -> bool {
        self.performance["gains"]
            .get(id)
            .is_some_and(|v| v["releasing"] != true)
    }
    fn revision(&self) -> Result<u64, String> {
        self.revision.ok_or_else(|| "Wait for node state".into())
    }
}
impl Connection {
    fn manage_read(&mut self, route: Route) {
        self.start(Request::Manage(route, false), String::new());
    }
    fn manage_write(&mut self, route: Route, body: Value) -> Result<(), String> {
        if self.access == Access::Open || !self.ready() || self.previewing() || !self.writable() {
            return Err("Wait for an editable node".into());
        }
        if matches!(
            self.pending,
            Some(Request::State | Request::Output | Request::Manage(_, false))
        ) {
            self.http.cancel();
            self.pending = None
        }
        if self.pending.is_some() {
            return Err("Node busy · wait for acknowledgement".into());
        }
        self.archive.last_command = body["action"].as_str().unwrap_or_default().to_string();
        self.archive.message.clear();
        self.start(Request::Manage(route, true), body.to_string());
        Ok(())
    }
    pub(super) fn manage_reply(&mut self, route: Route, write: bool, code: u16, text: &str) {
        let data: Value = serde_json::from_str(text).unwrap_or_default();
        let a = &mut self.archive;
        let valid = code == 200
            && match route {
                History => {
                    data["revision"].is_u64()
                        && (write || data["checkpoints"].is_array() && data["entries"].is_array())
                }
                Startup => data["version"] == 1 && data["generation"].is_u64(),
                Performance => {
                    data["version"] == 1 && data["revision"].is_u64() && data["gains"].is_object()
                }
            };
        if !valid {
            a.message = match code {
                409 | 412 => "Node changed or busy · refresh before retrying",
                404 | 405 | 501 => "This feature needs a newer node or portal",
                400 | 422 => "Action refused · check the selection and name",
                _ if write => "Write unconfirmed · refresh to verify",
                _ => "Node data unavailable · refresh to retry",
            }
            .into();
            if !write {
                match route {
                    History => a.history = Value::Null,
                    Startup => a.startup = Value::Null,
                    Performance => a.performance = Value::Null,
                }
            }
            a.armed = false;
            a.queued.clear();
            a.decision = None;
            self.next = 0.;
            return;
        }
        if write {
            a.message = match a.last_command.as_str() {
                "publish" => "Startup published · current output unchanged",
                "rollback" => "Previous startup restored for next launch",
                "create" => "Project snapshot saved on node",
                "remove" => "Snapshot removed",
                "capture" => "Performance snapshot saved on node",
                "promote" => "Selected gains committed to project",
                "release" => "Release accepted by node",
                "set_gain" | "set_parameter" | "go" | "back" | "jump" | "hold" | "release_show" => {
                    ""
                }
                "release_parameters" => "Parameter released by node",
                "promote_parameters" => "Parameter committed to project",
                "capture_parameters" => "Parameter snapshot saved",
                _ => "Node project changed · reopen to edit this revision",
            }
            .into();
            if matches!(
                a.last_command.as_str(),
                "capture" | "create" | "remove" | "capture_parameters"
            ) {
                a.metadata_revision = data["revision"].as_u64()
            }
            if route == History {
                a.history = Value::Null;
                self.proposal = None;
                self.next = 0.;
                self.archive.refresh = false;
                return;
            }
        }
        match route {
            History => {
                a.history = data;
                if a.page == "history" && self.access!=Access::Pair {
                    self.manage_read(Startup);
                    return;
                }
            }
            Startup => a.startup = data,
            Performance => {
                a.performance = data;
                a.refresh_at = now() + if a.cues { 0.24 } else { 1.5 };
                if write && a.last_command != "set_gain" {
                    a.selected.clear()
                }
                if a.performance["revision"].as_u64() != a.revision {
                    self.next = 0.;
                }
            }
        }
    }
    pub(crate) fn gain_value(&self, id: &str) -> f64 {
        self.archive
            .queued
            .get(id)
            .and_then(|cmd| cmd["gain"].as_f64())
            .or_else(|| self.archive.performance["gains"][id]["gain"].as_f64())
            .unwrap_or(1.)
    }
    pub(crate) fn queue_gain(&mut self, id: &str, value: f64) -> Result<(), String> {
        if !self.archive.armed
            || self.archive.page != "perform"
            || !self.ready()
            || self.previewing()
            || self.archive.performance["revision"].as_u64() != self.archive.revision
            || !self
                .latest
                .as_ref()
                .is_some_and(|s| s.project.fixtures.iter().any(|f| f.id == id))
            || !value.is_finite()
            || !(0.0..=1.).contains(&value)
        {
            return Err("Arm node gains and enter 0–1".into());
        }
        self.archive.queued.insert(
            id.to_owned(),
            json!({"action":"set_gain","fixture":id,"gain":value}),
        );
        Ok(())
    }
    pub(super) fn flush_gain(&mut self) {
        if self.pending.is_some() || !self.ready() || self.previewing() {
            return;
        }
        if self.archive.page == "perform"
            && self.archive.refresh_at > 0.
            && now() > self.archive.refresh_at
            && self.archive.queued.is_empty()
            && self.archive.decision.is_none()
            && self.archive.name_for.is_none()
        {
            self.archive.refresh_at = 0.;
            self.archive.refresh = true
        }
        if self.archive.refresh {
            self.archive.refresh = false;
            match self.archive.page.as_str() {
                "history" => self.manage_read(History),
                "perform" => self.manage_read(Performance),
                _ => {}
            }
        } else if self.archive.armed
            && let Some((_, cmd)) = self.archive.queued.pop_first()
        {
            if let Err(e) = self.manage_write(Performance, cmd) {
                self.archive.message = e;
            }
        }
    }
}
impl Studio {
    pub(crate) fn node_name(&mut self, name: &str) -> Result<(), String> {
        let n = &mut self.node;
        let name = name.trim();
        schema_rs::session::validate_checkpoint_name(name)?;
        let (source, rev, serial) = n
            .archive
            .name_for
            .clone()
            .ok_or("Choose a snapshot source again")?;
        if n.archive.revision() != Ok(rev) || serial != self.serial {
            return Err("Source changed · choose it again".into());
        }
        let result=match source.as_str(){
            "draft"|"layer"=>n.capture_draft(serial,name,n.archive.layer.clone()),
            "paramcapture"=>n.manage_write(Performance,json!({"action":"capture_parameters","expected_revision":rev,"name":name,"targets":[n.archive.parameter]})),
            "create"=>n.manage_write(History,json!({"action":"create","expected_revision":rev,"name":name})),
            "capture"=>n.manage_write(Performance,json!({"action":"capture","expected_revision":rev,"name":name,"fixtures":n.archive.selected})),
            _=>Err("No snapshot source".into())
        };
        if result.is_ok() {
            n.archive.name_for = None
        }
        result
    }
    pub(super) fn manage_node(&mut self, key: &str) -> Result<(), String> {
        let n = &mut self.node;
        if n.access == Access::Open || !n.active {
            return Err("Sign in to the node".into());
        }
        let (action, arg) = key.split_once(':').unwrap_or((key, ""));
        if action == "edit" || action == "close" {
            if action == "edit" {
                n.archive.edit()
            } else {
                n.archive.decision = None
            }
            return Ok(());
        }
        if n.archive.busy(n.pending) || !n.ready() {
            return Err("Wait for the node".into());
        }
        let rev = n.archive.revision()?;
        if n.previewing() && !matches!(action, "draft" | "layer") {
            return Err("Stop preview before changing node state".into());
        }
        if matches!(action, "history" | "perform") {
            n.archive.edit();
            n.archive.page = action.into();
            n.archive.message.clear();
            n.archive.refresh = true;
            n.archive.history = Value::Null;
            n.archive.startup = Value::Null;
            n.archive.performance = Value::Null;
            n.proposal = None;
            n.confirm_pull = None;
            for (&id, kind) in &self.layout.items {
                if kind == "Node" {
                    self.scroll.insert(id, 0.);
                }
            }
            return Ok(());
        }
        if !n.writable() {
            return Err("This node is read-only".into());
        }
        let a = &mut n.archive;
        if matches!(action, "go" | "back" | "jump" | "hold" | "release_show") {
            if a.page != "perform"
                || !a.cues
                || !a.armed
                || !a.performance["show"].is_object()
                || a.performance["revision"] != rev
            {
                return Err("Refresh and arm the node first".into());
            }
            let body = match action {
                "jump" => {
                    let index = arg.parse::<usize>().map_err(|_| "Choose a cue")?;
                    if index >= n.node_cues().len() {
                        return Err("Cue unavailable".into());
                    }
                    json!({"action":action,"index":index,"expected_revision":rev})
                }
                "hold" => json!({"action":action,"held":a.performance["show"]["held"]!=true}),
                "release_show" => json!({"action":action,"duration":a.duration}),
                _ => json!({"action":action,"expected_revision":rev}),
            };
            return n.manage_write(Performance, body);
        }
        if matches!(action, "gains" | "parameters" | "cues") {
            a.cues = action == "cues";
            if a.cues {
                a.refresh = true;
            }
            a.parameters = action == "parameters";
            a.selected.clear();
            a.queued.clear();
            return Ok(());
        }
        if matches!(action, "paramcapture" | "paramrelease" | "parampromote") {
            let target: Value = serde_json::from_str(arg).map_err(|_| "Invalid parameter")?;
            let held = a.performance["parameters"].as_array().is_some_and(|v| {
                v.iter()
                    .any(|e| e["target"] == target && e["releasing"] == false)
            });
            if !held {
                return Err("Refresh the active overrides".into());
            }
            if action == "paramrelease" {
                let duration = a.duration;
                return n.manage_write(
                    Performance,
                    json!({"action":"release_parameters","targets":[target],"duration":duration}),
                );
            }
            if action == "parampromote" {
                a.decision = Some(Decision {
                    target: Performance,
                    body: json!({"action":"promote_parameters","expected_revision":rev,"targets":[target]}),
                    label: format!(
                        "Commit {} · {} to the running project?",
                        target["fixture"], target["key"]
                    ),
                    revision: rev,
                });
                for (&id, kind) in &self.layout.items {
                    if kind == "Node" {
                        self.scroll.insert(id, 0.);
                    }
                }
                return Ok(());
            }
            a.parameter = Some(target);
        }
        if matches!(
            action,
            "draft" | "layer" | "create" | "capture" | "paramcapture"
        ) {
            a.layer = (action == "layer").then(|| (self.doc.fixture.clone(), self.doc.layer));
            let label = match action {
                "layer" if n.previewing() && n.can_commit(self.serial) => "Name layer snapshot",
                "paramcapture" => "Name parameter snapshot",
                "draft" if n.previewing() && n.can_commit(self.serial) => "Name preview snapshot",
                "create" if n.archive.history["revision"] == rev => "Name authored snapshot",
                "capture" if !n.archive.selected.is_empty() => "Name performance snapshot",
                _ => return Err("Select a current snapshot source".into()),
            };
            n.archive.name_for = Some((action.into(), rev, self.serial));
            self.begin("nodemark", label, String::new());
            return Ok(());
        }
        if action == "confirm" {
            let d = a.decision.take().ok_or("Review the action first")?;
            if rev != d.revision {
                return Err("Revision changed · review again".into());
            }
            return n.manage_write(d.target, d.body);
        }
        let (route, body, label) = match action {
            "arm" => {
                if a.performance["revision"] != rev {
                    return Err("Refresh performance state".into());
                }
                a.armed = !a.armed;
                a.message.clear();
                if !a.armed {
                    a.queued.clear()
                }
                return Ok(());
            }
            "select" => {
                if !a.active(arg) {
                    return Err("Select an active gain".into());
                }
                if !a.selected.insert(arg.into()) {
                    a.selected.remove(arg);
                }
                return Ok(());
            }
            "duration" => {
                a.duration = match arg {
                    "0" => 0.,
                    "1" => 1.,
                    "3" => 3.,
                    _ => return Err("Unknown release time".into()),
                };
                return Ok(());
            }
            "release" | "all" | "promote" => {
                let mut v = json!({"action":if action=="promote"{"promote"}else{"release"}});
                if action != "all" {
                    if a.selected.is_empty() || a.selected.iter().any(|id| !a.active(id)) {
                        return Err("Select active gains".into());
                    }
                    v["fixtures"] = json!(a.selected);
                }
                if action == "promote" {
                    v["expected_revision"] = json!(rev);
                    (
                        Performance,
                        v,
                        format!(
                            "Commit {} selected gains to the node project?",
                            a.selected.len()
                        ),
                    )
                } else {
                    v["duration"] = json!(a.duration);
                    if action == "release" {
                        return n.manage_write(Performance, v);
                    }
                    (
                        Performance,
                        v,
                        format!("Release all node gains in {} s?", a.duration),
                    )
                }
            }
            "undo" | "redo" if a.history["revision"] == rev => (
                History,
                json!({"action":action,"expected_revision":rev}),
                format!(
                    "{} the last node edit? This can change live output.",
                    if action == "undo" { "Undo" } else { "Redo" }
                ),
            ),
            "rollback" if a.can_rollback() => (
                Startup,
                json!({"action":"rollback","expected_generation":a.startup["generation"]}),
                if a.startup["previous"].is_object() {
                    "Use the previous protected startup at next launch?"
                } else {
                    "Remove the startup pin and use normal recovery at next launch?"
                }
                .into(),
            ),
            "publish" | "restore" | "remove" if a.history["revision"] == rev => {
                let i = arg.parse::<usize>().map_err(|_| "Select a snapshot")?;
                let name = a.history["checkpoints"][i]["name"]
                    .as_str()
                    .ok_or("Snapshot missing")?;
                if action == "publish" && a.startup["generation"].is_u64() {
                    (
                        Startup,
                        json!({"action":action,"name":name,"expected_revision":rev,"expected_generation":a.startup["generation"]}),
                        format!(
                            "Publish “{name}” for next startup? Running output stays unchanged."
                        ),
                    )
                } else if action == "remove" {
                    (
                        History,
                        json!({"action":action,"name":name,"expected_revision":rev}),
                        format!("Remove “{name}” from the node?"),
                    )
                } else if action == "restore" {
                    (
                        History,
                        json!({"action":action,"name":name,"expected_revision":rev}),
                        format!(
                            "Restore “{name}” into the running project? This can change live output."
                        ),
                    )
                } else {
                    return Err("Startup selection unsupported".into());
                }
            }
            _ => return Err("Refresh the node before editing".into()),
        };
        a.armed = false;
        a.queued.clear();
        a.decision = Some(Decision {
            target: route,
            body,
            label,
            revision: rev,
        });
        a.message.clear();
        for (&id, kind) in &self.layout.items {
            if kind == "Node" {
                self.scroll.insert(id, 0.);
            }
        }
        Ok(())
    }
}
