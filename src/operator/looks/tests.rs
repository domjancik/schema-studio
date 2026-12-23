use super::*;

#[test]
fn xyz_positions_keep_inactive_vectors_out_of_operator_edits() {
    let mut s = Studio::new();
    let id = s.doc.fixture.clone();
    let mut stack = basic([1., 2., 3.]).unwrap();
    let position = find_mut(&mut stack.root, AIM).unwrap();
    position.properties.insert("Mode".into(), json!(1));
    position.properties.insert("X".into(), json!(8.));
    assert_eq!(channel(&stack.root, "X"), 8.);
    correct(&mut stack.root, "X", json!(5.)).unwrap();
    assert_eq!(channel(&stack.root, "X"), 5.);
    placement::align_stack(&mut stack, [1., 2., 3.], [4., 5., 6.]);
    assert_eq!(
        prop(find(&stack.root, AIM).unwrap(), "Position"),
        json!([1., 2., 3.])
    );
    put(&mut s.doc, &id, stack).unwrap();
    s.doc.show.managed.insert(id.clone());
    assert!(CueTarget::capture(&s.doc, &id, false).is_ok());
    assert!(CueTarget::capture(&s.doc, &id, true).is_ok());
    let xyz = super::super::stack(&s.doc, &id).unwrap().clone();
    let vector = basic([4., 5., 6.]).unwrap();
    for (from, to, target_mode) in [(&xyz, &vector, 0), (&vector, &xyz, 1)] {
        put(&mut s.doc, &id, to.clone()).unwrap();
        let cue = Cue {
            name: "Move".into(),
            items: BTreeMap::from([(id.clone(), CueTarget::Attributes(Box::new(from.clone())))]),
            mask: 4,
            fade: 0.,
            follow: 0.,
            controls: vec![],
        };
        s.doc.show.cues = vec![cue.clone()];
        let project = s.doc.authored().unwrap();
        let entries = schema_rs::show::project_cue(&project, 0).unwrap();
        let projected = entries[0].stack.as_ref().unwrap();
        let local = recall_stack(to, &cue, from).unwrap();
        assert_eq!(
            prop(find(&projected.root, AIM).unwrap(), "Mode").as_f64(),
            Some(target_mode as f64)
        );
        for k in ["X", "Y", "Z"] {
            assert_eq!(
                channel(&projected.root, k).as_f64(),
                channel(&from.root, k).as_f64()
            );
            assert_eq!(
                channel(&local.root, k).as_f64(),
                channel(&from.root, k).as_f64()
            );
        }
    }
    let mut driven = vector;
    find_mut(&mut driven.root, AIM).unwrap().drivers.insert(
        "Position.Z".into(),
        scenic::new_node("Create.Value", 4).unwrap(),
    );
    put(&mut s.doc, &id, driven).unwrap();
    assert!(CueTarget::capture(&s.doc, &id, true).is_err());
    assert!(CueTarget::capture(&s.doc, &id, false).is_ok());
}

#[test]
fn custom_layer_snapshot_roundtrips_across_mixed_selections() {
    let mut s = Studio::new();
    let id = s.doc.fixture.clone();
    let second = s.doc.project.fixtures[1].id.clone();
    let live = s.doc.stack().unwrap().clone();
    assert!(live.root.drivers.contains_key("Value"));
    assert!(live.root.driver_ranges.contains_key("Value"));
    let mut disabled = live.clone();
    disabled.enabled = false;
    let mut layers = vec![None; MAX_LAYERS];
    layers[1] = Some(disabled);
    layers[MAX_LAYERS - 1] = Some(live.clone());
    s.doc.project.content.insert(id.clone(), layers);
    s.doc.project.content.insert(second.clone(), vec![None]);
    s.doc.switch(id.clone(), MAX_LAYERS - 1);
    s.group = BTreeSet::from([id.clone(), second.clone()]);
    let before = s.doc.project.clone();
    s.desk.settings["Fade"] = json!(0.);
    s.desk_action("capture").unwrap();
    assert_eq!(before, s.doc.project);
    assert!(s.cue_preview(0).iter().all(|(_, ok)| *ok));
    let saved = serde_json::to_string(&s.doc.show).unwrap();
    s.doc.show = serde_json::from_str(&saved).unwrap();
    s.doc
        .project
        .content
        .insert(id.clone(), vec![Some(live.clone())]);
    s.doc
        .project
        .content
        .insert(second.clone(), vec![Some(live.clone()), Some(live)]);
    s.doc.project.fixtures[0].dimmer = 0.65;
    s.doc.show.managed.insert(id.clone());
    s.group.clear();
    s.doc.switch(s.doc.project.fixtures[2].id.clone(), 0);
    let other = s.doc.fixture.clone();
    let edited = s.doc.project.clone();
    s.recall(0).unwrap();
    assert_eq!(s.doc.project.content[&id], before.content[&id]);
    assert_eq!(s.doc.project.content[&second], vec![None, None]);
    assert_eq!(s.doc.project.content[&other], edited.content[&other]);
    assert_eq!(edited.fixtures, s.doc.project.fixtures);
    assert_eq!(edited.director, s.doc.project.director);
    assert!(!s.doc.show.managed.contains(&id));
    s.history_step(false);
    assert_eq!(s.doc.project, edited);
}

#[test]
fn legacy_mask_all_only_touches_managed_l1() {
    let mut s = Studio::new();
    let id = s.doc.fixture.clone();
    let custom = s.doc.stack().unwrap().clone();
    let generated = basic([0., 1., 2.]).unwrap();
    let legacy = json!({"name":"Old look","items":{(id.clone()):generated},"mask":15,"fade":0.0,"follow":0.0});
    let cue: Cue = serde_json::from_value(legacy.clone()).unwrap();
    assert!(!cue.all_layers());
    assert_eq!(serde_json::to_value(&cue).unwrap(), legacy);
    s.doc.show.cues.push(cue);
    assert!(s.recall(0).is_err());
    s.desk_action("prepare").unwrap();
    s.desk_action("prepare").unwrap();
    s.doc.layers_mut()[1] = Some(custom.clone());
    s.recall(0).unwrap();
    assert_eq!(s.doc.layers()[1], Some(custom));
    assert_eq!(s.doc.stack().unwrap().name, "Old look");
}

#[test]
fn invalid_late_target_cannot_partially_recall_or_drop_manual_edits() {
    let mut s = Studio::new();
    s.desk_action("capture").unwrap();
    let id = s.doc.fixture.clone();
    let saved = s.doc.stack().unwrap().clone();
    s.doc.show.manual.insert(id.clone(), saved);
    let items = &mut s.doc.show.cues[0].items;
    items.insert("zz-missing".into(), items[&id].clone());
    let book = s.doc.show.clone();
    let project = s.doc.project.clone();
    let history = s.undo.len();
    assert!(s.recall(0).is_err());
    assert_eq!(book, s.doc.show);
    assert_eq!(project, s.doc.project);
    assert_eq!(history, s.undo.len());
}

#[test]
fn spatial_effect_links_follow_engine_assigned_ids_after_adoption() {
    let mut s = Studio::new();
    let id = s.doc.fixture.clone();
    let effect = |kind: &str, key: u64, props: Value| {
        Some(Stack {
            name: kind.into(),
            enabled: true,
            root: node(kind, key, props, vec![]).unwrap(),
        })
    };
    let system = format!("{id}/2/40");
    s.doc.layers_mut()[0] = effect("Spatial.Sample.Fire", 2, json!({"System":system}));
    s.doc.layers_mut()[1] = effect("Spatial.Emit.Fuel", 3, json!({"System":system}));
    s.doc.layers_mut()[2] = effect(
        "Spatial.System.Fire",
        40,
        json!({"Emitters":[format!("{id}/1/3")]}),
    );
    s.desk.settings["Fade"] = json!(0.1);
    s.desk_action("capture").unwrap();
    let old = s.doc.show.cues.clone();
    s.doc
        .project
        .content
        .insert(id.clone(), vec![Some(basic([0.; 3]).unwrap()); 3]);
    s.recall(0).unwrap();
    let mut mixer = Mixer::new(s.doc.project.clone());
    mixer.frame(
        Some(Job {
            serial: s.serial,
            ..Default::default()
        }),
        0.,
    );
    for _ in 0..30 {
        mixer.frame(None, 0.);
    }
    s.ingest(mixer.frame(None, 0.).clone());
    let root = |i: usize| &s.doc.layers()[i].as_ref().unwrap().root;
    assert_eq!(root(2).behavior, "Spatial.System.Fire");
    assert_ne!(root(2).id, 40);
    for i in [0, 1] {
        assert_eq!(
            root(i).properties["System"],
            format!("{id}/2/{}", root(2).id)
        );
    }
    assert_eq!(
        root(2).properties["Emitters"],
        json!([format!("{id}/1/{}", root(1).id)])
    );
    assert_eq!(s.doc.show.cues, old);
}
