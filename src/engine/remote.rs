//! Attach the upstream server to the existing evaluation worker. Only the
//! worker may mutate EngineSession or choose a frame for the sender.
use super::*;
use crate::node::sharing::Start;
use schema_rs::remote::Server;
use std::sync::mpsc::Receiver;

impl Mixer {
    pub(super) fn host_requests(&mut self, requests: &Receiver<Option<Start>>) {
        for request in requests.try_iter() {
            if let Some(mut server) = self.remote.take() {
                server.stop();
            }
            let Some(Start { addr, pin, ready }) = request else {
                continue;
            };
            let origins = vec![
                "https://schema-studio.domj.net".into(),
                "https://schema-preview.domj.net".into(),
            ];
            match Server::start(addr.into(), pin, origins) {
                Ok(mut server) => {
                    let bound = server.addr();
                    if ready.send(Ok(bound)).is_ok() {
                        self.remote = Some(server);
                    } else {
                        server.stop();
                    }
                }
                Err(e) => {
                    let _ = ready.send(Err(format!("Cannot share {addr} · {e}")));
                }
            }
        }
    }
    pub(super) fn pump_remote(&mut self) {
        let Some(server) = &mut self.remote else {
            return;
        };
        let output = self.output.as_ref().map(|b| b.state()).unwrap_or_default();
        let before = self.session.studio_revision();
        server.pump(
            &mut self.session,
            json!({"active":output.active,"stopping":output.stopping}),
        );
        if self.session.studio_revision() != before {
            self.read.remote_edit = true;
            self.update_audition(Value::Null);
        }
    }
}
