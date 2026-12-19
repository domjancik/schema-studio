use super::*;

#[test]
fn fixture_model_is_one_searchable_choice_and_preserves_the_patch_on_cancel() {
    let mut s = Studio::new();
    s.frame(p(390., 844.));
    s.open_reference("fixturemodel").unwrap();
    let m = s.selector.as_mut().unwrap();
    assert_eq!(m.selected, ["RGB"]);
    assert!(!m.multiple && !m.create);
    m.query = "uv-cob".into();
    m.filter();
    assert_eq!(m.filtered.len(), 1);
    s.reference_key("enter", false, false);
    let custom = s.doc.project.clone();
    assert_eq!(custom.fixtures[0].dmx_model.as_deref(), Some("uv-cob"));
    assert_eq!(
        repatch::occupied(&custom, &custom.fixtures[0]),
        "U0 · 001–002"
    );
    let depth = s.undo.len();
    s.open_reference("fixturemodel").unwrap();
    assert_eq!(s.selector.as_ref().unwrap().selected, ["dmx:uv-cob"]);
    choose(&mut s, "RGBW");
    assert_eq!(s.doc.project, custom);
    assert!(s.repatch.is_some());
    s.resolve_patch("cancel").unwrap();
    assert_eq!(s.undo.len(), depth);
    s.open_reference("fixturemodel").unwrap();
    choose(&mut s, "RGB");
    assert!(s.doc.project.fixtures[0].dmx_model.is_none());
    s.history_step(false);
    assert_eq!(s.doc.project, custom);
}
#[test]
fn model_choices_use_all_pixels_and_a_stale_selection_cannot_retarget() {
    let mut s = Studio::new();
    let f = &mut s.doc.project.fixtures[0];
    f.address = 510;
    f.pixel_positions = vec![[0.; 3], [0.1, 0., 0.]];
    s.doc.project.output.channels_per_universe = 510;
    let pjt = &s.doc.project;
    assert_eq!(
        repatch::occupied(pjt, &pjt.fixtures[0]),
        "U0 · 510 → U1 · 005"
    );
    s.open_reference("fixturemodel").unwrap();
    let m = s.selector.as_ref().unwrap();
    assert!(
        m.choices
            .iter()
            .any(|v| v.id == "RGBW" && v.detail.starts_with("8 ch"))
    );
    assert!(
        m.choices
            .iter()
            .any(|v| v.id == "dmx:uv-cob" && v.detail.starts_with("4 ch"))
    );
    s.doc.switch("fixture-2".into(), 0);
    assert!(s.reference_action("1").is_err());
    assert!(s.selector.is_none());
    s.doc.project.fixtures[0].output = map_add::NO_OUTPUT.into();
    assert_eq!(
        repatch::occupied(&s.doc.project, &s.doc.project.fixtures[0]),
        "No output"
    );
}

fn studio(keys: &[&str]) -> Studio {
    let mut s = Studio::new();
    let mut p = seed();
    for (f, k) in p.fixtures.iter().zip(keys) {
        p.content.insert(
            f.id.clone(),
            vec![Some(Stack {
                name: k.to_string(),
                enabled: true,
                root: scenic::new_node(k, 1).unwrap(),
            })],
        );
    }
    s.doc = Doc::new(p);
    s
}
fn choose(s: &mut Studio, id: &str) {
    let idx = s
        .selector
        .as_ref()
        .unwrap()
        .choices
        .iter()
        .position(|item| item.id == id)
        .unwrap();
    s.reference_action(&idx.to_string()).unwrap();
}
#[test]
fn emitter_reassignment_synchronizes_both_lists_and_undo() {
    let mut s = studio(&[FUEL, FIRE, FIRE, SPARKS]);
    let ids: Vec<_> = s
        .doc
        .project
        .fixtures
        .iter()
        .map(|f| format!("{}/0/1", f.id))
        .collect();
    for id in &ids[1..3] {
        s.open_reference("prop:System").unwrap();
        assert!(
            !s.selector
                .as_ref()
                .unwrap()
                .choices
                .iter()
                .any(|c| c.id == ids[3])
        );
        choose(&mut s, id);
        assert_eq!(prop(s.doc.node().unwrap(), "System"), json!(id));
        assert_eq!(
            prop(resolve(&s.doc.project, id).unwrap(), "Emitters"),
            json!([ids[0]])
        );
    }
    assert_eq!(
        prop(resolve(&s.doc.project, &ids[1]).unwrap(), "Emitters"),
        json!([])
    );
    s.history_step(false);
    assert_eq!(prop(s.doc.node().unwrap(), "System"), ids[1]);
    assert_eq!(
        prop(resolve(&s.doc.project, &ids[1]).unwrap(), "Emitters"),
        json!([ids[0]])
    );
    assert_eq!(
        prop(resolve(&s.doc.project, &ids[2]).unwrap(), "Emitters"),
        json!([])
    );
}
#[test]
fn emitter_multiselect_respects_types_drafts_and_all_linked_mode() {
    let mut s = studio(&[SPARKS, BURST, BURST, FUEL, FIRE]);
    let ids: Vec<_> = s
        .doc
        .project
        .fixtures
        .iter()
        .map(|f| format!("{}/0/1", f.id))
        .collect();
    s.open_reference("prop:Heat system").unwrap();
    choose(&mut s, &ids[4]);
    assert_eq!(prop(s.doc.node().unwrap(), "Heat system"), ids[4]);
    s.open_reference("prop:Emitters").unwrap();
    assert_eq!(s.selector.as_ref().unwrap().choices.len(), 2);
    choose(&mut s, &ids[1]);
    choose(&mut s, &ids[2]);
    assert_eq!(prop(s.doc.node().unwrap(), "Emitters"), json!([]));
    s.key("enter", true);
    assert_eq!(
        prop(s.doc.node().unwrap(), "Emitters"),
        json!([ids[1], ids[2]])
    );
    for id in &ids[1..3] {
        assert_eq!(prop(resolve(&s.doc.project, id).unwrap(), "System"), ids[0]);
    }
    s.write("prop:All emitters", json!(true)).unwrap();
    s.open_reference("prop:Emitters").unwrap();
    s.reference_action("apply").unwrap();
    assert_eq!(prop(s.doc.node().unwrap(), "All emitters"), true);
    s.open_reference("prop:Emitters").unwrap();
    choose(&mut s, &ids[1]);
    s.reference_action("apply").unwrap();
    assert_eq!(prop(s.doc.node().unwrap(), "Emitters"), json!([ids[2]]));
    assert_eq!(prop(s.doc.node().unwrap(), "All emitters"), false);
    s.doc.selected().unwrap().drivers.insert(
        "All emitters".into(),
        scenic::new_node("Create.Value", 2).unwrap(),
    );
    s.open_reference("prop:Emitters").unwrap();
    choose(&mut s, &ids[1]);
    s.reference_action("apply").unwrap();
    assert!(s.doc.node().unwrap().drivers.contains_key("All emitters"));
    assert_eq!(
        prop(s.doc.node().unwrap(), "Emitters"),
        json!([ids[2], ids[1]])
    );
}
#[test]
fn inline_and_inspector_use_stable_ids_and_reject_stale_selections() {
    let mut s = studio(&["Create.Reference.Fixture", "Create.Value"]);
    let f = &mut s.doc.project.fixtures;
    f[0].name = "Same".into();
    f[1].name = "Same".into();
    let target = f[1].id.clone();
    let mut c = Canvas::default();
    s.inline_rows(
        &mut c,
        rect(0., 0., 400., 180.),
        s.doc.node().unwrap(),
        MINT,
    );
    let h = c
        .hits
        .iter()
        .find(|h| h.key == "inline:1:refs:prop:Fixture")
        .unwrap();
    s.action(&h.key);
    choose(&mut s, &target);
    assert_eq!(prop(s.doc.node().unwrap(), "Fixture"), target);
    s.doc.project.fixtures[1].name = "Renamed".into();
    let n = s.doc.node().unwrap();
    assert_eq!(
        label(&s.doc.project, n, "Fixture", &prop(n, "Fixture")).unwrap(),
        "Renamed"
    );
    s.action("field:prop:Fixture");
    assert!(s.field.is_none() && s.selector.is_some());
    s.doc.switch(target, 0);
    assert!(s.reference_action("0").is_err());
    assert!(s.selector.is_none());
    assert!(!s.doc.node().unwrap().properties.contains_key("Fixture"));
}
#[test]
fn groups_select_every_member_and_allow_explicit_creation_only_in_setup() {
    let mut s = studio(&["Create.Position.Group.Center"]);
    for f in s.doc.project.fixtures.iter_mut().take(2) {
        f.groups.push("Left: A".into());
    }
    s.open_reference("showgroup").unwrap();
    choose(&mut s, "Left: A");
    assert_eq!(s.targets().len(), 2);
    s.open_reference("op:Group").unwrap();
    choose(&mut s, "Left: A");
    assert_eq!(s.desk.settings["Group"], "Left: A");
    s.open_reference("prop:Group").unwrap();
    s.commit_text("unknown");
    s.key("enter", false);
    assert!(s.selector.is_some());
    s.cancel();
    s.open_reference("prop:Group").unwrap();
    choose(&mut s, "Left: A");
    assert_eq!(prop(s.doc.node().unwrap(), "Group"), "Left: A");
}
#[test]
fn assignment_only_lists_registered_stacks_and_preserves_missing_references() {
    let mut s = studio(&["Assign.Group"]);
    s.rig
        .registry
        .insert("Stack".into(), vec!["Show: RGB".into()]);
    let before = s.doc.project.clone();
    s.open_reference("prop:Stack").unwrap();
    assert!(
        s.selector
            .as_ref()
            .unwrap()
            .choices
            .iter()
            .any(|c| c.missing)
    );
    s.cancel();
    assert_eq!(s.doc.project, before);
    s.open_reference("prop:Stack").unwrap();
    choose(&mut s, "Show: RGB");
    assert_eq!(prop(s.doc.node().unwrap(), "Stack"), "Show: RGB");
    s.open_reference("prop:Transition").unwrap();
    choose(&mut s, "");
    assert_eq!(prop(s.doc.node().unwrap(), "Transition"), "");
}
#[test]
fn batch_skips_protected_l1_uses_exact_names_and_commits_once() {
    let mut s = studio(&[
        "Create.Color",
        "Create.Value",
        "Create.Value",
        "Create.Value",
        "Create.Value",
        "Create.Value",
    ]);
    let ids: Vec<_> = s
        .doc
        .project
        .fixtures
        .iter()
        .map(|f| f.id.clone())
        .collect();
    for f in s.doc.project.fixtures.iter_mut().take(6) {
        f.groups = vec!["Warm: A, B".into()]
    }
    s.doc.project.fixtures[1].groups.push("Side".into());
    s.doc.show.keep.insert(ids[2].clone());
    let stack = s.doc.stack().unwrap().clone();
    s.doc.show.manual.insert(ids[3].clone(), stack.clone());
    s.doc.show.cues.push(operator::Cue {
        controls: vec![],
        name: "Show".into(),
        items: BTreeMap::from([(
            ids[4].clone(),
            operator::CueTarget::Attributes(Box::new(stack.clone())),
        )]),
        fade: 1.,
        follow: 0.,
        mask: 1,
    });
    let before = s.doc.project.clone();
    s.action("applygroups");
    choose(&mut s, "Warm: A, B");
    choose(&mut s, "Side");
    s.reference_action("apply").unwrap();
    assert_eq!(
        s.selector.as_ref().unwrap().selected,
        vec![ids[1].clone(), ids[5].clone()]
    );
    choose(&mut s, &ids[5]);
    s.reference_action("apply").unwrap();
    let mut expected = before.clone();
    expected.content.get_mut(&ids[1]).unwrap()[0] = Some(stack);
    assert_eq!(s.doc.project, expected);
    assert_eq!(s.undo.len(), 1);
    s.history_step(false);
    assert_eq!(s.doc.project, before);
    s.history_step(true);
    assert_eq!(s.doc.project, expected);
}

#[test]
fn batch_uses_the_current_selection_without_changing_it_or_accepting_a_stale_review() {
    let mut s = studio(&["Create.Color", "Create.Value", "Create.Value"]);
    let ids: Vec<_> = s
        .doc
        .project
        .fixtures
        .iter()
        .map(|f| f.id.clone())
        .collect();
    s.group = BTreeSet::from([ids[1].clone(), ids[2].clone()]);
    let group = s.group.clone();
    s.action("savecontent");
    s.action("apply:0");
    assert_eq!(s.selector.as_ref().unwrap().selected.len(), 2);
    let before = s.doc.project.clone();
    s.serial += 1;
    assert!(s.reference_action("apply").is_err());
    assert_eq!(s.doc.project, before);
    s.desk.locked = true;
    assert!(s.open_group_apply(None, false).is_err());
    s.desk.locked = false;
    s.action("apply:0");
    s.reference_action("apply").unwrap();
    assert_eq!(s.group, group);
    assert_eq!(s.doc.fixture, ids[0]);
    for id in ids.iter().take(3) {
        assert_eq!(s.doc.project.content[id][0], Some(s.library[0].clone()));
    }
}

#[test]
fn managed_group_copy_keeps_each_stationary_aim_and_does_not_link_the_stacks() {
    let mut s = Studio::new();
    for k in ["blank", "blank", "patch"] {
        s.desk_action(k).unwrap()
    }
    let ids = s.targets();
    let f = s.doc.project.fixtures[1].clone();
    s.doc
        .selected()
        .unwrap()
        .properties
        .insert("Amount".into(), json!(0.35));
    let group = s.doc.project.fixtures[0].groups[0].clone();
    s.open_group_apply(None, false).unwrap();
    choose(&mut s, &group);
    s.reference_action("apply").unwrap();
    s.reference_action("apply").unwrap();
    let copied = &s.doc.project.content[&ids[1]][0].as_ref().unwrap().root;
    assert_eq!(prop(copied, "Amount"), json!(0.35));
    assert_eq!(prop(copied.find(3).unwrap(), "Position"), json!(f.position));
    assert_eq!(s.doc.show_issue(&ids[1]), None);
    s.write("prop:Amount", json!(0.89)).unwrap();
    assert_eq!(
        prop(
            &s.doc.project.content[&ids[1]][0].as_ref().unwrap().root,
            "Amount"
        ),
        json!(0.35)
    );
}

#[test]
fn batch_warns_about_an_offline_layer_and_leaves_third_party_routes_untouched() {
    let mut s = studio(&["Create.Layer.Above", "Create.Color"]);
    let dest = s.doc.project.fixtures[1].id.clone();
    s.group = BTreeSet::from([dest.clone()]);
    s.open_group_apply(None, true).unwrap();
    assert!(
        s.selector.as_ref().unwrap().choices[0]
            .detail
            .contains("L2 offline")
    );
    s.cancel();
    let mut fire = scenic::new_node(FIRE, 3).unwrap();
    let mut fuel = scenic::new_node(FUEL, 4).unwrap();
    let from = s.doc.fixture.clone();
    fire.properties.insert(
        "Emitters".into(),
        json!([format!("{from}/0/4"), "fixture-3/0/4"]),
    );
    fuel.properties
        .insert("System".into(), json!(format!("{from}/0/3")));
    fire.children.push(fuel);
    s.doc.set_root(Some(fire)).unwrap();
    s.doc.repair();
    s.open_group_apply(None, true).unwrap();
    s.reference_action("apply").unwrap();
    let result = &s.doc.project.content[&dest][0].as_ref().unwrap().root;
    assert_eq!(
        prop(result, "Emitters"),
        json!([format!("{dest}/0/4"), "fixture-3/0/4"])
    );
    assert_eq!(
        prop(result.find(4).unwrap(), "System"),
        json!(format!("{dest}/0/3"))
    );
}
#[test]
fn selected_group_edits_are_scoped_reversible_and_guarded() {
    let mut s = studio(&[]);
    let fixtures = &mut s.doc.project.fixtures;
    for f in &mut *fixtures {
        f.groups.clear()
    }
    fixtures[0].groups = vec!["Aux".into(), "Warm".into()];
    fixtures[1].groups = vec!["Aux".into()];
    fixtures[2].groups = vec!["Warm".into()];
    s.group = fixtures[..2].iter().map(|f| f.id.clone()).collect();
    let before = s.doc.project.clone();
    s.open_reference("mapgroups").unwrap();
    for _ in 0..3 {
        choose(&mut s, "Warm")
    }
    s.reference_action("apply").unwrap();
    assert!(s.undo.is_empty());
    s.open_reference("mapgroups").unwrap();
    choose(&mut s, "Warm");
    choose(&mut s, "Aux");
    s.reference_action("apply").unwrap();
    assert_eq!(s.undo.len(), 1);
    for f in &s.doc.project.fixtures[..3] {
        assert_eq!(f.groups, ["Warm"])
    }
    s.action("undo");
    assert_eq!(s.doc.project, before);
    s.open_reference("mapgroups").unwrap();
    choose(&mut s, "Aux");
    s.serial += 1;
    assert!(s.reference_action("apply").is_err());
    s.desk.locked = true;
    assert!(s.open_reference("mapgroups").is_err());
    assert_eq!(s.doc.project, before);
}
