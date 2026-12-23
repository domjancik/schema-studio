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

fn press(s: &mut Studio, key: &str) {
    s.frame(s.size);
    let r = s
        .canvas
        .hits
        .iter()
        .rev()
        .find(|h| h.key == key)
        .unwrap_or_else(|| panic!("missing {key}"))
        .r;
    assert_eq!(s.canvas.find(r.center()).unwrap().key, key);
    let mut touch = touch::Contacts::default();
    touch.contact(s, 1, Started, r.center(), 1.);
    touch.contact(s, 1, Ended, r.center(), 1.09);
}
#[test]
fn hand_move_previews_are_disposable_and_reorder_is_one_edit() {
    let mut s = open();
    s.action("dial:child");
    s.action("duplicate");
    let id = s.doc.selection;
    let original = s.doc.project.clone();
    let history = s.undo.len();
    for size in [p(320., 568.), p(844., 390.), p(390., 844.)] {
        s.frame(size);
        press(&mut s, "dial:edit");
        press(&mut s, "dial:edit-move");
        let pane = s.stack_pane().unwrap();
        let preview = s.hand_preview(pane).unwrap();
        assert_eq!(preview.children[0].id, id);
        press(&mut s, "dial:edit-next");
        press(&mut s, "dial:edit-back");
        press(&mut s, "dial:edit-close");
        assert!(s.hand_preview(pane).is_none());
        assert_eq!(s.doc.project, original);
        assert_eq!(s.undo.len(), history);
    }
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-move");
    press(&mut s, "dial:edit-place");
    assert_eq!(s.doc.root().unwrap().children[0].id, id);
    assert_eq!(s.undo.len(), history + 1);
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-undo");
    assert_eq!(s.doc.project, original);
    assert!(s.dial.hand);
}

#[test]
fn hand_insert_wrap_remove_and_restore_empty_layer() {
    let mut s = open();
    s.action("dial:next-layer");
    assert!(s.doc.root().is_none());
    let start = s.doc.project.clone();
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-input");
    s.action("pick:Create.Color");
    let color = s.doc.selection;
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-wrap");
    s.action("pick:Modify.Color.Dim");
    assert_eq!(s.doc.root().unwrap().children[0].id, color);
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-remove");
    press(&mut s, "dial:edit-one");
    assert_eq!(s.doc.root().unwrap().id, color);
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-remove");
    press(&mut s, "dial:edit-branch");
    assert!(s.doc.root().is_none());
    assert_eq!(s.undo.len(), 4);
    for _ in 0..4 {
        s.action("undo")
    }
    assert_eq!(s.doc.project, start);
}

#[test]
fn hand_edit_in_driver_is_scoped_and_stale_actions_are_dismissed() {
    let mut s = open();
    s.inline_drivers = true;
    s.action("dial:driver");
    let original = s.doc.project.clone();
    let owner = s.doc.stack().unwrap().root.id;
    let driver = s.doc.selection;
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-wrap");
    s.action("pick:Modify.Color.Dim");
    assert_eq!(s.doc.route.len(), 1);
    assert_eq!(s.doc.stack().unwrap().root.id, owner);
    assert_eq!(s.doc.root().unwrap().children[0].id, driver);
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-remove");
    s.action("undo");
    s.action("dial:edit-branch");
    assert_eq!(s.doc.project, original);
    assert!(!s.editing_hand());
}

#[test]
fn hand_branch_and_single_have_distinct_previews_and_keep_driver_identity() {
    let mut s = open();
    s.action("dial:child");
    s.action("duplicate");
    let input = s.doc.selection;
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-wrap");
    s.action("pick:Modify.Color.Dim");
    let id = s.doc.selection;
    let before = s.doc.project.clone();
    let pane = s.stack_pane().unwrap();
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-move");
    let n = s.hand_preview(pane).unwrap().find(id).unwrap();
    assert_eq!(n.children[0].id, input);
    press(&mut s, "dial:edit-single");
    let preview = s.hand_preview(pane).unwrap().clone();
    assert!(preview.find(id).unwrap().children.is_empty());
    assert!(preview.children.iter().any(|n| n.id == input));
    assert_eq!(s.doc.project, before);
    press(&mut s, "dial:edit-place");
    assert_eq!(s.doc.root(), Some(&preview));
    s.action("undo");
    assert_eq!(s.doc.project, before);
}
#[test]
fn hand_exchange_retains_block_id_and_refreshes_wheel_options() {
    let mut s = open();
    s.action("dial:child");
    let old = s.doc.selection;
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-exchange");
    s.action("pick:Create.Value");
    s.frame(s.size);
    assert_eq!(s.doc.selection, old);
    assert_eq!(s.doc.node().unwrap().behavior, "Create.Value");
    assert_eq!(s.dial_target().as_deref(), Some("prop:Value"));
    assert!(s.dial.hand && !s.editing_hand());
}

fn with_block(key: &str) -> Studio {
    let mut s = open();
    s.edit("Choose Block", |d| {
        let n = scenic::new_node(key, 1)?;
        d.set_root(Some(n))?;
        d.selection = 1;
        Ok(())
    })
    .unwrap();
    s.frame(p(360., 640.));
    s
}
#[test]
fn all_catalog_fields_have_handheld_controls() {
    let mut s = open();
    let mut seen = 0;
    for spec in scenic::catalog() {
        let Ok(n) = scenic::new_node(&spec.key, 1) else {
            continue;
        };
        let params = select_block::parameters(&n);
        s.doc.set_root(Some(n)).unwrap();
        let fields = s.parameters_for_dial(true);
        for (name, _) in params {
            assert!(
                fields.iter().any(|f| f.property == name),
                "{} {name}",
                spec.key
            );
            seen += 1;
        }
        for field in fields {
            assert_eq!(
                field.numeric(),
                s.read(&field.key).is_number() && field.kind != Kind::Reference,
                "{} {}",
                spec.key,
                field.key
            );
            let _ = field.display(&s);
        }
    }
    assert!(seen > 100);
}

#[test]
fn enum_steps_are_named_discrete_and_switch_mode_protects_cases() {
    let mut s = with_block("Create.Value.LFO");
    s.choose_parameter("choice:Type").unwrap();
    let before = s.undo.len();
    press(&mut s, "dial:plus");
    assert_eq!(s.read("prop:Type"), json!(1));
    assert_eq!(s.hand_field().unwrap().display(&s), "Triangle");
    press(&mut s, "dial:exact");
    press(&mut s, "ref:2");
    assert_eq!(s.read("prop:Type"), json!(2));
    assert_eq!(s.undo.len(), before + 2);
    s.action("undo");
    assert_eq!(s.read("prop:Type"), json!(1));
    let mut s = with_block("Combine.Switch");
    s.action("dial:edit");
    s.action("dial:edit-input");
    s.action("pick:Create.Value");
    s.action("dial:parent");
    s.write("caseat:0", json!("front")).unwrap();
    s.sync_dial();
    s.choose_parameter("choice:Mode").unwrap();
    let before = s.doc.project.clone();
    press(&mut s, "dial:plus");
    assert!(s.popup.is_some());
    assert_eq!(before, s.doc.project);
    s.action("switchmode:1");
    s.popup = None;
    s.frame(s.size);
    s.choose_parameter("caseat:0").unwrap();
    press(&mut s, "dial:exact");
    assert_eq!(s.field.as_ref().unwrap().key, "caseat:0");
    assert!(s.write("caseat:0", json!("26:15")).is_err());
    s.write("caseat:0", json!("23:15")).unwrap();
    assert_eq!(s.read("prop:Cases")[0], "23:15");
}
#[test]
fn field_types_keep_their_regular_editors_and_history() {
    let mut s = with_block("Create.Position");
    s.choose_parameter("component:1:prop:Position").unwrap();
    press(&mut s, "dial:plus");
    let v = s.read("prop:Position");
    assert_eq!(v[0].as_f64(), Some(0.));
    assert!(v[1].as_f64().unwrap() > 0.);
    assert_eq!(v[2].as_f64(), Some(0.));
    s.action("undo");
    assert_eq!(s.read("prop:Position")[1].as_f64(), Some(0.));
    let mut s = with_block("Create.Value.Control");
    s.choose_parameter("prop:Label").unwrap();
    press(&mut s, "dial:exact");
    s.frame(p(360., 284.));
    s.field.as_mut().unwrap().text = "Front wash".to_owned();
    s.key("enter", false);
    s.frame(p(360., 284.));
    assert!(s.dial.hand && !s.canvas.hits.iter().any(|h| h.key == "dial:edit"));
    s.frame(p(360., 640.));
    assert_eq!(s.dial_target().as_deref(), Some("prop:Label"));
    assert_eq!(s.read("prop:Label"), "Front wash");
    s.choose_parameter("prop:Learn").unwrap();
    press(&mut s, "dial:activate");
    assert_eq!(s.read("prop:Learn"), true);
    let mut s = with_block("Create.Reference.Fixture");
    press(&mut s, "dial:exact");
    let m = s.selector.as_mut().unwrap();
    m.query = "fixture-2".into();
    m.filter();
    s.key("enter", false);
    assert_eq!(s.read("prop:Fixture"), "fixture-2");
}
#[test]
fn threshold_rows_and_color_edits_share_the_authored_values() {
    let mut s = with_block("Combine.Select");
    s.action("dial:edit");
    s.action("dial:edit-input");
    s.action("pick:Create.Value");
    s.action("dial:parent");
    s.write("choice:Mode", json!(2)).unwrap();
    s.frame(s.size);
    s.choose_parameter("caseat:0").unwrap();
    press(&mut s, "dial:exact");
    s.field.as_mut().unwrap().text = "0.375".to_owned();
    s.key("enter", false);
    assert_eq!(s.read("prop:Thresholds")[0], json!(0.375));
    let mut s = with_block("Create.Color");
    s.write("prop:Color", json!("#ff000088")).unwrap();
    s.frame(s.size);
    s.write("rgb:Hue:Color", json!(120)).unwrap();
    assert_eq!(
        s.read("prop:Color").as_str().unwrap().to_lowercase(),
        "#00ff0088"
    );
    s.write("prop:Color", json!("#000000")).unwrap();
    s.frame(s.size);
    assert!(s.hand_fields().iter().any(|f| f.kind == Kind::Swatch));
    assert!(!s.hand_fields().iter().any(|f| f.kind == Kind::Hue));
}
#[test]
fn hold_opens_before_release_and_fires_once_even_after_resize() {
    let mut s = Studio::new();
    s.frame(p(360., 640.));
    let mut t = touch::Contacts::default();
    let at = s
        .canvas
        .hits
        .iter()
        .find(|h| h.key == "open:Stack")
        .unwrap()
        .r
        .center();
    t.contact(&mut s, 1, Started, at, 1.);
    t.animate(&mut s, 1.49);
    assert!(!s.dial.open);
    t.animate(&mut s, 1.51);
    assert!(s.dial.hand);
    s.frame(p(360., 600.));
    t.animate(&mut s, 2.);
    t.contact(&mut s, 1, Ended, at, 2.1);
    assert!(s.dial.hand);
    assert!(s.stack_area.y < 66.);
    assert!(s.undo.is_empty());
    s.action("dial:close");
    s.frame(p(360., 640.));
    t.contact(&mut s, 2, Started, at, 3.);
    t.contact(&mut s, 2, Cancelled, at, 3.1);
    t.animate(&mut s, 4.);
    assert!(!s.dial.open);
    t.contact(&mut s, 3, Started, at, 5.);
    t.contact(&mut s, 3, Moved, at - p(0., 20.), 5.05);
    t.animate(&mut s, 6.);
    assert!(!s.dial.open);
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
    assert_eq!(s.dial_target().as_deref(), Some("rgb:Hue:Color"));
    s.action("dial:next");
    assert_eq!(s.dial_target().as_deref(), Some("rgb:Red:Color"));
    s.action("dial:fine");
    s.action("dial:plus");
    assert_eq!(s.read("prop:Color"), json!("#556abb88"));
    s.action("undo");
    assert_eq!(s.read("prop:Color"), json!("#546abb88"));
    assert!(s.write("rgb:Green:Color", json!(256)).is_err());
}
#[test]
fn row_navigation_crosses_deep_branches_folds_and_inline_driver_routes() {
    let mut s = open();
    s.inline_drivers = true;
    s.edit("Uneven branches", |d| {
        let mut root = scenic::new_node("Combine.Multiply", 1)?;
        let mut left = scenic::new_node("Modify.Color.Dim", 111)?;
        left.children.push(scenic::new_node("Create.Color", 112)?);
        let mut right = scenic::new_node("Modify.Color.Dim", 113)?;
        right.children.push(scenic::new_node("Create.Color", 114)?);
        right
            .drivers
            .insert("Value".into(), scenic::new_node("Create.Value.LFO", 115)?);
        root.children.push(left);
        root.children.push(scenic::new_node("Create.Color", 116)?);
        root.children.push(right);
        d.set_root(Some(root))?;
        d.selection = 112;
        Ok(())
    })
    .unwrap();
    let before = s.undo.len();
    press(&mut s, "dial:right");
    assert_eq!(s.doc.selection, 114);
    press(&mut s, "dial:right");
    assert_eq!(s.doc.route, vec![(113, "Value".into())]);
    assert_eq!(s.doc.selection, 115);
    s.key("arrowleft", false);
    assert!(s.doc.route.is_empty());
    assert_eq!(s.doc.selection, 114);
    press(&mut s, "dial:left");
    s.action("fold:113");
    press(&mut s, "dial:right");
    assert_eq!(s.doc.selection, 115);
    press(&mut s, "dial:left");
    assert_eq!(s.doc.selection, 112);
    s.inline_drivers = false;
    s.frame(s.size);
    assert!(!s.canvas.hits.iter().any(|h| h.key == "dial:right"));
    s.action("fold:113");
    press(&mut s, "dial:right");
    press(&mut s, "dial:parent");
    assert_eq!(s.doc.selection, 113);
    assert_eq!(s.undo.len(), before);
}

#[test]
fn swipe_surface_is_separate_from_value_and_commits_once() {
    let mut s = open();
    for size in [
        p(320., 568.),
        p(360., 640.),
        p(568., 320.),
        p(390., 844.),
        p(1280., 800.),
    ] {
        s.frame(size);
        let find = |key: &str| s.canvas.hits.iter().find(|h| h.key == key).unwrap().r;
        let value = find("dial:exact");
        let wheel = find("dial:turn");
        assert!(wheel.y >= value.end().y + 6.);
        assert!(wheel.w > wheel.h && wheel.h >= 40.);
        assert_eq!(s.canvas.find(value.center()).unwrap().key, "dial:exact");
        assert_eq!(s.canvas.find(wheel.center()).unwrap().key, "dial:turn");
    }
    s.frame(p(360., 640.));
    let r = s
        .canvas
        .hits
        .iter()
        .find(|h| h.key == "dial:turn")
        .unwrap()
        .r;
    press(&mut s, "dial:turn");
    assert!(s.field.is_none() && s.undo.is_empty());
    let a = r.center() + p(0.44 * r.w, -0.3 * r.h);
    let b = a - p(r.w * 0.5, 0.);
    let mut t = touch::Contacts::default();
    t.contact(&mut s, 1, Started, a, 1.);
    t.contact(&mut s, 1, Moved, a - p(18., 0.), 1.05);
    t.contact(&mut s, 1, Moved, b, 1.12);
    assert_eq!(s.drag.as_ref().unwrap().change, 0.75);
    assert!(s.undo.is_empty());
    t.contact(&mut s, 1, Ended, b, 1.22);
    assert_eq!(s.read("prop:Value"), json!(0.75));
    assert_eq!(s.undo.len(), 1);
    press(&mut s, "dial:exact");
    assert_eq!(s.field.as_ref().unwrap().key, "prop:Value");
}

#[test]
fn first_pixel_turns_both_wheels_without_a_tap_or_vertical_edit() {
    for handheld in [true, false] {
        let mut s = open();
        if !handheld {
            s.action("dial:close");
            assert!(s.open_wheel("prop:Value"));
        }
        s.frame(p(360., 640.));
        let wheel = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "dial:turn")
            .unwrap()
            .r;
        let start = wheel.center();
        let one = start - p(1., 0.);
        let original = s.doc.project.clone();
        let mut contacts = touch::Contacts::default();
        for dx in [0., 1.] {
            let at = start - p(dx, 12.);
            contacts.contact(&mut s, 1, Started, start, 1.);
            contacts.contact(&mut s, 1, Moved, at, 1.04);
            if dx == 0. {
                assert!(!s.drag.as_ref().is_some_and(|d| d.moved));
                contacts.contact(&mut s, 1, Ended, at, 1.08);
            } else {
                assert!(s.drag.as_ref().unwrap().change < 1.);
                contacts.contact(&mut s, 1, Cancelled, at, 1.08);
            }
            assert_eq!(s.doc.project, original);
            assert!(s.drag.is_none() && s.undo.is_empty() && s.field.is_none());
        }
        contacts.contact(&mut s, 1, Started, start, 2.);
        contacts.contact(&mut s, 1, Moved, one, 2.01);
        let preview = s.drag.as_ref().unwrap().change;
        assert!(preview < 1. && preview > 0.99);
        assert!(s.undo.is_empty());
        contacts.contact(&mut s, 1, Ended, one, 2.04);
        assert_eq!(s.read("prop:Value"), json!(preview));
        assert_eq!(s.undo.len(), 1);
        s.action("undo");
        assert_eq!(s.doc.project, original);
    }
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
fn hand_driver_removal_preserves_fallback_and_undo_restores_tree_and_mapping() {
    let mut s = open();
    let original = json!(s.doc.project);
    let fallback = s.read("prop:Value");
    for key in [
        "dial:edit-driver",
        "dial:edit-driver-remove",
        "dial:edit-driver-cancel",
        "dial:edit-driver-remove",
    ] {
        press(&mut s, key);
    }
    assert!(s.undo.is_empty());
    press(&mut s, "dial:edit-driver-detach");
    let n = s.doc.node().unwrap();
    assert!(!n.drivers.contains_key("Value") && !n.driver_ranges.contains_key("Value"));
    assert_eq!(s.read("prop:Value"), fallback);
    assert_eq!(s.undo.len(), 1);
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-undo");
    assert_eq!(json!(s.doc.project), original);
    press(&mut s, "dial:edit-driver");
    press(&mut s, "dial:edit-driver-remove");
    s.action("dial:next-layer");
    s.action("dial:edit-driver-detach");
    assert_eq!(json!(s.doc.project), original);
}

#[test]
fn hand_driver_maps_raw_select_only_on_request_and_navigates_back() {
    let mut s = with_block("Combine.Select");
    s.choose_parameter("prop:Value").unwrap();
    let before = s.undo.len();
    for key in ["dial:edit-driver", "dial:edit-driver-add"] {
        press(&mut s, key);
    }
    let n = s.doc.node().unwrap();
    assert_eq!(n.drivers["Value"].behavior, "Create.Value.LFO");
    assert!(select_block::raw(n, "Value"));
    assert_eq!(s.undo.len(), before + 1);
    press(&mut s, "mapvalue");
    press(&mut s, "dial:edit-driver-min");
    assert_eq!(s.dial.key, "min:Value");
    press(&mut s, "dial:plus");
    press(&mut s, "dial:edit-driver");
    press(&mut s, "dial:edit-driver-max");
    assert_eq!(s.dial.key, "max:Value");
    press(&mut s, "dial:minus");
    let [a, b] = s.doc.node().unwrap().driver_ranges["Value"];
    assert!(a > 0. && b < 1.);
    press(&mut s, "dial:edit-driver");
    press(&mut s, "dial:edit-driver-reset");
    assert!(select_block::raw(s.doc.node().unwrap(), "Value"));
    press(&mut s, "dial:edit-driver-open");
    assert_eq!(s.doc.route.len(), 1);
    press(&mut s, "dial:parent");
    assert!(s.doc.route.is_empty());
    assert_eq!(s.dial.key, "prop:Value");
}

#[test]
fn hand_color_driver_is_shared_by_channels_and_has_no_numeric_range() {
    let mut s = open();
    s.frame(p(320., 568.));
    press(&mut s, "dial:child");
    s.choose_parameter("rgb:Blue:Color").unwrap();
    assert_eq!(s.hand_driver(), Some("Color"));
    press(&mut s, "dial:edit-driver");
    press(&mut s, "dial:edit-driver-choices");
    press(&mut s, "menu:driversfor:Color.B");
    press(&mut s, "menu:recipe:7:Color.B:value.oscillate");
    assert_eq!(
        s.doc.node().unwrap().drivers["Color.B"].behavior,
        "Create.Value.LFO"
    );
    s.choose_parameter("min:Color.B").unwrap();
    press(&mut s, "dial:plus");
    assert!(s.doc.node().unwrap().driver_ranges["Color.B"][0] > 0.);
    let mut s = with_block(LOOK_MODIFIER);
    s.frame(p(320., 568.));
    s.choose_parameter("rgb:Blue:Tint").unwrap();
    let color = s.read("prop:Tint");
    press(&mut s, "dial:edit-driver");
    press(&mut s, "dial:edit-driver-add");
    let n = s.doc.node().unwrap();
    assert_eq!(prop(&n.drivers["Tint"], "Color"), color);
    s.frame(s.size);
    assert!(
        !s.canvas
            .hits
            .iter()
            .any(|h| h.key == "dial:edit-driver-min" || h.key == "rangebar:Tint")
    );
    press(&mut s, "dial:edit-close");
    press(&mut s, "dial:prev");
    press(&mut s, "dial:edit-driver");
    press(&mut s, "dial:edit-driver-remove");
    press(&mut s, "dial:edit-driver-detach");
    assert_eq!(s.read("prop:Tint"), color);
    assert!(s.doc.node().unwrap().drivers.is_empty());
}

#[test]
fn handheld_grid_keeps_shared_edges_and_no_overlapping_actions() {
    let mut s = open();
    for size in [
        p(320., 568.),
        p(360., 640.),
        p(390., 844.),
        p(568., 320.),
        p(740., 360.),
        p(1280., 800.),
    ] {
        s.frame(size);
        let grid = grid::Grid::new(grid::content(sheet(size, true)));
        let target = |key: &str| s.canvas.hits.iter().rev().find(|h| h.key == key).unwrap().r;
        assert_eq!(grid.fixture.x, grid.edit.x);
        assert_eq!(grid.layer.x, target("dial:exact").x);
        assert_eq!(target("dial:exact").x, target("dial:minus").x);
        assert_eq!(target("dial:turn").end().x, target("dial:plus").end().x);
        assert_eq!(target("dial:edit").y, target("dial:fine").y);
        assert_eq!(target("dial:edit").end().y, target("dial:plus").end().y);
        let first = target("dial:next").center();
        let prev = target("dial:prev").center();
        let buttons: Vec<_> = s
            .canvas
            .hits
            .iter()
            .filter(|h| {
                h.key != "dial:body"
                    && (h.key.starts_with("dial:") || h.key.starts_with("refs:dial-"))
            })
            .collect();
        for (i, b) in buttons.iter().enumerate() {
            for other in &buttons[..i] {
                assert!(
                    !other.r.intersects(b.r),
                    "{} overlaps {} on {size:?}",
                    b.key,
                    other.key
                );
            }
        }
        press(&mut s, "dial:child");
        for _ in 0..5 {
            s.frame(size);
            assert_eq!(s.canvas.find(first).unwrap().key, "dial:next");
            assert_eq!(s.canvas.find(prev).unwrap().key, "dial:prev");
            press(&mut s, "dial:next");
        }
        press(&mut s, "dial:parent");
    }
    assert!(s.undo.is_empty());
}

#[test]
fn handheld_empty_layer_starts_from_one_button_and_keeps_history_available() {
    let mut s = open();
    press(&mut s, "dial:next-layer");
    press(&mut s, "dial:edit-start");
    assert!(s.picker.is_some());
    s.action("pick:Create.Color");
    assert_eq!(s.doc.node().unwrap().behavior, "Create.Color");
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-undo");
    assert!(s.doc.node().is_none());
    press(&mut s, "dial:edit");
    press(&mut s, "dial:edit-redo");
    assert_eq!(s.doc.node().unwrap().behavior, "Create.Color");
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
            "dial:edit-driver",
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
