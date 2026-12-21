//! A deep link selects the destination only. Credentials, project data
//! and permission to connect never come from a link.
use super::*;
impl Connection {
    pub(super) fn output_may_be_live(&self) -> bool {
        if self.access == Access::Pair {
            // During preview, the lease owns the connection. Don't promise
            // that the last reported transport state will stay unchanged.
            self.host_output.unwrap_or(true)
        } else {
            self.latest
                .as_ref()
                .is_some_and(|p| p.project.output.enabled)
                || self
                    .checkout
                    .as_ref()
                    .is_some_and(|c| c.project.output.enabled)
        }
    }

    pub(super) fn pair_reply(&mut self, kind: Request, code: u16, text: &str) {
        if kind == Request::Revoke {
            self.stop();
            self.notice = if matches!(code, 200 | 204) {
                "Signed out"
            } else {
                "Disconnected. Revocation unconfirmed. Stop sharing on the host."
            }
            .into();
            return;
        }
        let data = serde_json::from_str::<Value>(text).unwrap_or_default();
        if kind == Request::Output {
            self.host_output = (code == 200).then(|| data["active"].as_bool()).flatten();
            self.start(Request::State, String::new());
            return;
        }
        if kind == Request::Discover
            && code == 200
            && data["version"] == 1
            && ((data["auth"] == "pin" && self.pairing_pin.len() == 4)
                || (data["auth"] == "token" && self.pairing_pin.len() >= 16))
        {
            let pin = std::mem::take(&mut self.pairing_pin);
            self.start(Request::Pair, json!({"pin":pin}).to_string());
            return;
        }
        if kind == Request::Pair
            && code == 200
            && let Some(token) = data["token"].as_str()
            && (16..=1024).contains(&token.len())
            && token.bytes().all(|b| b.is_ascii_graphic())
        {
            self.credential = token.into();
            self.start(Request::Probe, String::new());
            return;
        }
        // Never retry a PIN or downgrade a failed session to legacy auth.
        self.stop();
        if code == 429 {
            self.cooldown = now() + 60.;
        }
        self.error=match code {
            429=>"Too many attempts. Wait one minute.",
            401 if kind==Request::Pair=>"Pairing PIN rejected. Check the host display.",
            403=>"Pairing denied. Check allowed Studio origins on the host.",
            0=>"Cannot reach node. Check Wi-Fi, allow local network access and enable this Studio origin on the host. Some browsers require trusted HTTPS.",
            _ if kind==Request::Discover && data["auth"]=="token"=>"This node needs an access token over HTTPS.",
            _ if kind==Request::Discover && data["auth"]=="pin"=>"This node needs a four-digit PIN.",
            _ if kind==Request::Discover=>"PIN pairing unavailable. Check the node version. For older nodes choose Engine explicitly.",
            _=>"Invalid pairing response. Reconnect from the host.",
        }.into();
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
impl Studio {
    fn pairing_link(&mut self, address: &str) -> Result<(), String> {
        use std::net::SocketAddrV4;
        let socket = address
            .parse::<SocketAddrV4>()
            .ok()
            .filter(|s| (s.ip().is_private() || s.ip().is_link_local()) && s.port() != 0)
            .ok_or("Invalid pairing link · scan the code in desktop Studio")?;
        if self.node.active || self.field.is_some() || self.desk.open || self.output_state().busy()
        {
            return Err("Finish editing and disconnect before scanning a pairing code".into());
        }
        self.node.configure(&format!("http://{socket}"))?;
        self.node.access = Access::Pair;
        self.node.scanned = true;
        self.node.notice =
            "Check this address against your desktop before entering its PIN.".into();
        if phone::compact(self.size) {
            self.phone_open("Node");
        } else {
            self.action("open:Node");
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn receive_pairing_link(&mut self) {
        use wasm_bindgen::prelude::*;
        #[wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(js_name=studioTakePairing)]
            fn take() -> String;
        }
        let address = take();
        if !address.is_empty()
            && let Err(e) = self.pairing_link(&address)
        {
            self.say(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pairing_is_private_explicit_and_never_replaces_a_session() {
        let mut s = Studio::new();
        s.size = p(360., 620.);
        for invalid in [
            "localhost:8787",
            "192.168.1.1:0",
            "10.0.0.1:8787?pin=1234",
            "127.0.0.1:8787",
            "host.tld:443",
            "8.8.8.8:80",
            "192.168.1.3:10/path",
        ] {
            assert!(s.pairing_link(invalid).is_err());
        }
        s.pairing_link("192.168.1.10:8787").unwrap();
        assert_eq!(s.layout.phone.panel, "Node");
        assert_eq!(s.node.address, "http://192.168.1.10:8787");
        assert!(s.node.access == Access::Pair && s.node.credential.is_empty());
        assert!(!s.node.active && s.node.pending.is_none());
        s.node.active = true;
        assert!(s.pairing_link("10.0.0.1:9000").is_err());
        assert_eq!(s.node.address, "http://192.168.1.10:8787");
    }
}
