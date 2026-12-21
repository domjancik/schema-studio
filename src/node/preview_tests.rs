use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

fn wait_for(s: &mut Studio, check: impl Fn(&Studio) -> bool) {
    let start = Instant::now();
    while !check(s) && start.elapsed() < Duration::from_secs(7) {
        s.sync_node();
        std::thread::sleep(Duration::from_millis(4));
    }
    assert!(check(s), "{} {}", s.node.notice, s.node.error);
}

#[test]
fn late_color_ack_updates_the_baseline_without_accepting_a_canceled_sample() {
    let mut s = Studio::new();
    s.doc.switch("fixture-1".into(), 0);
    s.doc.selection = 7;
    let draft = s.doc.authored().unwrap();
    s.node.preview.current = Some(draft.clone());
    s.node.preview.accepted = Some(s.serial);
    s.action("field:prop:Color");
    s.commit_text("coral");
    s.sync_audition();
    let mut sample = draft.clone();
    let command = s
        .node
        .preview
        .color
        .as_ref()
        .unwrap()
        .overlay(&mut sample)
        .unwrap();
    assert_ne!(sample, draft);
    assert!(matches!(command, Command::SetProperty { .. }));
    assert!(Connection::reproduces(&draft, &sample, &command).unwrap());
    s.node.preview.inflight = Some((Some(s.serial), sample.clone()));
    s.key("escape", false);
    s.node.preview_reply(
        Request::Update,
        200,
        r#"{"active":true,"seq":1,"version":1,"revision":0,"expires_in_ms":15000}"#,
    );
    assert!(s.node.preview.color.is_none());
    assert_eq!(s.node.preview.current, Some(sample));
    assert_eq!(s.node.preview.accepted, None);
    assert!(!s.node.can_commit(s.serial));
    assert_eq!(s.doc.authored().unwrap(), draft);
}

#[test]
fn partial_updates_are_refused_and_unknown_preview_versions_stay_off() {
    let project = seed();
    let mut mixed = project.clone();
    mixed.fixtures[0].dimmer = 0.235;
    mixed.fixtures[1].name = "Repatch".into();
    assert!(Connection::preview_delta(&project, &mixed, false).is_err());
    let mut p = Preview::default();
    p.probe(
        200,
        r#"{"version":2,"active":false,"revision":1,"expires_in_ms":0}"#,
    );
    assert!(!p.supported);
}
#[test]
fn authenticated_preview_is_sequenced_temporary_and_commit_is_explicit() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let task = std::thread::spawn(move || {
        let mut authored = EngineSession::new(seed()).unwrap();
        let mut draft = EngineSession::new(seed()).unwrap();
        let mut seq = 0;
        let mut active = false;
        let mut requests = vec![];
        let mut committed = false;
        for con in listener.incoming() {
            let mut stream = con.unwrap();
            let mut r = BufReader::new(&stream);
            let mut request = String::new();
            r.read_line(&mut request).unwrap();
            let mut h = BTreeMap::new();
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
                let (k, v) = line.trim().split_once(':').unwrap();
                h.insert(k.to_ascii_lowercase(), v.trim().to_string());
            }
            assert_eq!(h["x-schema-token"], "trial");
            let mut status = 200;
            let mut done = false;
            let mut body = json!({"version":1,"revision":0,"active":false,"expires_in_ms":0});
            if request.starts_with("GET /api/capabilities ") {
                status = 404
            } else if request.starts_with("GET /api/state/compact ") {
                done = committed;
                body = serde_json::to_value(authored.advance(0.01).unwrap().compact()).unwrap();
            } else if request.starts_with("POST /api/preview ") {
                let mut bytes = vec![0; h["content-length"].parse().unwrap()];
                r.read_exact(&mut bytes).unwrap();
                let cmd: Value = serde_json::from_slice(&bytes).unwrap();
                let action = cmd["action"].as_str().unwrap();
                requests.push(action.to_string());
                assert_eq!(authored.publication().snapshot.revision, 0);
                if action != "start" {
                    assert!(active);
                    assert_eq!(cmd["lease"], "opaque")
                }
                if matches!(action, "start" | "update" | "commit") {
                    assert_eq!(cmd["expected_revision"], 0)
                }
                match action {
                    "start" => {
                        assert!(!active);
                        active = true;
                        body["lease"] = json!("opaque");
                        seq = 0;
                        draft = EngineSession::new(seed()).unwrap()
                    }
                    "update" => {
                        seq += 1;
                        assert_eq!(cmd["seq"], seq);
                        assert!(matches!(
                            cmd["command"]["type"].as_str(),
                            Some("set_dimmer" | "batch" | "replace_layer")
                        ));
                        draft
                            .command(
                                serde_json::from_value(cmd["command"].clone()).unwrap(),
                                None,
                            )
                            .unwrap();
                    }
                    "keepalive" => {}
                    "cancel" => {
                        active = false;
                        assert_eq!(authored.publication().project, seed())
                    }
                    "commit" => {
                        assert_eq!(cmd["seq"], seq);
                        active = false;
                        let change = Connection::delta(
                            &authored.publication().project,
                            &draft.publication().project,
                            false,
                        )
                        .unwrap()
                        .unwrap();
                        authored.command(change, Some(0)).unwrap();
                        body["revision"] = json!(1);
                        committed = true
                    }
                    _ => panic!("unexpected preview operation"),
                }
                if active {
                    body["active"] = json!(true);
                    body["seq"] = json!(seq);
                    body["expires_in_ms"] = json!(15000)
                }
            } else {
                assert!(request.starts_with("GET /api/preview "))
            }
            let text = body.to_string();
            write!(
                stream,
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            )
            .unwrap();
            if done {
                break;
            }
        }
        (requests, authored.publication().project)
    });
    let mut s = Studio::new();
    s.node.configure(&address).unwrap();
    s.node.access = Access::Engine;
    s.node.authenticate("trial".into()).unwrap();
    wait_for(&mut s, |s| s.node.ready());
    for key in ["pull", "accept", "preview", "cancel", "preview", "arm"] {
        s.node_action(key).unwrap()
    }
    wait_for(&mut s, |s| s.node.preview.accepted == Some(s.serial));
    s.preview = true;
    s.edit("Drag", |doc| {
        doc.project.fixtures[0].dimmer = 0.321;
        Ok(())
    })
    .unwrap();
    s.preview = false;
    assert_ne!(s.doc.project.fixtures[0].dimmer, 0.321);
    // Exercise the live slider path without committing the dragged value.
    s.node.preview.sent -= 1.;
    s.node.drive_preview(&s.doc, s.serial, true);
    assert!(s.node.pending == Some(Request::Update));
    s.action("bypass");
    wait_for(&mut s, |s| s.node.can_commit(s.serial));
    assert_eq!(s.node.preview.seq, 2);
    s.node.preview.renewed -= 5.;
    s.node.preview.sent -= 1.;
    s.sync_node();
    assert!(s.node.pending == Some(Request::Renew));
    wait_for(&mut s, |s| s.node.pending.is_none());
    s.node_action("review").unwrap();
    s.node_action("cancel").unwrap();
    s.node_action("stop").unwrap();
    wait_for(&mut s, |s| s.node.ready() && !s.node.previewing());
    assert!(s.node.has_changes());
    for key in ["preview", "arm"] {
        s.node_action(key).unwrap()
    }
    wait_for(&mut s, |s| s.node.can_commit(s.serial));
    s.node_action("review").unwrap();
    s.node_action("send").unwrap();
    wait_for(&mut s, |s| s.node.notice.starts_with("Verified"));
    let (actions, project) = task.join().unwrap();
    assert_eq!(
        actions,
        [
            "start",
            "update",
            "update",
            "keepalive",
            "cancel",
            "start",
            "update",
            "commit"
        ]
    );
    assert_eq!(project, s.doc.project);
    assert!(!s.node.previewing() && !s.node.has_changes());
}
