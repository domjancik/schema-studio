use super::*;

#[test]
fn modifier_shortcut_is_one_edit_and_controls_rebind_on_interruption() {
    let mut s = Studio::new();
    let old = s.doc.project.clone();
    let source = s.doc.stack().unwrap().root.clone();
    s.doc.navigate(3);
    s.desk.locked = true;
    assert!(s.look_action("modifier").is_err());
    s.desk.locked = false;
    s.look_action("modifier").unwrap();
    assert!(s.doc.route.is_empty());
    let root = s.doc.node().unwrap();
    assert_eq!(root.behavior, LOOK_MODIFIER);
    assert_eq!(root.children, [source.clone()]);
    assert_eq!(s.doc.show.controls.len(), 4);
    assert_eq!(s.look_range("play:1"), [0., 2.]);
    assert_eq!(s.look_range("play:3"), [0., 1.]);
    assert_eq!(s.look_range("play:4"), [0., 2.]);
    s.history_step(false);
    assert_eq!(s.doc.project, old);
    assert!(s.doc.show.controls.is_empty());
    s.history_step(true);
    s.look_action("modifier").unwrap();
    assert_eq!(s.doc.node().unwrap().children, [source]);
    let before = s.doc.project.clone();
    s.action("add:Create.Color");
    assert_eq!(before, s.doc.project);
    s.look_action("link:1").unwrap();
    s.look_action("link:4").unwrap();
    s.write_look("play:2", json!("#72dec2")).unwrap();
    s.write_look("play:3", json!(0.6)).unwrap();
    s.desk_action("capture").unwrap();
    s.recall(0).unwrap();
    assert!(s.look_action("modifier").is_err());
    s.write_look("play:1", json!(20.)).unwrap();
    s.recall(0).unwrap();
    s.write_look("play:1", json!(75.)).unwrap();
    let fade = &s.doc.stack().unwrap().root;
    assert_eq!(fade.children[0].children[1].properties["Gain"], 0.4);
    let live = &fade.children[1];
    assert_eq!(live.properties["Gain"], 1.5);
    assert_eq!(live.properties["Saturation"], 1.5);
    assert_eq!(live.properties["Tint"], "#72dec2");
    assert_eq!(live.properties["Tint Mix"], 0.6);
    assert!(!s.doc.project.output.enabled);
}

#[test]
fn modifier_tint_has_a_color_source_and_no_range() {
    let mut s = Studio::new();
    s.doc.route.clear();
    s.doc.selection = s.doc.stack().unwrap().root.id;
    s.action("wrap:Modify.Look");
    assert!(s.doc.show.controls.is_empty());
    s.drive_parameter("prop:Tint", Some(json!("#72dec2")))
        .unwrap();
    assert_eq!(s.doc.node().unwrap().behavior, "Create.Color");
    assert_eq!(prop(s.doc.node().unwrap(), "Color"), "#72dec2");
    s.action("outer");
    assert!(s.expose_look("min:Tint").is_err());
    let n = s.doc.node().unwrap();
    let mut canvas = Canvas::default();
    s.parameter_rows(&mut canvas, rect(0., 0., 420., 500.), n, MINT, 12, 0, true);
    assert!(
        !canvas
            .hits
            .iter()
            .any(|h| h.key.ends_with(":min:Tint") || h.key.ends_with(":range:Tint"))
    );
    let owner = n.id;
    s.action(&format!("mapping:{owner}:Tint"));
    assert_eq!(s.doc.node().unwrap().behavior, "Create.Color");
    s.action("outer");
    s.action("undrive:Tint");
    s.expose_look("prop:Tint").unwrap();
    s.expose_look("prop:X").unwrap();
    assert_eq!(s.look_range("play:2"), [-1000., 1000.]);
}

#[test]
fn range_macro_across_layers_and_fixtures_is_atomic_and_survives_interrupted_fades() {
    let mut s = Studio::new();
    let a = s.doc.fixture.clone();
    let b = s.doc.project.fixtures[1].id.clone();
    let source = s.doc.project.content[&a][0].clone();
    s.doc.project.content.get_mut(&b).unwrap()[2] = source.clone();
    let old = s.doc.project.clone();
    s.doc.switch(a.clone(), 0);
    assert!(s.expose_look("prop:Value").is_err());
    s.expose_look("min:Value").unwrap();
    s.doc.switch(b.clone(), 2);
    s.expose_look("max:Value").unwrap();
    s.look_action("link:1").unwrap();
    s.look_action("link:2").unwrap();
    s.look_action("reverse:1:1").unwrap();
    s.write_look("name:1", json!("Spread")).unwrap();
    assert_eq!(old, s.doc.project);
    s.group = BTreeSet::from([a.clone(), b.clone()]);
    s.desk_action("capture").unwrap();
    let recorded = s.doc.show.cues.clone();
    let history = s.undo.len();
    s.write_look("play:1", json!(25.)).unwrap();
    assert_eq!(history + 1, s.undo.len());
    for (id, layer) in [(&a, 0), (&b, 2)] {
        let root = &s.doc.project.content[id][layer].as_ref().unwrap().root;
        assert_eq!(root.drivers, source.as_ref().unwrap().root.drivers);
        let span = root.driver_ranges["Value"];
        assert_eq!(
            span[usize::from(layer != 0)],
            if layer == 0 { 0.25 } else { 0.75 }
        );
    }
    s.history_step(false);
    assert_eq!(s.doc.project, old);
    s.recall(0).unwrap();
    s.write_look("play:1", json!(30.)).unwrap();
    s.recall(0).unwrap();
    s.write_look("play:1", json!(40.)).unwrap();
    let fade = &s.doc.project.content[&a][0].as_ref().unwrap().root;
    assert_eq!(fade.children[0].children[1].driver_ranges["Value"][0], 0.3);
    assert_eq!(fade.children[1].driver_ranges["Value"][0], 0.4);
    assert_eq!(s.doc.show.cues, recorded);
    assert!(s.look_action("update").is_err());
    s.desk.locked = true;
    s.look_action("release:1").unwrap();
    // Locked release removes only the live trim. The authored edit survives.
    assert_eq!(s.doc.show.controls[0].links[0].value(&s.doc),Some(json!(0.4)));
    assert!(s.write_look("name:1", json!("No")).is_err());
    assert!(s.look_action("remove:1").is_err());
    s.desk.locked = false;
    s.look_action("release:1").unwrap();
    assert_eq!(
        s.doc.show.controls[0].links[0].value(&s.doc),
        Some(json!(0.04))
    );
}

#[test]
fn stale_link_prevents_partial_edits_without_blocking_capture() {
    let mut s = Studio::new();
    s.doc.navigate(3);
    s.expose_look("prop:Minimum").unwrap();
    s.expose_look("prop:Maximum").unwrap();
    s.look_action("link:1").unwrap();
    s.look_action("link:2").unwrap();
    s.doc.show.controls[0].links[1].node = 999;
    let project = s.doc.project.clone();
    let undo = s.undo.len();
    assert!(s.write_look("play:1", json!(77.)).is_err());
    assert_eq!(s.doc.project, project);
    assert_eq!(s.undo.len(), undo);
    s.desk_action("capture").unwrap();
    assert!(s.doc.show.cues[0].controls.is_empty());
    assert_eq!(s.doc.project, project);
    s.look_action("split:1:1").unwrap();
    assert_eq!(s.doc.show.controls.len(), 2);
    s.look_action("remove:3").unwrap();
    s.look_action("source:1:0").unwrap();
    assert_eq!(s.doc.node().unwrap().id, 3);
    assert!(!s.doc.route.is_empty());
}

#[test]
fn selective_cue_preserves_live_control_on_managed_graph() {
    let mut s = Studio::new();
    for k in ["blank", "blank", "patch"] {
        s.desk_action(k).unwrap()
    }
    s.doc.navigate(3);
    s.expose_look("component:1:prop:Position").unwrap();
    s.desk_action("scope:1").unwrap();
    s.desk.mask = 2;
    s.desk_action("capture").unwrap();
    assert!(s.doc.show.cues[0].controls.is_empty());
    s.recall(0).unwrap();
    s.write_look("play:1", json!(3.5)).unwrap();
    let n = target(&s.doc.stack().unwrap().root);
    assert_eq!(n.children[0].children[0].properties["Position"][1], 3.5);
}
