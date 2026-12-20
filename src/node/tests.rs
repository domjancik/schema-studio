use super::*;
fn connect(s: &mut Studio) -> EngineSession {
    let mut project = seed();
    project.name = "Separate node".into();
    let mut engine = EngineSession::new(project).unwrap();
    let n = &mut s.node;
    n.active = true;
    n.capabilities = Capabilities {
        scene_editing: Some(true),
        network_output: Some(false),
        usb_output: Some(false),
    };
    n.receive(
        Request::State,
        200,
        &serde_json::to_string(&engine.advance(0.02).unwrap().compact()).unwrap(),
    );
    assert!(n.ready());
    engine
}

#[test]
fn remote_inventory_is_independent_of_sender_support() {
    let mut s = Studio::new();
    let _remote = connect(&mut s);
    let before = s.doc.project.clone();
    s.node.pending = Some(Request::State);
    s.node.scan_devices();
    assert!(matches!(s.node.pending, Some(Request::State)));
    assert!(matches!(s.node.devices, crate::transport::Devices::Queued));
    s.node.pending = None;
    s.node.receive(Request::Devices, 200, r#"{"open_dmx":false,"devices":[{"serial":"TEST_USB","description":"FTDI USB","device_type":3}],"error":null}"#);
    assert!(matches!(
        s.node.devices,
        crate::transport::Devices::Found(_, false)
    ));
    assert!(s.node.devices.unique("TEST_USB"));
    s.node.receive(Request::Devices, 404, "");
    assert!(matches!(
        s.node.devices,
        crate::transport::Devices::Unavailable(_)
    ));
    assert!(s.node.ready());
    assert_eq!(s.doc.project, before);
}

#[test]
fn access_denial_stops_polling_and_discards_pending_writes() {
    for kind in [Request::Capabilities, Request::State, Request::Send] {
        for status in [401, 403] {
            let mut s = Studio::new();
            let _remote = connect(&mut s);
            s.node.address = "https://example.invalid/desk".into();
            s.node_action("pull").unwrap();
            s.node_action("accept").unwrap();
            let local = s.doc.project.clone();
            s.node.following = Some(s.serial);
            s.node.sending = Some(local.clone());
            s.node.receive(kind, status, "untrusted login response");
            s.node.tick();
            assert_eq!(s.node.badge().0, "Denied");
            assert!(!s.node.active && !s.node.ready());
            assert!(s.node.pending.is_none() && s.node.sending.is_none());
            assert!(s.node.following.is_none() && s.node.checkout.is_none());
            assert_eq!(s.node.address, "https://example.invalid/desk");
            assert!(!s.node.error.contains("untrusted"));
            assert_eq!(s.doc.project, local);
        }
    }
}

#[test]
fn invalid_portal_pin_is_local_and_secrets_never_enter_canvas_or_project() {
    let mut s = Studio::new();
    s.node.configure("http://127.0.0.1:8753").unwrap();
    s.node_action("portal").unwrap();
    s.node_action("connect").unwrap();
    s.commit_text("00731");
    s.frame(p(1440., 900.));
    assert!(
        s.canvas
            .ops
            .iter()
            .all(|op| !matches!(op,Shape::Text(_,text,..) if text.contains("00731")))
    );
    assert!(
        !serde_json::to_string(&s.controls())
            .unwrap()
            .contains("00731")
    );
    s.key("enter", false);
    assert!(s.node.pending.is_none() && !s.node.active && s.undo.is_empty());
    assert!(s.node.notice.contains("digits"));
    s.node.receive(Request::Login, 429, "");
    assert!(s.node.check_address().is_err());
    s.node_action("engine").unwrap();
    assert!(s.node.check_address().is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn portal_login_keeps_leading_zero_cookie_origin_and_logs_out() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    let origin = url.clone();
    let state = serde_json::to_string(&EngineSession::new(seed()).unwrap().publication()).unwrap();
    let task = std::thread::spawn(move || {
        for (request, status, headers, body) in [
            (
                "GET /login ",
                200,
                "Set-Cookie: schema_login=test+nonce; Path=/; HttpOnly\r\n",
                r#"<input type="hidden" name="nonce" value="test+nonce">"#,
            ),
            (
                "POST /login ",
                303,
                "Set-Cookie: schema_admin=test-session; HttpOnly; SameSite=Strict; Path=/\r\nLocation: /admin\r\n",
                "",
            ),
            ("GET /api/preview ", 404, "", ""),
            ("GET /api/state/compact ", 200, "", state.as_str()),
            (
                "GET /api/output/devices ",
                200,
                "",
                r#"{"open_dmx":true,"devices":[{"serial":"TEST_USB","description":"Open DMX","device_type":5}],"error":null}"#,
            ),
            ("POST /portal/logout ", 303, "Location: /login\r\n", ""),
        ] {
            let (mut stream, _) = server.accept().unwrap();
            let mut r = BufReader::new(&stream);
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert!(line.starts_with(request), "{line}");
            let mut h = BTreeMap::new();
            loop {
                line.clear();
                if r.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
                let (k, v) = line.trim().split_once(':').unwrap();
                h.insert(k.to_ascii_lowercase(), v.trim().to_string());
            }
            assert!(!h.contains_key("x-schema-token"));
            if request.starts_with("POST") {
                assert_eq!(h["origin"], origin)
            }
            if request == "POST /login " {
                assert_eq!(h["cookie"], "schema_login=test+nonce");
                assert_eq!(h["content-type"], "application/x-www-form-urlencoded");
                let mut buf = vec![0; h["content-length"].parse().unwrap()];
                r.read_exact(&mut buf).unwrap();
                assert_eq!(buf, b"nonce=test%2Bnonce&pin=004512");
            } else if request != "GET /login " {
                assert_eq!(h["cookie"], "schema_admin=test-session")
            }
            write!(stream,"HTTP/1.1 {status} Test\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let mut s = Studio::new();
    s.node.configure(&url).unwrap();
    s.node_action("portal").unwrap();
    s.node_action("connect").unwrap();
    s.commit_text("004512");
    s.key("enter", false);
    let start = Instant::now();
    while s.node.active && !s.node.ready() && start.elapsed() < Duration::from_secs(6) {
        s.sync_node();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(s.node.ready(), "{}", s.node.error);
    assert!(s.node.writable());
    assert_eq!(s.node.credential, "test-session");
    let before = s.doc.project.clone();
    s.transport_action("dmx").unwrap();
    while s.node.devices.busy() && start.elapsed() < Duration::from_secs(8) {
        s.sync_node();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(s.node.devices.unique("TEST_USB"));
    assert_eq!(s.doc.project, before);
    s.node_action("disconnect").unwrap();
    while s.node.active && start.elapsed() < Duration::from_secs(9) {
        s.sync_node();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!s.node.active && s.node.credential.is_empty() && s.node.notice.is_empty());
    assert!(!s.node.devices.unique("TEST_USB"));
    task.join().unwrap();
}

#[test]
fn authenticated_edit_keeps_the_remote_transport_out_of_the_command() {
    let mut s = Studio::new();
    let _host = connect(&mut s);
    s.node.access = Access::Portal;
    s.node.capabilities = Capabilities::default();
    // Synthetic publication only. No enabled project enters an engine.
    s.node.latest.as_mut().unwrap().project.output.enabled = true;
    s.node_action("pull").unwrap();
    s.node_action("accept").unwrap();
    assert!(!s.doc.project.output.enabled);
    assert!(!s.node.has_changes());
    assert!(s.node_action("preview").is_err());
    assert!(s.node_action("arm").is_err());
    s.action("bypass");
    s.node_action("review").unwrap();
    let body = &s.node.proposal.as_ref().unwrap().body;
    assert!(body.contains("apply_content") && !body.contains("set_output"));
    s.node_action("cancel").unwrap();
    assert!(s.node_action("send").is_err());
    assert!(s.node.pending.is_none());
    s.node.capabilities.scene_editing = Some(false);
    assert!(s.node_action("review").is_err());
}

#[test]
fn origins_preserve_prefixes_and_reject_embedded_secrets() {
    assert_eq!(
        endpoint(" https://node:443/rig/api/ ").unwrap(),
        "https://node:443/rig"
    );
    assert_eq!(endpoint("http://[::1]:8080").unwrap(), "http://[::1]:8080");
    for url in [
        "",
        "http://",
        "file:///a",
        "http://example:99999",
        "https://a@b",
        "http://host?token=1",
        "http://a\\b",
        "http://x/#a",
        "http://a:0",
        "https://x/../a",
    ] {
        assert!(endpoint(url).is_err(), "{url}")
    }
}

#[test]
fn connection_is_non_destructive_and_stale_edits_never_replay() {
    let mut s = Studio::new();
    let old = s.doc.project.clone();
    let mut remote = connect(&mut s);
    assert_eq!(s.doc.project, old);
    assert!(s.node_action("accept").is_err());
    s.node_action("pull").unwrap();
    s.node_action("accept").unwrap();
    assert_eq!(s.doc.project.name, "Separate node");
    s.action("fixturemodel:dimmer");
    s.node_action("review").unwrap();
    let p = s.node.proposal.take().unwrap();
    let body: Value = serde_json::from_str(&p.body).unwrap();
    let rev = body["expected_revision"].as_u64();
    assert_eq!(rev, Some(0));
    let cmd = serde_json::from_value::<Command>(body["command"].clone()).unwrap();
    assert!(matches!(cmd, Command::SetFixture { .. }));
    let applied = remote.command(cmd.clone(), rev).unwrap();
    assert!(remote.command(cmd, rev).is_err());
    s.node.sending = Some(s.doc.project.clone());
    s.node
        .receive(Request::Send, 200, &json!({"revision":applied}).to_string());
    assert!(!s.node.ready());
    s.node.receive(
        Request::State,
        200,
        &serde_json::to_string(&remote.publication()).unwrap(),
    );
    assert!(s.node.notice.starts_with("Verified"));
    assert_eq!(s.node.checkout.as_ref().unwrap().revision, applied);
    s.history_step(false);
    s.node_action("review").unwrap();
    s.node.receive(Request::State, 503, "");
    assert!(!s.node.ready() && s.node.proposal.is_none());
    assert!(s.node_action("send").is_err());
    s.node.sending = Some(s.doc.project.clone());
    s.node.receive(Request::Send, 409, "");
    assert!(s.node.checkout.is_none() && s.node.sending.is_none());
    s.node_action("disconnect").unwrap();
    s.history_step(false);
    assert_eq!(s.doc.project, old);
}

#[test]
fn requires_capture_capability_and_exact_revision() {
    let mut s = Studio::new();
    let mut remote = connect(&mut s);
    s.node_action("pull").unwrap();
    s.node_action("accept").unwrap();
    s.action("fixturemodel:dimmer");
    s.node.capabilities.usb_output = Some(true);
    assert!(s.node_action("review").is_err());
    s.node.capabilities.usb_output = Some(false);
    s.node_action("review").unwrap();
    s.history_step(false);
    assert!(s.node_action("send").is_err());
    remote
        .command(
            Command::RemoveFixture {
                fixture: "fixture-2".into(),
            },
            Some(0),
        )
        .unwrap();
    s.node.receive(
        Request::State,
        200,
        &serde_json::to_string(&remote.publication()).unwrap(),
    );
    assert!(s.node.checkout.is_none());
    assert_eq!(s.doc.project.fixtures.len(), 8);
    s.node.receive(Request::State, 200, "<html>");
    assert!(!s.node.ready());
    assert!(s.node_action("accept").is_err());
}

#[test]
fn following_imports_newer_edits_only_until_an_editor_change() {
    let mut s = Studio::new();
    let mut remote = connect(&mut s);
    s.node_action("pull").unwrap();
    s.node_action("accept").unwrap();
    s.node_action("follow").unwrap();
    s.node.next = now() + 10.;
    let mut lamp = remote.publication().project.fixtures[0].clone();
    lamp.name = "West wash".into();
    remote
        .command(Command::SetFixture { fixture: lamp }, Some(0))
        .unwrap();
    s.node.receive(
        Request::State,
        200,
        &serde_json::to_string(&remote.publication()).unwrap(),
    );
    s.sync_node();
    assert_eq!(s.doc.project.fixtures[0].name, "West wash");
    s.action("fixturemodel:dimmer");
    s.sync_node();
    assert!(s.node.following.is_none());
    assert!(s.node_action("follow").is_err());
    s.node_action("review").unwrap();
    assert!(s.node.proposal.as_ref().unwrap().details[0].contains("West wash"));
}
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
#[path = "../../Examples/capture_node.rs"]
mod sample;
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_roundtrip_checks_the_server_publication_after_writing() {
    use std::{
        net::TcpListener,
        time::{Duration, Instant},
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let mut s = Studio::new();
    s.node.configure(&format!("http://{host}")).unwrap();
    let task = std::thread::spawn(move || {
        let mut remote = EngineSession::new(seed()).unwrap();
        remote.advance(0.01).unwrap();
        for _ in 0..4 {
            let (socket, _) = listener.accept().unwrap();
            sample::serve(socket, &host, "http://127.0.0.1:8751", &mut remote).unwrap()
        }
        remote.publication().project
    });
    let settle = |s: &mut Studio| {
        let start = Instant::now();
        while !s.node.ready() && start.elapsed() < Duration::from_secs(8) {
            s.sync_node();
            std::thread::sleep(Duration::from_millis(8))
        }
        assert!(s.node.ready(), "{}", s.node.error)
    };
    s.node_action("connect").unwrap();
    settle(&mut s);
    for op in ["pull", "accept"] {
        s.node_action(op).unwrap()
    }
    s.action("fixturemodel:dimmer");
    s.node_action("review").unwrap();
    s.node_action("send").unwrap();
    settle(&mut s);
    assert!(s.node.notice.contains("Verified"), "{}", s.node.notice);
    assert_eq!(task.join().unwrap(), s.doc.project);
    s.node_action("disconnect").unwrap();
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_http_probes_and_reads_without_conditional_writes() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/demo", listener.local_addr().unwrap());
    let mut remote = EngineSession::new(seed()).unwrap();
    let state = serde_json::to_string(&remote.advance(0.02).unwrap()).unwrap();
    let task = std::thread::spawn(move || {
        for (path, status, response) in [
            ("capabilities", 404, "{}"),
            ("state/compact", 404, "{}"),
            ("state", 200, state.as_str()),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = BufReader::new(&stream);
            let mut line = String::new();
            request.read_line(&mut line).unwrap();
            assert!(line.starts_with(&format!("GET /demo/api/{path} ")));
            for l in request.lines() {
                if l.unwrap().is_empty() {
                    break;
                }
            }
            write!(stream,"HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",response.len()).unwrap();
        }
    });
    let mut node = Connection {
        address,
        ..Default::default()
    };
    node.connect().unwrap();
    let start = Instant::now();
    while !node.ready() && start.elapsed() < Duration::from_secs(6) {
        node.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(node.ready(), "{}", node.error);
    assert!(!node.writable());
    node.stop();
    task.join().unwrap();
}
