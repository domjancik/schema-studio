use super::*;
use commands::{Trigger, catalog};
use winit::event::TouchPhase::*;

fn open() -> Studio {
    let mut s = Studio::new();
    s.action("driverhome");
    s.frame(p(390., 844.));
    s.action("dial:hand");
    s.frame(s.size);
    s
}
#[test]
fn semantic_path_has_no_history_and_driver_returns_to_owner() {
    let mut s = open();
    let doc = json!(s.doc.project);
    let old = s.doc.selection;
    let t = Trigger::Signal {
        source: "controller".into(),
        address: "pad/up".into(),
    };
    let entry = catalog().iter().find(|e| e.id == "dial:child").unwrap();
    s.bindings = s.bindings.changed(entry, vec![t.clone()], false).unwrap();
    s.trigger(t, false);
    assert_eq!(s.doc.selection, 7);
    s.key("arrowdown", false);
    assert_eq!(s.doc.selection, old);
    s.action("dial:driver");
    assert_eq!(s.doc.route.len(), 1);
    s.action("dial:parent");
    assert_eq!(s.doc.selection, old);
    assert!(s.doc.route.is_empty());
    s.action("dial:next-fixture");
    assert_eq!(s.doc.fixture, "fixture-2");
    s.action("dial:next-layer");
    assert_eq!(s.doc.layer, 1);
    s.action("dial:prev-layer");
    s.action("dial:prev-fixture");
    assert_eq!(s.doc.fixture, "fixture-1");
    assert_eq!(json!(s.doc.project), doc);
    assert!(s.undo.is_empty());
    s.action("dial:close");
    assert!(!s.layout.phone.handheld);
}
#[test]
fn handheld_pickers_jump_without_writing_or_losing_the_current_driver() {
    let mut s = open();
    let original = json!(s.doc.project);
    s.action("dial:driver");
    let driver = s.doc.selection;
    for (key, row) in [("fixture", 1), ("layer", 0)] {
        s.action(&format!("refs:dial-{key}"));
        assert!(s.selector.is_some());
        s.action(&format!("ref:{row}"));
        assert_eq!(s.doc.selection, driver);
        assert_eq!(s.doc.route.len(), 1);
    }
    s.action("refs:dial-fixture");
    s.action("ref:0");
    assert_eq!(s.doc.fixture, DIR);
    s.action("refs:dial-fixture");
    let menu = s.selector.as_mut().unwrap();
    let bounds = menu.bounds;
    menu.query = "fixture-2".into();
    menu.filter();
    s.frame(s.size);
    let filtered = s.selector.as_ref().unwrap().bounds;
    assert_eq!(bounds.y, filtered.y);
    s.key("enter", false);
    assert_eq!(s.doc.fixture, "fixture-2");
    s.action("refs:dial-layer");
    s.action("ref:1");
    assert_eq!(s.doc.layer, 1);
    s.action("refs:dial-layer");
    s.key("escape", false);
    assert!(s.selector.is_none());
    assert_eq!(s.doc.layer, 1);
    s.action("dial:prev-layer");
    assert_eq!(s.doc.layer, 0);
    assert!(s.dial.hand && s.dial.open);
    assert_eq!(json!(s.doc.project), original);
    assert!(s.undo.is_empty());
}
#[test]
fn handheld_picker_rejects_stale_targets_and_preserves_multiple_selection() {
    let mut s = open();
    s.multi = true;
    assert!(s.open_reference("dial-fixture").is_err());
    assert!(s.selector.is_none());
    s.multi = false;
    s.action("refs:dial-layer");
    s.action("dial:next-fixture");
    assert!(s.reference_action("1").is_err());
    assert_eq!(s.doc.fixture, "fixture-2");
    assert_eq!(s.doc.layer, 0);
    assert!(s.selector.is_none());
    assert!(s.undo.is_empty());
}
#[test]
fn mapped_driver_endpoint_round_trip_and_undo() {
    let mut s = open();
    s.action("dial:next");
    assert_eq!(s.dial_target().as_deref(), Some("min:Value"));
    s.action("dial:fine");
    s.action("dial:plus");
    assert_eq!(s.read("min:Value"), json!(0.041));
    assert_eq!(s.undo.len(), 1);
    s.action("undo");
    assert_eq!(s.read("min:Value"), json!(0.04));
    s.action("dial:exact");
    assert_eq!(s.field.as_ref().unwrap().key, "min:Value");
    s.key("escape", false);
    s.action("dial:close");
    s.key("w", false);
    assert!(s.dial.open);
    s.key("escape", false);
    assert!(!s.dial.open);
}
#[test]
fn rgb_channel_honors_opacity_and_other_components() {
    let mut s = open();
    s.action("dial:child");
    s.write("prop:Color", json!("#546abb88")).unwrap();
    assert_eq!(s.dial_target().as_deref(), Some("rgb:Red:Color"));
    s.action("dial:fine");
    s.action("dial:plus");
    assert_eq!(s.read("prop:Color"), json!("#556abb88"));
    s.action("undo");
    assert_eq!(s.read("prop:Color"), json!("#546abb88"));
    assert!(s.write("rgb:Green:Color", json!(256)).is_err());
}
#[test]
fn second_contact_cancels_turn_and_no_ghost_edit() {
    let mut s = open();
    let original = json!(s.doc.project);
    let mut t = touch::Contacts::default();
    let r = s
        .canvas
        .hits
        .iter()
        .find(|h| h.key == "dial:turn")
        .unwrap()
        .r;
    let a = r.center() - p(0., r.h * 0.4);
    let b = r.center() - p(r.w * 0.4, 0.);
    t.contact(&mut s, 1, Started, a, 1.);
    t.contact(&mut s, 1, Moved, b, 1.1);
    assert!(s.drag.as_ref().unwrap().encoder.is_some());
    t.contact(&mut s, 2, Started, r.center(), 1.15);
    t.contact(&mut s, 1, Ended, b, 1.2);
    t.contact(&mut s, 2, Ended, r.center(), 1.3);
    assert!(s.drag.is_none() && s.undo.is_empty() && s.field.is_none());
    assert_eq!(json!(s.doc.project), original);
}
#[test]
fn hold_the_bottom_tabs_preserves_the_normal_tap_and_selection() {
    let mut s = open();
    s.action("dial:close");
    let mut t = touch::Contacts::default();
    for (key, delay, hand, visible) in [
        ("open:Stack", 0.6, true, true),
        ("open:Stack", 0.6, false, false),
        ("open:Inspector", 0.6, false, true),
        ("open:Stack", 0.1, false, false),
    ] {
        s.frame(s.size);
        let at = s
            .canvas
            .hits
            .iter()
            .rev()
            .find(|h| h.key == key)
            .unwrap()
            .r
            .center();
        t.contact(&mut s, 1, Started, at, 1.);
        t.contact(&mut s, 1, Ended, at, 1. + delay);
        assert_eq!(s.dial.open, visible);
        assert_eq!(s.dial.hand, hand);
        assert_eq!(s.doc.selection, 1);
    }
    assert!(s.undo.is_empty())
}
#[test]
fn wheel_and_handheld_keep_targets_reachable() {
    for size in [
        p(568., 320.),
        p(320., 568.),
        p(390., 844.),
        p(844., 390.),
        p(740., 360.),
        p(1280., 800.),
    ] {
        let mut s = open();
        s.frame(size);
        for key in [
            "dial:close",
            "dial:turn",
            "dial:plus",
            "dial:child",
            "dial:next",
            "dial:next-fixture",
            "refs:dial-fixture",
            "refs:dial-layer",
        ] {
            let b = s.canvas.hits.iter().find(|h| h.key == key).unwrap().r;
            assert!(
                b.x >= 0. && b.y >= 0. && b.end().cmple(size).all(),
                "{key} {size:?}"
            );
            assert_eq!(s.canvas.find(b.center()).unwrap().key, key);
        }
        assert!(
            s.canvas
                .hits
                .iter()
                .any(|h| h.key == "block:1" && h.r.h > 8.),
            "{size:?}"
        );
    }
}
