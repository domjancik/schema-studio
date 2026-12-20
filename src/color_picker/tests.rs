use super::*;
use winit::event::TouchPhase::*;

fn rect_for(s: &Studio, key: &str) -> Box2 {
    s.canvas
        .hits
        .iter()
        .find(|h| h.key == key)
        .unwrap_or_else(|| panic!("missing {key}"))
        .r
}

fn press(s: &mut Studio, key: &str) {
    let center = rect_for(s, key).center();
    s.down(center, false);
    s.up(center);
    s.frame(s.size);
}

#[test]
fn pin_select_compare_commit_and_cancel() {
    let mut s = Studio::new();
    let size = p(1440., 900.);
    s.frame(size);
    s.desk_action("blank").unwrap();
    s.desk_action("blank").unwrap();
    s.desk_action("patch").unwrap();
    s.desk_action("open").unwrap();
    s.desk_action("tab:1").unwrap();
    s.desk.multi = false;
    let ids = s
        .doc
        .project
        .fixtures
        .iter()
        .map(|f| f.id.clone())
        .collect::<Vec<_>>();
    s.action(&format!("fixturepick:{}", ids[0]));
    s.action("field:op:Color");
    s.frame(size);
    let serial = s.serial;
    let depth = s.undo.len();
    press(&mut s, "color:pin");
    s.commit_text("coral");
    s.frame(size);
    assert_eq!(s.audition.as_deref(), Some("#ff7f50"));
    let q = rect_for(&s, "color:compare").center();
    s.down(q, false);
    s.frame(size);
    assert!(s.audition.is_none());
    s.up(q);
    s.frame(size);
    assert_eq!(s.audition.as_deref(), Some("#ff7f50"));
    assert_eq!((s.serial, s.undo.len()), (serial, depth));
    press(&mut s, "done");
    assert!(s.field.as_ref().unwrap().color.as_ref().unwrap().pinned);
    assert_eq!(s.undo.len(), depth + 1);
    assert_eq!(s.desk_read("Color"), "#ff7f50");
    s.pinned_fixture(&format!("fixturepick:{}", ids[1]));
    assert_eq!(s.doc.fixture, ids[1]);
    assert!(s.field.is_some());
    s.commit_text("lime");
    s.frame(size);
    press(&mut s, "cancel");
    assert!(s.audition.is_none());
    assert_eq!(s.undo.len(), depth + 1);
}
#[test]
fn inline_picker_owns_text_area_and_commits_once() {
    let mut s = Studio::new();
    s.frame(p(1350., 825.));
    s.doc.route.clear();
    s.doc.selection = s.doc.stack().unwrap().root.id;
    s.action("wrap:Modify.Look");
    let initial = s.doc.project.clone();
    let history = s.undo.len();
    s.quick.enabled = true;
    let key = format!("inline:{}:field:prop:Tint", s.doc.selection);
    s.focus = key.clone();
    s.action(&key);
    s.frame(s.size);
    assert!(s.quick.bounds.is_none());
    assert!(s.canvas.hits.iter().all(|h| !h.key.starts_with("inline:")));
    assert!(rect_for(&s, "edit:text").has(s.canvas.text_area.as_ref().unwrap().r.center()));
    s.commit_text("sky bl");
    s.frame(s.size);
    assert!(s.canvas.hits.iter().all(|h| h.key != "done"));
    s.key("enter", false);
    assert!(s.field.is_some());
    press(&mut s, "color:suggest");
    assert_eq!(s.field.as_ref().unwrap().text, "Sky Blue");
    for mode in ["color:rgb", "color:hsv", "color:hex"] {
        press(&mut s, mode);
        assert_eq!(parse(&s.field.as_ref().unwrap().text), Ok(0x87ceeb));
    }
    assert_eq!(s.doc.project, initial);
    press(&mut s, "done");
    assert_eq!(s.undo.len(), history + 1);
    assert_eq!(s.read("prop:Tint"), "#87ceeb");
    s.action("undo");
    assert_eq!(s.doc.project, initial);
}

#[test]
fn picker_driver_is_one_edit_and_marker_can_be_cleared() {
    let mut s = Studio::new();
    s.frame(p(1300., 820.));
    s.doc.route.clear();
    s.doc.selection = s.doc.stack().unwrap().root.id;
    s.action("wrap:Modify.Look");
    let initial = s.doc.project.clone();
    let history = s.undo.len();
    s.action("field:prop:Tint");
    s.commit_text("coral");
    s.frame(s.size);
    press(&mut s, "fielddrive");
    assert_eq!(s.undo.len(), history + 1);
    assert_eq!(s.doc.node().unwrap().behavior, "Create.Color");
    assert_eq!(s.read("prop:Color"), "#ff7f50");
    s.action("undo");
    assert_eq!(s.doc.project, initial);

    s.action("field:fixture:marker_color");
    s.commit_text("rgb(1, 2, 3)");
    s.key("enter", false);
    assert_eq!(s.read("fixture:marker_color"), "#010203");
    s.action("field:fixture:marker_color");
    s.key("backspace", false);
    s.key("enter", false);
    assert_eq!(s.read("fixture:marker_color"), "");
}

#[test]
fn typed_hsv_retains_hue_on_black_and_white() {
    let draft = Draft::new("prop:Tint", "#ababbc", P::ZERO).unwrap();
    assert_eq!(draft.current("hsv(210, 20%, 0%)"), (0, [210., 20., 0.]));
    assert_eq!(
        draft.current("hsv(75, 0%, 100%)"),
        (0xffffff, [75., 0., 100.])
    );
}

#[test]
fn touch_preserves_hue_when_gray_and_cancel_discards_scrub() {
    let mut s = Studio::new();
    let mut contacts = touch::Contacts::default();
    let original = s.doc.project.clone();
    s.frame(p(360., 640.));
    s.action("field:fixture:marker_color");
    s.commit_text("#fff");
    s.frame(s.size);
    let hue = rect_for(&s, "color:hue");
    let sv = rect_for(&s, "color:sv");
    let green = hue.at() + hue.size() * p(1. / 3., 0.5);
    contacts.contact(&mut s, 1, Started, green, 0.);
    contacts.contact(&mut s, 1, Ended, green, 0.1);
    assert_eq!(s.field.as_ref().unwrap().text, "#ffffff");
    contacts.contact(&mut s, 1, Started, sv.center(), 0.2);
    contacts.contact(&mut s, 1, Moved, sv.at() + p(sv.w + 10., -5.), 0.3);
    assert_eq!(s.field.as_ref().unwrap().text, "#00ff00");
    contacts.contact(&mut s, 1, Cancelled, sv.center(), 0.4);
    s.motion(sv.center());
    assert_eq!(s.field.as_ref().unwrap().text, "#00ff00");
    press(&mut s, "cancel");
    assert!(s.field.is_none());
    assert_eq!(s.doc.project, original);
    assert!(s.undo.is_empty());
}

#[test]
fn slider_drafts_preserve_alpha_and_reset_to_original() {
    let mut s = Studio::new();
    s.begin("event:Color", "Color", "#ffff0077".into());
    s.frame(p(1100., 760.));
    press(&mut s, "color:rgb");
    let line = rect_for(&s, "color:r");
    s.down(line.center(), false);
    s.motion(line.at() - P::X);
    s.up(line.at() - P::X);
    assert_eq!(s.field.as_ref().unwrap().text, "rgb(0, 255, 0)");
    press(&mut s, "color:hex");
    assert_eq!(s.field.as_ref().unwrap().text, "#00ff0077");
    press(&mut s, "color:reset");
    assert_eq!(s.field.as_ref().unwrap().text, "#ffff0077");
    press(&mut s, "color:hsv");
    s.commit_text("hsv(240, 100%, 100%)");
    press(&mut s, "done");
    assert_eq!(s.read("event:Color"), "#0000ff77");
}

#[test]
fn compact_keyboard_does_not_hide_confirmation_or_target_labels() {
    for key in [
        "look:name:2",
        "pad:page",
        "pad:label:1",
        "fixture:name",
        "name",
        "prop:Text",
    ] {
        assert!(!is_color(key, "#fff"));
    }
    let mut s = Studio::new();
    s.action("field:event:Color");
    for size in [
        p(640., 160.),
        p(320., 209.),
        p(320., 300.),
        p(270., 550.),
        p(1440., 900.),
    ] {
        s.frame(size);
        let edit = rect_for(&s, "edit:text");
        let apply = rect_for(&s, "done");
        assert!(apply.y > edit.end().y);
        assert!(apply.end().y <= size.y);
        assert!(edit.y >= 0.);
    }
}
