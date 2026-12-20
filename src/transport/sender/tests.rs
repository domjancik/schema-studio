use super::*;
use std::net::UdpSocket;
use std::sync::mpsc::{self, Sender};

fn wait_until(mut ok: impl FnMut() -> bool) {
    let now = Instant::now();
    while !ok() {
        assert!(now.elapsed() < Duration::from_secs(4), "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}
struct Recorder(Sender<Vec<u8>>);
impl Sink for Recorder {
    fn write(&mut self, config: &OutputConfig, f: &Snapshot) -> Result<(), String> {
        assert!(f.destination_universes.is_empty());
        assert_eq!(f.universes.len(), 1);
        self.0.send(f.universes[&config.universe].clone()).unwrap();
        Ok(())
    }
}
fn usb() -> Project {
    let mut project = seed();
    project.output.transport = OutputTransport::OpenDmx;
    project.output.fps = 40;
    project.output.device = "FAKE".into();
    project
}
#[test]
fn review_requires_fresh_explicit_confirmation_and_never_enters_history() {
    let mut s = Studio::new();
    let before = s.doc.project.clone();
    assert!(s.transport_action("output:confirm").is_err());
    s.rig.tick = 1;
    s.rig.revision = s.serial;
    s.transport_action("output:review").unwrap();
    for w in [168., 230., 416.] {
        let mut c = Canvas::default();
        let height = s.transport_panel(&mut c, rect(0., 0., w, 1200.), 0.);
        for key in ["tx:output:cancel", "tx:output:confirm"] {
            let hit = c.hits.iter().find(|h| h.key == key).unwrap();
            assert!(hit.r.x >= 11.99 && hit.r.end().x <= w - 11.99 && hit.r.end().y <= height);
        }
    }
    s.serial += 1;
    s.rig.revision = s.serial;
    assert!(s.transport_action("output:confirm").is_err());
    s.transport_action("output:review").unwrap();
    s.transport_action("output:cancel").unwrap();
    assert!(s.transport_action("output:confirm").is_err());
    s.mode = "trial".into();
    assert!(s.transport_action("output:review").is_err());
    assert_eq!(before, s.doc.project);
    assert!(s.undo.is_empty() && !s.output_state().busy());
    s.action("op:open");
    s.action("tx:output:setup");
    assert!(!s.desk.open);
    assert!(s.layout.items.values().any(|name| name == "Transport"));
}
#[test]
fn usb_uses_selected_universe_only_and_stops_on_mismatch() {
    let mut p = usb();
    p.fixtures[0].universe = 2;
    p.output.universe = 3;
    assert!(Plan::new(&p, 7).is_err());
    p.output.universe = 2;
    let plan = Plan::new(&p, 7).unwrap();
    let mut engine = EngineSession::new(p.clone()).unwrap();
    let frame = engine.advance(1. / 60.).unwrap().snapshot;
    let expected = frame.universes[&2].clone();
    assert!(expected.iter().any(|&b| b > 0));
    let (tx, rx) = mpsc::channel();
    let mut port = Port::default();
    port.launch(plan, move |_| Ok(Recorder(tx))).unwrap();
    for _ in 0..4 {
        port.bus.publish(6, &p, &frame, "");
    }
    assert!(rx.recv_timeout(Duration::from_millis(45)).is_err());
    wait_until(|| {
        port.bus.publish(7, &p, &frame, "");
        port.bus.state().frames > 0
    });
    assert_eq!(rx.try_recv().unwrap(), expected);
    p.output.device = "CHANGED".into();
    port.bus.publish(8, &p, &frame, "");
    wait_until(|| !port.bus.state().busy());
    assert_eq!(port.bus.state().note, "Output changed");
    assert_eq!(rx.try_iter().last(), Some(vec![0; 512]));
}
#[test]
fn standalone_worker_sends_evaluated_frames_releases_blackout_and_stops_on_repatch() {
    let mut s = Studio::new();
    s.transport_write("serial", json!("FAKE")).unwrap();
    let before = s.doc.project.clone();
    let undo = s.undo.len();
    let (tx, rx) = mpsc::channel();
    let plan = Plan::new(&before, s.serial).unwrap();
    s.link.port.launch(plan, move |_| Ok(Recorder(tx))).unwrap();
    let sample = |dark: bool| {
        let mut match_frame = Vec::new();
        wait_until(|| {
            if let Ok(v) = rx.try_recv() {
                if v.iter().all(|b| *b == 0) == dark {
                    match_frame = v;
                    return true;
                }
            }
            false
        });
        assert_eq!(match_frame.len(), 512);
    };
    sample(false);
    assert!(s.node_action("connect").is_err());
    assert!(s.probe_action("send").is_err());
    s.action("black");
    sample(true);
    s.action("black");
    sample(false);
    assert_eq!(s.doc.project, before);
    assert_eq!(s.undo.len(), undo);
    assert!(!s.doc.project.output.enabled);
    s.transport_write("universe", json!(8)).unwrap();
    wait_until(|| !s.output_state().busy());
    assert_eq!(rx.try_iter().last(), Some(vec![0; 512]));
    s.action("undo");
    assert!(!s.output_state().busy());
}
#[test]
fn failed_open_does_not_retry_or_resume() {
    let p = usb();
    let mut port = Port::default();
    port.launch::<Recorder>(Plan::new(&p, 0).unwrap(), |_| Err("Disconnected".into()))
        .unwrap();
    let snap = EngineSession::new(p.clone())
        .unwrap()
        .advance(0.01)
        .unwrap()
        .snapshot;
    port.bus.publish(0, &p, &snap, "");
    wait_until(|| !port.bus.state().busy());
    assert!(port.bus.state().failed);
    assert_eq!(port.bus.state().note, "Disconnected");
    port.bus.publish(0, &p, &snap, "");
    assert!(!port.bus.state().busy());
}
#[test]
fn native_artnet_loopback_routes_and_zeroes_both_destinations() {
    let socket = || {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        s
    };
    let main = socket();
    let other = socket();
    let mut p = seed();
    p.output.target = main.local_addr().unwrap().to_string();
    p.output.destinations.clear();
    p.output.destinations.insert(
        "Side".into(),
        Destination {
            target: other.local_addr().unwrap().to_string(),
            channels_per_universe: 512,
        },
    );
    p.fixtures[0].output = "Side".into();
    p.fixtures[0].universe = 2;
    let snap = EngineSession::new(p.clone())
        .unwrap()
        .advance(1. / 60.)
        .unwrap()
        .snapshot;
    let mut port = Port::default();
    port.launch(Plan::new(&p, 1).unwrap(), Native::open)
        .unwrap();
    wait_until(|| {
        port.bus.publish(1, &p, &snap, "");
        port.bus.state().frames > 0
    });
    drop(port);
    let check = |s: &UdpSocket, u: u16, expected: &[u8]| {
        let mut b = [0u8; 530];
        let mut seq = 0;
        loop {
            assert_eq!(s.recv(&mut b).unwrap(), 530);
            assert_eq!(&b[..8], b"Art-Net\0");
            assert_eq!(u16::from_le_bytes([b[14], b[15]]), u);
            if seq != 0 && b[18..].iter().all(|c| *c == 0) {
                break;
            }
            assert_eq!(&b[18..], expected);
            seq = b[12];
        }
        seq
    };
    assert_eq!(
        check(&main, 0, &snap.universes[&0]),
        check(&other, 2, &snap.destination_universes["Side"][&2])
    );
}

#[test]
fn transport_buttons_control_session_only_and_show_can_stop_it() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let target = socket.local_addr().unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(120)))
        .unwrap();
    let mut s = Studio::new();
    s.link.port.local_receiver = Some(target);
    s.transport_write("target", json!(target.to_string()))
        .unwrap();
    wait_until(|| {
        if let Some(data) = s.link.poll() {
            s.ingest(data)
        }
        s.rig.tick > 0 && s.rig.revision == s.serial
    });
    let saved = s.doc.project.clone();
    let edits = s.undo.len();
    s.action("tx:output:review");
    let mut bytes = [0; 530];
    assert!(socket.recv(&mut bytes).is_err());
    s.action("tx:output:confirm");
    wait_until(|| s.output_state().frames > 0);
    assert_eq!(socket.recv(&mut bytes).unwrap(), 530);
    assert!(bytes[18..].iter().any(|v| *v != 0));
    assert_eq!(s.doc.project, saved);
    assert_eq!(s.undo.len(), edits);
    s.frame(p(1440., 900.));
    assert!(s.canvas.hits.iter().any(|h| h.key == "tx:output:stop"));
    s.action("op:open");
    s.action("op:tab:4");
    s.frame(p(1440., 900.));
    assert!(s.canvas.hits.iter().any(|h| h.key == "tx:output:stop"));
    s.action("tx:output:stop");
    wait_until(|| !s.output_state().busy());
    let mut zero = false;
    while socket.recv(&mut bytes).is_ok() {
        zero = bytes[18..].iter().all(|v| *v == 0)
    }
    assert!(zero);
    assert!(!s.doc.project.output.enabled);
}

#[test]
fn stalled_evaluation_ends_the_session_with_a_zero_frame() {
    let p = usb();
    let snap = EngineSession::new(p.clone())
        .unwrap()
        .advance(0.01)
        .unwrap()
        .snapshot;
    let mut port = Port::default();
    let (tx, rx) = mpsc::channel();
    port.launch(Plan::new(&p, 0).unwrap(), move |_| Ok(Recorder(tx)))
        .unwrap();
    wait_until(|| {
        port.bus.publish(0, &p, &snap, "");
        port.bus.state().frames > 0
    });
    wait_until(|| !port.bus.state().busy());
    assert_eq!(port.bus.state().note, "Engine frames stalled");
    assert_eq!(rx.try_iter().last(), Some(vec![0; 512]));
}
