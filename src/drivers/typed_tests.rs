use super::*;
fn studio(key: &str) -> Studio {
    let mut s = Studio::new();
    s.doc.switch("fixture-1".into(), 0);
    s.doc
        .set_root(Some(scenic::new_node(key, 1).unwrap()))
        .unwrap();
    s.doc.navigate(1);
    s
}
fn constant(key: &str, field: &str, v: Value) -> Node {
    let mut n = scenic::new_node(key, 1).unwrap();
    n.properties.insert(field.into(), v);
    n
}
fn capture(s: &Studio) -> crate::engine::Readout {
    assert!(!s.doc.project.output.enabled);
    let mut mixer = crate::engine::Mixer::new(s.doc.project.clone());
    for _ in 0..5 {
        mixer.frame(None, 0.);
    }
    mixer.frame(None, 0.).clone()
}
#[test]
fn edits_after_stack_bundle_import_use_the_loaded_registry() {
    let mut s = studio("Create.Color");
    s.action("savecontent");
    s.save().unwrap();
    s.load().unwrap();
    assert!(s.doc.extras.is_some());
    let mut mix = crate::engine::Mixer::new(seed());
    let frame = |doc: &Doc| crate::engine::Job {
        project: Some(doc.project.clone()),
        extras: doc.extras.clone(),
        ..Default::default()
    };
    assert_eq!(mix.frame(Some(frame(&s.doc)), 0.).message, "");
    s.write("prop:Color", json!("#0000ff")).unwrap();
    let read = mix.frame(Some(frame(&s.doc)), 0.);
    assert_eq!(read.message, "");
    assert_eq!(read.channels[..3], [0, 0, 255]);
}

#[test]
fn whole_color_then_component_then_release() {
    let mut s = studio("Create.Color");
    s.write("prop:Color", json!("#ff0000")).unwrap();
    s.edit("blue", |d| {
        d.insert_driver("Color", constant("Create.Color", "Color", json!("#0000ff")))
            .map(drop)
    })
    .unwrap();
    s.edit("red", |d| {
        d.insert_driver("Color.R", constant("Create.Value", "Value", json!(1.)))
            .map(drop)
    })
    .unwrap();
    assert_eq!(&capture(&s).channels[..3], &[255, 0, 255]);
    s.write("max:Color.R", json!(0.5)).unwrap();
    assert!((127..=128).contains(&capture(&s).channels[0]));
    s.action("undrive:Color.R");
    assert_eq!(&capture(&s).channels[..3], &[0, 0, 255]);
    s.action("undrive:Color");
    assert_eq!(&capture(&s).channels[..3], &[255, 0, 0]);
    s.history_step(false);
    s.history_step(false);
    assert_eq!(s.doc.node().unwrap().driver_ranges["Color.R"], [0., 0.5]);
}
#[test]
fn group_recipes_have_engine_order_nested_editable_ids_and_one_step_undo() {
    let mut s = studio("Create.Position");
    s.driver_choices("Position").unwrap();
    let menu = s.popup.take().unwrap();
    let ids: Vec<_> = menu
        .rows
        .iter()
        .filter_map(|(id, _)| id.strip_prefix("recipe:1:Position:"))
        .collect();
    assert_eq!(
        json!(ids),
        descriptor(s.doc.node().unwrap(), "Position").unwrap()["suggestions"]
    );
    let mut normalized = studio(schema_rs::recipes::BOUNDS);
    normalized.driver_choices("Coordinates").unwrap();
    let popup = normalized.popup.take().unwrap();
    let ordered: Vec<_> = popup
        .rows
        .iter()
        .filter_map(|(k, _)| k.strip_prefix("recipe:1:Coordinates:"))
        .collect();
    assert_eq!(ordered.len(), 2);
    assert_eq!(
        json!(ordered),
        descriptor(normalized.doc.node().unwrap(), "Coordinates").unwrap()["suggestions"]
    );
    for id in ordered {
        normalized
            .use_recipe(&format!("1:Coordinates:{id}"))
            .unwrap();
        assert!(capture(&normalized).aim[0].is_some());
        normalized.history_step(false);
    }
    assert!(s.use_recipe("1:Position:color.gray").is_err());
    let original = s.doc.project.clone();
    s.use_recipe("1:Position:group.bounce").unwrap();
    let n = s.doc.node().unwrap();
    let bounds = &n.drivers["Position"];
    assert_eq!(bounds.behavior, schema_rs::recipes::BOUNDS);
    assert_eq!(bounds.drivers.len(), 2);
    assert_ne!(n.id, bounds.id);
    assert_ne!(
        bounds.drivers["Coordinates"].id,
        bounds.drivers["Coordinates.Y"].id
    );
    assert_eq!(s.undo.len(), 1);
    assert!(s.use_recipe("1:Position:group.random").is_err());
    let round: Project = serde_json::from_value(json!(s.doc.project)).unwrap();
    round.validate().unwrap();
    s.history_step(false);
    assert_eq!(s.doc.project, original);
    s.history_step(true);
    s.drive_parameter("prop:Position", None).unwrap();
    s.write("prop:Group", json!("front")).unwrap();
    assert_eq!(s.read("prop:Group"), "front");
}
#[test]
fn raw_axis_maps_only_on_request_and_preserves_vector() {
    let mut s = studio("Create.Position");
    s.doc
        .insert_driver(
            "Position",
            constant("Create.Position", "Position", json!([3., 4., 5.])),
        )
        .unwrap();
    s.doc
        .insert_driver("Position.Y", constant("Create.Value", "Value", json!(2.)))
        .unwrap();
    assert_eq!(capture(&s).aim[0].unwrap().to_array(), [3., 2., 5.]);
    s.action("mapvalue:Position.Y");
    s.write("max:Position.Y", json!(8.)).unwrap();
    assert_eq!(capture(&s).aim[0].unwrap().to_array(), [3., 8., 5.]);
    s.action("undrive:Position.Y");
    assert_eq!(capture(&s).aim[0].unwrap().to_array(), [3., 4., 5.]);
    let mut r = studio("Create.Rotation");
    r.doc.attach_driver("Rotation").unwrap();
    r.doc.attach_driver("Rotation.Z").unwrap();
    r.doc.validate().unwrap();
    assert_eq!(
        r.doc.node().unwrap().drivers["Rotation"].behavior,
        "Create.Rotation"
    );
}
#[test]
fn numeric_script_parameters_validate_drive_and_remove_atomically() {
    for behavior in ["Script.Value", "Script.Pixel"] {
        let mut s = studio(behavior);
        assert!(s.change_parameter("if", true).is_err());
        assert!(s.change_parameter("bad name", true).is_err());
        s.write("paramname", json!("gain")).unwrap();
        assert!(s.change_parameter("gain", true).is_err());
        s.write("prop:param.gain", json!(0.7)).unwrap();
        s.use_recipe("1:param.gain:value.oscillate").unwrap();
        s.action("mapvalue:param.gain");
        s.write("max:param.gain", json!(2.)).unwrap();
        let before = s.doc.node().unwrap().clone();
        s.change_parameter("gain", false).unwrap();
        let n = s.doc.node().unwrap();
        assert!(!n.properties.contains_key("param.gain"));
        assert!(!n.drivers.contains_key("param.gain"));
        assert!(!n.driver_ranges.contains_key("param.gain"));
        s.history_step(false);
        assert_eq!(*s.doc.node().unwrap(), before);
    }
}
#[test]
fn group_xyz_pins_and_routes_bind_to_the_new_coordinate() {
    let mut s = studio(schema_rs::recipes::BOUNDS);
    let old = "Create.Position.Group.XYZ";
    let root:Node=serde_json::from_value(json!({"id":1,"behavior":old,"properties":{"X":0.2,"Y":0.3,"Z":0.8},
        "drivers":{"Y":{"id":2,"behavior":"Create.Value","properties":{"Value":0.2}}},"driver_ranges":{"Y":[0.1,0.8]}})).unwrap();
    s.doc.set_root(Some(root)).unwrap();
    s.doc.route = vec![(1, "Y".into())];
    s.doc.upgrade_route();
    assert_eq!(s.doc.route[0].1, "Coordinates.Y");
    assert_eq!(s.doc.root().unwrap().id, 2);
    s.layout.pins.insert(
        123,
        Pin {
            fixture: "fixture-1".into(),
            layer: 0,
            id: 1,
            behavior: old.into(),
            key: "X".into(),
        },
    );
    s.layout.upgrade_bindings(&s.doc.project);
    assert_eq!(s.read("bind:123"), 0.2);
    s.write("bind:123", json!(0.7)).unwrap();
    let n = &s.doc.stack().unwrap().root;
    assert_eq!(prop(n, "Coordinates"), json!([0.7, 0.3, 0.8]));
    assert_eq!(n.driver_ranges["Coordinates.Y"], [0.1, 0.8]);
    assert_eq!(
        select_block::preset(&n.behavior, "Create.Position.Group.Slide"),
        Some(1)
    );
}
