use super::*;

fn stack(kind: &str, id: u64) -> Option<Stack> {
    Some(Stack {
        enabled: true,
        name: kind.into(),
        root: scenic::new_node(kind, id).unwrap(),
    })
}
fn confirm(s: &mut Studio, i: usize, compact: bool) {
    s.action(&format!("removelayer:{i}"));
    let command = if compact { "droplayer:" } else { "emptylayer:" };
    let menu = s.popup.take().unwrap();
    let key = &menu
        .rows
        .iter()
        .find(|(k, _)| k.starts_with(command))
        .unwrap()
        .0;
    s.action(key);
}
#[test]
fn inactive_slot_compaction_moves_views_and_control_pins_and_undo_restores_them() {
    let mut s = Studio::new();
    let id = s.doc.fixture.clone();
    *s.doc.layers_mut() = vec![
        stack(ABOVE, 1),
        stack("Create.Value", 2),
        stack("Create.Value", 2),
    ];
    s.doc.layers_mut()[0]
        .as_mut()
        .unwrap()
        .root
        .properties
        .insert("Layer".into(), json!(1));
    s.doc.switch(id.clone(), 2);
    s.pin_view(4, true).unwrap();
    for layer in [1, 2] {
        s.layout.pins.insert(
            10 + layer as u32,
            Pin {
                fixture: id.clone(),
                layer,
                id: 2,
                key: "Value".into(),
                behavior: "Create.Value".into(),
            },
        );
    }
    let before = s.doc.project.clone();
    confirm(&mut s, 1, true);
    assert_eq!(s.doc.layer, 1);
    assert_eq!(s.layout.views[&4].layer, 1);
    assert!(s.layout.pins[&11].target(&s.doc).is_none());
    assert_eq!(s.layout.pins[&12].layer, 1);
    assert_eq!(prop(&s.doc.layers()[0].as_ref().unwrap().root, "Layer"), 0);
    assert_eq!(s.undo.len(), 1);
    s.history_step(false);
    assert_eq!(s.doc.project, before);
    assert_eq!(s.layout.views[&4].layer, 2);
    assert_eq!(s.layout.pins[&11].layer, 1);
    assert_eq!(s.layout.pins[&12].layer, 2);
    s.history_step(true);
    assert_eq!(s.layout.pins[&12].layer, 1);
    assert_eq!(s.layout.views[&4].layer, 1);
}
#[test]
fn spatial_handles_are_rewritten_before_ids_can_collide() {
    let mut s = Studio::new();
    let f = s.doc.fixture.clone();
    let other = s.doc.project.fixtures[1].id.clone();
    *s.doc.layers_mut() = vec![
        stack("Spatial.Emit.Fuel", 1),
        stack("Spatial.Emit.Fuel", 1),
        stack("Spatial.System.Fire", 1),
    ];
    for slot in s.doc.layers_mut()[..2].iter_mut().flatten() {
        slot.root
            .properties
            .insert("System".into(), json!(format!("{f}/2/1")));
    }
    s.doc.layers_mut()[2]
        .as_mut()
        .unwrap()
        .root
        .properties
        .insert(
            "Emitters".into(),
            json!([format!("{f}/0/1"), format!("{f}/1/1")]),
        );
    let mut copy = stack("Create.Copycat", 3).unwrap();
    copy.root.properties.insert("Fixture".into(), json!(f));
    copy.root.properties.insert("Layer".into(), json!(2));
    s.doc
        .project
        .content
        .insert(other.clone(), vec![Some(copy)]);
    s.doc.switch(f.clone(), 0);
    confirm(&mut s, 0, true);
    assert_eq!(s.doc.layers().len(), 2);
    assert_eq!(prop(s.doc.node().unwrap(), "System"), format!("{f}/1/1"));
    assert_eq!(
        prop(&s.doc.layers()[1].as_ref().unwrap().root, "Emitters"),
        json!([format!("{f}/0/1")])
    );
    assert_eq!(
        prop(
            &s.doc.project.content[&other][0].as_ref().unwrap().root,
            "Layer"
        ),
        1
    );
    confirm(&mut s, 1, false);
    assert_eq!(prop(s.doc.node().unwrap(), "System"), "");
    assert_eq!(s.doc.layers().len(), 2);
    s.history_step(false);
    assert_eq!(prop(s.doc.node().unwrap(), "System"), format!("{f}/1/1"));
}
#[test]
fn director_retains_a_slot_and_undo_restores_the_driver_focus() {
    let mut s = Studio::new();
    let fixtures = s.doc.project.content.clone();
    let mut source = stack("Create.Value", 1).unwrap();
    source.root.drivers.insert(
        "Value".into(),
        scenic::new_node("Create.Value.LFO", 2).unwrap(),
    );
    s.doc.project.director = vec![Some(source), None];
    s.doc.switch(DIR.into(), 0);
    s.doc.navigate(2);
    confirm(&mut s, 1, true);
    assert_eq!(s.doc.selection, 2);
    assert_eq!(s.doc.layers().len(), 1);
    confirm(&mut s, 0, false);
    assert_eq!(s.doc.layers(), &[None]);
    assert!(s.doc.route.is_empty());
    assert!(s.layer_removal_menu(0).is_err());
    assert_eq!(s.doc.project.content, fixtures);
    s.history_step(false);
    assert_eq!(s.doc.selection, 2);
    assert_eq!(s.doc.route, vec![(1, "Value".into())]);
}
#[test]
fn cancellation_and_stale_confirmations_never_remove_a_layer() {
    let mut s = Studio::new();
    let original = s.doc.project.clone();
    s.action("removelayer");
    let token = s.popup.as_ref().unwrap().rows[0].0.clone();
    s.key("escape", false);
    assert_eq!(s.doc.project, original);
    s.action("addlayer");
    let after = s.doc.project.clone();
    s.action(&token);
    assert_eq!(s.doc.project, after);
    assert_eq!(s.undo.len(), 1);
}
