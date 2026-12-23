//! One node-owned draft. Only diff from an acknowledged state, never replay
//! a timed-out command, and never fall back to /command for an active draft.
use super::*;
use crate::color_picker::preview::Preview as ColorPreview;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "preview_tests.rs"]
mod tests;

#[derive(Default)]
pub(super) struct Preview {
    pub(super) supported: bool,
    pub(super) confirm: Option<(u64, u64)>,
    pub(super) stopping: bool,
    disconnect: bool,
    lease: String,
    seq: u64,
    base: u64,
    sent: f64,
    renewed: f64,
    current: Option<Project>,
    accepted: Option<u64>,
    inflight: Option<(Option<u64>, Project)>,
    color: Option<ColorPreview>,
    color_error: Option<String>,
    scrub: Option<(u64, Project)>,
    reason: String,
}
impl Preview {
    pub(super) fn probe(&mut self, code: u16, text: &str) {
        self.supported = code == 200
            && serde_json::from_str::<Value>(text).is_ok_and(|v| {
                v["version"] == 1
                    && v["active"].is_boolean()
                    && v["revision"].is_u64()
                    && v["expires_in_ms"].is_u64()
            });
    }
    fn reset(&mut self) {
        *self = Self {
            supported: self.supported,
            ..Default::default()
        };
    }
}
impl Connection {
    pub(crate) fn previewing(&self) -> bool {
        self.preview.current.is_some()
    }
    pub(crate) fn can_stop(&self) -> bool {
        self.previewing() && !self.preview.stopping && self.pending != Some(Request::Commit)
    }
    pub(crate) fn preview_status(&self) -> &'static str {
        if !self.previewing() {
            "Off"
        } else if self.pending == Some(Request::Commit) {
            "Committing"
        } else if self.preview.stopping {
            "Stopping…"
        } else if self.preview.lease.is_empty() {
            "Starting…"
        } else if self.pending == Some(Request::Update) {
            "Preview …"
        } else if self.access == Access::Pair {
            "Node preview"
        } else if self.output_may_be_live() {
            "Live preview"
        } else {
            "Node preview"
        }
    }
    pub(crate) fn leave_project(&mut self) {
        self.end_preview(false);
        self.preview.confirm = None;
        self.checkout = None;
        self.changes = None;
        self.following = None;
        self.incoming = false;
        self.proposal = None;
        self.confirm_pull = None;
    }
    pub(crate) fn audition_color(&mut self, color: Option<ColorPreview>) {
        let p = &mut self.preview;
        if p.current.is_none() || p.stopping {
            return;
        }
        p.color = color;
        p.color_error = None;
        // Gestures share the draft's serial. A late reply still advances the
        // remote baseline, but can't acknowledge a newer sample or Cancel.
        p.accepted = None;
        if let Some((accepted, _)) = &mut p.inflight {
            *accepted = None;
        }
    }
    pub(crate) fn color_hint(&self) -> Option<&str> {
        let p = &self.preview;
        p.color.as_ref()?;
        Some(if let Some(e) = &p.color_error {
            e
        } else if p.stopping {
            "Stopping node preview…"
        } else if p.accepted.is_none() {
            "Previewing on node…"
        } else {
            "Node preview · Apply to keep in draft"
        })
    }
    pub(crate) fn scrub(&mut self, serial: u64, project: &Project) {
        if self.previewing() && !self.preview.stopping {
            self.preview.scrub = Some((serial, project.clone()));
        }
    }
    // The v1 node deliberately accepts a narrower set than ordinary edits.
    // Use the typed layer and dimmer commands and prove that they reproduce
    // the whole requested change before letting anything leave this editor.
    pub(super) fn preview_delta(
        old: &Project,
        next: &Project,
        extras: bool,
    ) -> Result<Option<Command>, String> {
        let limit = "Preview supports existing fixture layers, Blocks and dimmers only";
        if extras {
            return Err(limit.into());
        }
        if old == next {
            return Ok(None);
        }
        let mut edits = Vec::new();
        for (a, b) in old.fixtures.iter().zip(&next.fixtures) {
            if a.id != b.id {
                return Err(limit.into());
            }
            if a.dimmer != b.dimmer {
                edits.push(Command::SetDimmer {
                    fixture: a.id.clone(),
                    value: b.dimmer,
                });
            }
            if let (Some(before), Some(after)) = (old.content.get(&a.id), next.content.get(&a.id)) {
                for (layer, (saved, draft)) in before.iter().zip(after).enumerate() {
                    if saved != draft {
                        edits.push(Command::ReplaceLayer {
                            fixture: a.id.clone(),
                            layer,
                            stack: draft.clone(),
                        });
                    }
                }
            }
        }
        let command = match edits.len() {
            0 => return Err(limit.into()),
            1 => edits.pop().unwrap(),
            _ => Command::Batch { commands: edits },
        };
        if !Self::reproduces(old, next, &command)? {
            return Err(limit.into());
        }
        Ok(Some(command))
    }
    fn reproduces(old: &Project, next: &Project, command: &Command) -> Result<bool, String> {
        let mut check = EngineSession::new(old.clone())?;
        check.command(command.clone(), Some(0))?;
        Ok(check.publication().project == *next)
    }
    pub(super) fn begin_preview(
        &mut self,
        doc: &Doc,
        serial: u64,
        confirmed: bool,
    ) -> Result<(), String> {
        if !self.preview.supported || !self.ready() || !self.editing() || self.previewing() {
            return Err("Installation preview unavailable".into());
        }
        let base = self.checkout.as_ref().unwrap();
        let revision = base.revision;
        let project = base.local_project();
        Self::preview_delta(&project, &doc.authored()?, doc.extras.is_some())?;
        self.confirm_pull = None;
        self.proposal = None;
        self.notice.clear();
        if !confirmed {
            self.preview.confirm = Some((serial, revision));
            return Ok(());
        }
        if self.preview.confirm.take() != Some((serial, revision)) {
            return Err("Draft changed. Confirm preview again.".into());
        }
        if self.pending.is_some() {
            self.http.cancel()
        }
        self.preview.reset();
        self.preview.current = Some(project);
        self.preview.base = revision;
        self.preview.sent = now();
        self.start(
            Request::Begin,
            json!({"action":"start","expected_revision":revision}).to_string(),
        );
        Ok(())
    }
    pub(super) fn can_commit(&self, serial: u64) -> bool {
        !self.previewing()
            || (!self.preview.stopping
                && self.pending.is_none()
                && self.preview.color.is_none()
                && self.preview.scrub.is_none()
                && self.preview.accepted == Some(serial)
                && self.preview.seq > 0
                && now() - self.preview.renewed < 12.)
    }
    pub(super) fn capture_draft(
        &mut self,
        serial: u64,
        name: &str,
        layer: Option<(String, usize)>,
    ) -> Result<(), String> {
        if !self.previewing() || !self.can_commit(serial) {
            return Err("Wait for the node to acknowledge the draft".into());
        }
        let p = &self.preview;
        let mut cmd = json!({"action":"capture","lease":p.lease,"expected_revision":p.base,"seq":p.seq,"name":name});
        if let Some((fixture, index)) = layer {
            cmd["targets"] = json!([{"fixture":fixture,"layer":index}])
        }
        let body = cmd.to_string();
        self.preview.sent = now();
        self.start(Request::Capture, body);
        Ok(())
    }
    pub(super) fn commit_preview(&mut self, doc: &Doc, serial: u64) -> Result<(), String> {
        if !self.can_commit(serial) || self.preview.current.as_ref() != Some(&doc.authored()?) {
            return Err("Wait for the node to confirm this draft.".into());
        }
        let p = &self.preview;
        let body =
            json!({"action":"commit","lease":p.lease,"expected_revision":p.base,"seq":p.seq})
                .to_string();
        let mut expected = doc.authored()?;
        expected.output = self.checkout.as_ref().unwrap().project.output.clone();
        self.sending = Some(expected);
        self.start(Request::Commit, body);
        Ok(())
    }
    pub(super) fn end_preview(&mut self, disconnect: bool) {
        if !self.previewing() || self.pending == Some(Request::Commit) {
            return;
        }
        self.proposal = None;
        self.preview.stopping = true;
        self.preview.disconnect |= disconnect;
        if self.pending.is_none() && !self.preview.lease.is_empty() {
            self.start(
                Request::Cancel,
                json!({"action":"cancel","lease":self.preview.lease}).to_string(),
            )
        }
    }
    fn finish_preview(&mut self, message: &str) {
        let disconnect = self.preview.disconnect;
        let reason = std::mem::take(&mut self.preview.reason);
        self.preview.reset();
        self.proposal = None;
        self.next = 0.;
        self.last_ok = -100.;
        if disconnect {
            self.disconnect();
        }
        self.notice = format!("{reason}{message}");
    }
    pub(super) fn drive_preview(&mut self, doc: &Doc, serial: u64, dragging: bool) {
        if !self.previewing() || self.pending.is_some() {
            return;
        }
        let p = &mut self.preview;
        if p.stopping || self.checkout.is_none() || now() - p.renewed >= 12. {
            self.end_preview(false);
            return;
        }
        if now() - p.sent < 0.05 {
            return;
        }
        if p.scrub
            .as_ref()
            .is_some_and(|(s, _)| !dragging || *s != serial)
        {
            p.scrub = None;
            p.accepted = None;
        }
        if p.accepted != Some(serial) {
            let Ok(mut candidate) = doc.authored() else {
                self.end_preview(false);
                return;
            };
            if let Some((_, q)) = &p.scrub {
                let meta = candidate.authoring;
                candidate = q.clone();
                candidate.authoring = meta
            }
            let current = p.current.as_ref().unwrap();
            let sample = p.color.as_ref().and_then(|color| {
                let result = color.overlay(&mut candidate);
                p.color_error = result.as_ref().err().cloned();
                result.ok()
            });
            // Send only the property during a drag. If another edit is also
            // pending, use the same verified full delta as any other edit.
            let delta = match sample {
                Some(command)
                    if doc.extras.is_none()
                        && current != &candidate
                        && Self::reproduces(current, &candidate, &command).unwrap_or(false) =>
                {
                    Ok(Some(command))
                }
                _ => Self::preview_delta(current, &candidate, doc.extras.is_some()),
            };
            match delta {
                Ok(None) => p.accepted = Some(serial),
                Ok(Some(command)) => {
                    let body=json!({"action":"update","lease":p.lease,"expected_revision":p.base,"seq":p.seq+1,"command":command}).to_string();
                    if body.len() > 16 * 1024 * 1024 {
                        p.reason = "Edit too large. ".into();
                        self.end_preview(false);
                        return;
                    }
                    p.inflight = Some((Some(serial), candidate));
                    p.sent = now();
                    self.start(Request::Update, body);
                    return;
                }
                Err(e) => {
                    p.reason = format!("{e}. ");
                    self.end_preview(false);
                    return;
                }
            }
        }
        if now() - p.renewed >= 4. {
            p.sent = now();
            let body = json!({"action":"keepalive","lease":p.lease}).to_string();
            self.start(Request::Renew, body)
        }
    }
    pub(super) fn preview_reply(&mut self, kind: Request, code: u16, text: &str) {
        let v = serde_json::from_str::<Value>(text).unwrap_or_default();
        if kind == Request::Commit {
            let valid = v["version"] == 1
                && v["active"] == false
                && v["revision"].as_u64() == self.preview.base.checked_add(1);
            self.preview.reset();
            self.receive(
                Request::Send,
                if code == 200 && !valid { 0 } else { code },
                text,
            );
            return;
        }
        if kind == Request::Cancel {
            self.finish_preview(
                if code == 200 && v["version"] == 1 && v["active"] == false {
                    "Preview stopped · draft kept locally"
                } else {
                    "Stop unconfirmed · awaiting node expiry."
                },
            );
            return;
        }
        if kind == Request::Begin {
            if code != 200
                || v["lease"]
                    .as_str()
                    .is_none_or(|k| k.is_empty() || k.len() > 512)
            {
                self.finish_preview(match code {
                    409 | 412 | 423 => "Node busy or revision changed. Check the latest project.",
                    0 | 200 | 500..=599 => "Preview unconfirmed · waiting for node expiry.",
                    _ => "Node refused preview. Draft stays local.",
                });
                return;
            }
            self.preview.lease = v["lease"].as_str().unwrap().to_owned();
        }
        if kind == Request::Capture {
            if code == 200
                && v["revision"].as_u64() == self.preview.base.checked_add(1)
                && v["seq"] == self.preview.seq
                && v["active"] == true
                && v["version"] == 1
            {
                self.preview.base += 1;
                self.archive.observe(self.preview.base);
                if let Some(checkout) = self.checkout.as_mut() {
                    checkout.revision = self.preview.base
                }
                self.proposal = None;
                self.notice = "Draft snapshot captured · preview continues".into();
            } else if matches!(code, 400 | 404 | 405 | 422) {
                self.notice = "Snapshot refused · check name or node support".into();
                if self.preview.stopping {
                    self.end_preview(false)
                }
                return;
            } else {
                self.preview.reason = "Capture unconfirmed. Check node snapshots. ".into();
                self.end_preview(false);
                return;
            }
        }
        let p = &mut self.preview;
        let seq = p.seq + u64::from(kind == Request::Update);
        if code != 200
            || v["active"] != true
            || v["seq"].as_u64() != Some(seq)
            || v["version"] != 1
            || v["revision"].as_u64() != Some(p.base)
            || v["expires_in_ms"].as_u64().unwrap_or(0) < 12_000
        {
            p.reason = "Preview unconfirmed or expired. ".into();
            self.end_preview(false);
            return;
        }
        if let Some((serial, project)) = p.inflight.take() {
            p.current = Some(project);
            p.accepted = serial;
        }
        p.seq = seq;
        p.renewed = p.sent;
        if p.stopping {
            self.end_preview(false)
        }
    }
}
