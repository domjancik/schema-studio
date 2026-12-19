use crate::*;

#[test]
fn guide_split_round_trip_and_keep() {
    let mut s = Studio::new();
    let size = p(1600., 960.);
    s.frame(size);
    s.key_event("b", false, false, true, false);
    let key = s.focus.clone();
    let start = (s.doc.selection, s.serial, s.undo.len());
    let id = s.layout.next;
    s.key("f1", false);
    s.frame(size);
    assert_eq!(s.layout.kind(id), Some("Block guide"));
    s.key("tab", false);
    assert_eq!(s.focus, "field:guidequery");
    s.key_event("tab", false, true, false, false);
    assert_eq!(s.focus, format!("pane:{id}"));
    assert!(s.layout.float_root(id).is_none());
    assert!(s.nav.windows.transient.contains_key(&id));
    assert!(!s.persistent_layout().items.contains_key(&id));
    s.action("guide:Create.Value.LFO");
    assert_eq!(s.layout.next, id + 1);
    s.key("escape", false);
    assert_eq!(s.focus, key);
    assert_eq!(s.nav.focus, 4);
    s.frame(size);
    s.key("f1", false);
    let id = s.nav.focus;
    s.action(&format!("keep:{id}"));
    assert_eq!(s.persistent_layout().kind(id), Some("Block guide"));
    assert!(!s.dismiss_window());
    assert_eq!(start, (s.doc.selection, s.serial, s.undo.len()));
}

#[test]
fn focus_routes_identical_keys_to_the_correct_fixture_view() {
    let mut s = Studio::new();
    let size = p(1600., 960.);
    s.frame(size);
    let compare = s.layout.next;
    s.pin_view(4, true).unwrap();
    s.frame(size);
    let key = format!("block:{}", s.doc.selection);
    for id in [4, compare, 4] {
        let index = s
            .canvas
            .hits
            .iter()
            .position(|h| h.pane == id && h.key == key)
            .unwrap();
        s.focus_hit(index);
        assert_eq!(s.active, if id == 4 { 4 } else { 0 });
        assert_eq!(s.panel_target(), Some(id));
        s.frame(size);
    }
    s.key("f2", false);
    assert_ne!(s.nav.focus, 4);
    s.key_event("f2", false, true, false, false);
    assert_eq!(s.nav.focus, 4);
}

#[test]
fn cancel_keyboard_move_restores_mode_without_editing() {
    let mut s = Studio::new();
    s.frame(p(1600., 960.));
    s.action("keystack");
    s.key("arrowup", false);
    let before = (s.doc.selection, s.serial, s.single, s.at);
    s.key("space", false);
    assert!(s.nav.carry.is_some());
    s.key("tab", false);
    s.key("space", false);
    assert_ne!(s.single, before.2);
    s.key("escape", false);
    assert!(s.nav.carry.is_none() && s.drag.is_none());
    assert_eq!(before, (s.doc.selection, s.serial, s.single, s.at));
}
