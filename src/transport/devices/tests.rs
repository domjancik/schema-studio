use super::*;

fn hits(s: &Studio, w: f32) -> Vec<String> {
    let mut c = Canvas::default();
    let height = s.transport_panel(&mut c, rect(0., 0., w, 1200.), 0.);
    for h in &c.hits {
        assert!(h.r.x >= 11.99 && h.r.end().x <= w - 11.99 && h.r.end().y <= height + 0.01);
    }
    c.hits.into_iter().map(|h| h.key).collect()
}

#[test]
fn device_choices_are_explicit_unique_and_undoable() {
    let mut s = Studio::new();
    let before = s.doc.project.clone();
    let depth = s.undo.len();
    s.transport_action("dmx").unwrap();
    s.node.devices = Devices::remote(
        200,
        r#"{"open_dmx":true,"devices":[{"serial":"ABC","description":"A"},{"serial":"B-5","description":"B"},{"serial":"same","description":"C"},{"serial":"same","description":"D"},{"serial":"bad/serial","description":"E"}],"error":null}"#,
    );
    assert_eq!(s.doc.project, before);
    for width in [168., 220., 320., 488.] {
        let h = hits(&s, width);
        assert!(h.iter().any(|k| k == "tx:manual"));
        assert_eq!(h.iter().filter(|k| k.starts_with("tx:use:")).count(), 2);
    }
    for bad in ["use:same", "use:bad/serial", "use:missing"] {
        assert!(s.transport_action(bad).is_err())
    }
    assert_eq!(s.undo.len(), depth);
    s.transport_action("use:B-5").unwrap();
    assert_eq!(s.doc.project.output.device, "B-5");
    assert!(!s.doc.project.output.enabled);
    assert_eq!(s.undo.len(), depth + 1);
    s.transport_action("dmx").unwrap();
    s.node.devices = Devices::remote(
        200,
        r#"{"open_dmx":true,"devices":[{"serial":"ABC","description":"New adapter"}]}"#,
    );
    assert_eq!(s.node.devices.status("B-5").0, "Disconnected");
    assert!(s.transport_action("use:B-5").is_err());
    s.transport_action("dismiss").unwrap();
    assert_eq!(s.doc.project.output.device, "B-5");
    s.action("undo");
    assert_eq!(s.doc.project, before);
}

#[test]
fn unavailable_or_invalid_inventory_allows_manual_serial() {
    for (code, body) in [
        (0, ""),
        (401, ""),
        (404, ""),
        (200, "{}"),
        (
            200,
            r#"{"devices":[],"open_dmx":false,"error":"Unavailable"}"#,
        ),
    ] {
        let mut s = Studio::new();
        s.transport_action("dmx").unwrap();
        s.node.devices = Devices::remote(code, body);
        assert!(matches!(s.node.devices, Devices::Unavailable(_)));
        assert!(hits(&s, 220.).iter().any(|k| k == "tx:manual"));
        s.transport_action("manual").unwrap();
        assert_eq!(s.field.unwrap().key, "tx:serial");
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "requires an attached FTDI device, enumerates only"]
fn attached_usb_picker() {
    let mut s = Studio::new();
    let before = s.doc.project.clone();
    s.transport_action("dmx").unwrap();
    s.node.devices = Devices::native();
    let start = std::time::Instant::now();
    while s.node.devices.busy() && start.elapsed().as_secs() < 10 {
        s.sync_node();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let Devices::Found(list, true) = &s.node.devices else {
        panic!("USB scan failed: {}", s.node.devices.status("").0)
    };
    let keys = hits(&s, 310.);
    let count = keys.iter().filter(|k| k.starts_with("tx:use:")).count();
    println!(
        "Found {} adapter(s), {count} selectable. {}",
        list.len(),
        s.node.devices.status("").0
    );
    assert!(count > 0);
    assert_eq!(s.doc.project, before);
    let key = keys.iter().find(|k| k.starts_with("tx:use:")).unwrap();
    s.action(key);
    assert_eq!(
        s.doc.project.output.device,
        key.trim_start_matches("tx:use:")
    );
    assert!(!s.doc.project.output.enabled);
    s.action("undo");
    assert_eq!(s.doc.project, before);
}
