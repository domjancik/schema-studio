//! Bounded, single-flight client. No saved credentials, cookies or redirects.
use super::{Access, Request};

pub(super) struct Job {
    pub url: String,
    pub body: String,
    pub kind: Request,
    pub access: Access,
    pub credential: String,
}

const LIMIT: usize = 16 * 1024 * 1024;
pub(super) struct Reply(pub u16, pub String);

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[derive(Default)]
    pub struct Http {
        worker: Option<(mpsc::SyncSender<Job>, mpsc::Receiver<Reply>)>,
    }
    fn cookie<'a>(headers: &'a ureq::http::HeaderMap, name: &str) -> Option<&'a str> {
        headers.get_all("set-cookie").iter().find_map(|h| {
            let pair = h.to_str().ok()?.split(';').next()?;
            let (key, value) = pair.trim().split_once('=')?;
            (key == name
                && !value.is_empty()
                && value.len() <= 4096
                && value.bytes().all(|b| b.is_ascii_graphic()))
            .then_some(value)
        })
    }
    fn origin(url: &str) -> &str {
        let start = url.find("://").unwrap() + 3;
        &url[..start + url[start..].find('/').unwrap()]
    }
    // The portal binds the one-use schema_login nonce to the same form value.
    // Never follow a redirect with a PIN or a cookie.
    fn login(agent: &ureq::Agent, url: &str, pin: &str) -> Reply {
        let Ok(challenge) = agent.get(url).header("Cache-Control", "no-store").call() else {
            return Reply(0, String::new());
        };
        if challenge.status() != 200 {
            return Reply(challenge.status().as_u16(), String::new());
        }
        let Some(nonce) = cookie(challenge.headers(), "schema_login") else {
            return Reply(422, String::new());
        };
        let mut form = String::from("nonce=");
        for b in nonce.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                form.push(b as char)
            } else {
                form.push_str(&format!("%{b:02X}"))
            }
        }
        form.push_str("&pin=");
        form.push_str(pin);
        let response = agent
            .post(url)
            .header("Origin", origin(url))
            .header("Cookie", format!("schema_login={nonce}"))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(form.as_str());
        let Ok(res) = response else {
            return Reply(0, String::new());
        };
        let status = res.status().as_u16();
        if status == 303
            && res.headers().get("location").is_some_and(|v| v == "/admin")
            && let Some(session) = cookie(res.headers(), "schema_admin")
        {
            return Reply(200, session.into());
        }
        Reply(if status == 200 { 422 } else { status }, String::new())
    }
    fn request(agent: &ureq::Agent, job: Job) -> Reply {
        let Job {
            url,
            body,
            kind,
            credential,
            access,
        } = job;
        if kind == Request::Login {
            return login(agent, &url, &body);
        }
        let response = if body.is_empty() && kind != Request::Logout {
            let mut req = agent
                .get(&url)
                .header("Accept", "application/json")
                .header("Cache-Control", "no-cache");
            match access {
                Access::Pair if !credential.is_empty() => {
                    req = req.header("X-Schema-Token", &credential)
                }
                Access::Pair => {}
                Access::Engine => req = req.header("X-Schema-Token", &credential),
                Access::Portal => req = req.header("Cookie", format!("schema_admin={credential}")),
                Access::Open => {}
            }
            req.call()
        } else {
            let mut req = agent.post(&url);
            match access {
                Access::Pair if !credential.is_empty() => {
                    req = req.header("X-Schema-Token", &credential)
                }
                Access::Pair => {}
                Access::Engine => req = req.header("X-Schema-Token", &credential),
                Access::Portal => {
                    req = req
                        .header("Origin", origin(&url))
                        .header("Cookie", format!("schema_admin={credential}"))
                }
                Access::Open => {}
            }
            if kind == Request::Logout {
                req.send_empty()
            } else {
                req.header("Content-Type", "application/json")
                    .send(body.as_str())
            }
        };
        let Ok(mut response) = response else {
            return Reply(0, String::new());
        };
        let status = response.status().as_u16();
        if kind == Request::Logout {
            let ok = status == 303
                && response
                    .headers()
                    .get("location")
                    .is_some_and(|v| v == "/login");
            return Reply(if ok { 200 } else { 0 }, String::new());
        }
        if status != 200 {
            return Reply(status, String::new());
        }
        match response
            .body_mut()
            .with_config()
            .limit(LIMIT as u64)
            .read_to_string()
        {
            Ok(data) => Reply(status, data),
            Err(_) => Reply(413, String::new()),
        }
    }
    impl Http {
        pub fn start(&mut self, job: Job) {
            let (tx, _) = self.worker.get_or_insert_with(|| {
                let (tx, rx) = mpsc::sync_channel::<Job>(1);
                let (done, results) = mpsc::channel();
                std::thread::spawn(move || {
                    let config = ureq::Agent::config_builder()
                        .http_status_as_error(false)
                        .max_redirects(0)
                        .timeout_global(Some(Duration::from_secs(6)))
                        .build();
                    let agent = ureq::Agent::new_with_config(config);
                    while let Ok(job) = rx.recv() {
                        if done.send(request(&agent, job)).is_err() {
                            break;
                        }
                    }
                });
                (tx, results)
            });
            let _ = tx.try_send(job);
        }
        pub fn poll(&mut self) -> Option<Reply> {
            match self.worker.as_ref()?.1.try_recv() {
                Ok(reply) => Some(reply),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => {
                    self.cancel();
                    Some(Reply(0, String::new()))
                }
            }
        }
        pub fn cancel(&mut self) {
            self.worker = None;
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::Http;

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        fn atelierNodeRequest(url: &str, body: &str, limit: usize, mode: &str, credential: &str);
        #[wasm_bindgen(js_name=atelierSameOrigin)]
        pub fn same_origin(url: &str) -> bool;
        fn atelierNodeResult() -> String;
        fn atelierNodeCancel();
    }
    #[derive(Default)]
    pub struct Http;
    impl Http {
        pub fn start(&mut self, job: Job) {
            let mode = match (job.kind, job.access) {
                (Request::Login, _) => "login",
                (Request::Logout, _) => "logout",
                (_, Access::Portal) => "portal",
                (_, Access::Pair) if !job.credential.is_empty() => "engine",
                (_, Access::Engine) => "engine",
                _ => "open",
            };
            atelierNodeRequest(&job.url, &job.body, LIMIT, mode, &job.credential)
        }
        pub fn poll(&mut self) -> Option<Reply> {
            let data = atelierNodeResult();
            let (status, body) = data.split_once('\n')?;
            Some(Reply(status.parse().unwrap_or(0), body.into()))
        }
        pub fn cancel(&mut self) {
            atelierNodeCancel()
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub(super) use web::{Http, same_origin};
