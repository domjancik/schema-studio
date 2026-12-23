use super::*;
#[test]
fn family_modes_follow_catalog_in_all_editors_and_preserve_dormant_drivers() {
    let mut count = 0;
    for b in scenic::catalog() {
        let Some(rows) = b.info.get("mode_properties").and_then(Value::as_array) else {
            continue;
        };
        count += 1;
        let labels = modes(b.key).unwrap();
        assert_eq!(labels.len(), rows.len());
        for (i, row) in rows.iter().enumerate() {
            let mut n = scenic::new_node(b.key, 1).unwrap();
            n.properties.insert("Mode".into(), json!(i));
            let keys = parameters(&n)
                .into_iter()
                .map(|(k, _)| k)
                .collect::<Vec<_>>();
            assert_eq!(keys[0], "Mode");
            assert_eq!(json!(&keys[1..]), *row, "{} {i}", b.key);
        }
    }
    assert_eq!(count, 6);
    assert_eq!(
        preset("Create.Color.Flash", "create.color.flash.bpm"),
        Some(1)
    );
    assert_eq!(preset("Modify.Value.Edge", "falling"), Some(1));
    let mut s = editor("Create.Color.Flash", 0);
    let n = s.doc.selected().unwrap();
    n.properties.insert("Interval".into(), json!(7.5));
    n.drivers.insert(
        "Interval".into(),
        scenic::new_node("Create.Value", 4).unwrap(),
    );
    n.driver_ranges.insert("Interval".into(), [0.3, 8.]);
    s.action("option:1:prop:Mode");
    let n = s.doc.node().unwrap();
    assert_eq!(mode(n), 1);
    assert!(drivers(n).next().is_none());
    let mut canvas = Canvas::default();
    let r = rect(0., 0., 500., 1100.);
    s.inspector_panel(&mut canvas, 0, r, "Inspector", 0.);
    s.parameter_rows(&mut canvas, r, n, MINT, 30, 0, true);
    assert!(!canvas.hits.iter().any(|h| h.key.contains("Interval")));
    assert!(
        canvas
            .hits
            .iter()
            .any(|h| h.key == "inline:1:slider:prop:BPM")
    );
    assert!(
        s.parameters_for_dial(true)
            .iter()
            .all(|p| p.property != "Interval")
    );
    let saved: Node = serde_json::from_value(json!(n)).unwrap();
    assert_eq!(saved.driver_ranges["Interval"], [0.3, 8.]);
    assert_eq!(saved.properties["Interval"], 7.5);
    assert_eq!(saved.drivers["Interval"].id, 4);
    s.history_step(false);
    assert_eq!(drivers(s.doc.node().unwrap()).next().unwrap(), "Interval");
    s.history_step(true);
    assert_eq!(mode(s.doc.node().unwrap()), 1);
}

fn editor(key: &str, mode: usize) -> Studio {
    let mut s = Studio::new();
    let mut root = scenic::new_node(key, 1).unwrap();
    root.properties.insert("Mode".into(), json!(mode));
    for (id, color) in [(2, "#ff0000"), (3, "#0000ff")] {
        let mut c = scenic::new_node("Create.Color", id).unwrap();
        c.properties.insert("Color".into(), json!(color));
        root.children.push(c);
    }
    let mut p = seed();
    p.content.get_mut("fixture-1").unwrap()[0]
        .as_mut()
        .unwrap()
        .root = root;
    s.doc = Doc::new(p);
    s.doc.switch("fixture-1".into(), 0);
    s.doc.navigate(1);
    s
}

#[test]
fn modes_are_numeric_and_shared_by_inspector_and_inline() {
    for (key, count) in [(SELECT, 11), (SWITCH, 3), (PRIORITY, 4)] {
        let mut s = editor(key, 0);
        assert_eq!(modes(key).unwrap().len(), count);
        for mode in 0..count {
            s.action(&format!("option:{mode}:prop:Mode"));
            assert_eq!(s.read("prop:Mode"), json!(mode), "{key} {mode} {}", s.info);
            let n = s.doc.node().unwrap();
            let mut canvas = Canvas::default();
            let r = rect(0., 0., 500., 1600.);
            s.inspector_panel(&mut canvas, 0, r, "Inspector", 0.);
            s.parameter_rows(&mut canvas, r, n, MINT, 32, 0, true);
            let hit = |key: &str| canvas.hits.iter().any(|h| h.key == key);
            for prefix in ["", "inline:1:"] {
                let has = |suffix: &str| hit(&format!("{prefix}{suffix}"));
                assert!(has("enum:Mode"), "{key} {mode}");
                assert_eq!(has("slider:prop:Fader"), key == SELECT && mode == 10);
                assert_eq!(
                    has("caseat:1"),
                    key == SWITCH || key == SELECT && matches!(mode, 2 | 6 | 7)
                );
                assert!(!has("field:prop:Cases") && !has("field:prop:Thresholds"));
            }
        }
    }
}
#[test]
fn threshold_slots_preserve_neighbors_validate_and_undo() {
    let mut s = editor(SELECT, 2);
    s.action("inline:1:caseat:1");
    s.field.as_mut().unwrap().text = "0.625".into();
    s.key("enter", false);
    assert_eq!(
        s.read("prop:Thresholds"),
        json!([null, 0.625]),
        "{}",
        s.info
    );
    s.write_case(0, json!("-1.2")).unwrap();
    assert!(s.write_case(1, json!("NaN")).is_err());
    assert_eq!(s.read("prop:Thresholds"), json!([-1.2, 0.625]));
    s.history_step(false);
    assert_eq!(s.read("prop:Thresholds"), json!([null, 0.625]));
    s.write_case(1, json!("")).unwrap();
    assert_eq!(s.read("prop:Thresholds"), json!([]));
}
#[test]
fn switch_chooses_real_groups_ids_and_valid_times() {
    let mut s = editor(SWITCH, 0);
    s.edit_case(1).unwrap();
    s.reference_action("1").unwrap();
    let group = read(s.doc.node().unwrap(), 1);
    assert!(
        s.doc
            .project
            .fixtures
            .iter()
            .any(|f| f.groups.contains(&group))
    );
    s.action("option:1:prop:Mode");
    assert!(s.popup.is_some());
    assert_eq!(s.read("prop:Mode"), 0);
    s.action("switchmode:1");
    assert_eq!(s.read("prop:Cases"), json!([]));
    s.history_step(false);
    assert_eq!(read(s.doc.node().unwrap(), 1), group);
    let mut s = editor(SWITCH, 2);
    s.edit_case(0).unwrap();
    s.reference_action("2").unwrap();
    assert_eq!(read(s.doc.node().unwrap(), 0), "fixture-2");
    let mut s = editor(SWITCH, 1);
    for time in ["21:60", "24:00", "3:2", "tomorrow"] {
        assert!(s.write_case(1, json!(time)).is_err())
    }
    s.write_case(1, json!("07:05")).unwrap();
    assert_eq!(s.read("prop:Cases"), json!([null, "07:05"]));
}
#[test]
fn crossfade_preset_is_one_edit_and_evaluates_color() {
    let mut s = editor(SELECT, 0);
    s.action("insertmode:10:Combine.Select");
    assert_eq!(s.read("prop:Mode"), json!(10));
    assert_eq!(s.undo.len(), 1);
    s.history_step(false);
    s.action("option:10:prop:Mode");
    s.write("prop:Fader", json!(1.0)).unwrap();
    let mut mix = crate::engine::Mixer::new(s.doc.project.clone());
    let out = mix.frame(None, 0.);
    assert_eq!(&out.channels[..3], &[0, 0, 255]);
    assert!(!s.doc.project.output.enabled);
}

#[test]
fn fixture_switch_and_priority_evaluate_the_selected_branch() {
    let sample = |s: &Studio| {
        let mut mixer = crate::engine::Mixer::new(s.doc.project.clone());
        mixer.frame(None, 0.).channels[..3].to_vec()
    };
    let mut s = editor(SWITCH, 2);
    assert_eq!(sample(&s), [0, 0, 255]);
    s.write_case(0, json!("fixture-1")).unwrap();
    assert_eq!(sample(&s), [255, 0, 0]);
    let mut s = editor(PRIORITY, 2);
    assert_eq!(sample(&s), [255, 0, 0]);
    s.action("option:3:prop:Mode");
    assert_eq!(sample(&s), [0, 0, 255]);
    let s = editor(SELECT, 0);
    assert_eq!(s.range("prop:Value", 0.), [0., 1.]);
}

#[test]
fn unscaled_fixture_index_reaches_third_input_until_explicitly_mapped() {
    let mut s = editor(SELECT, 0);
    let mut root = s.doc.node().unwrap().clone();
    let mut color = scenic::new_node("Create.Color", 4).unwrap();
    color.properties.insert("Color".into(), json!("#00ff00"));
    root.children.push(color);
    s.doc.switch("fixture-3".into(), 0);
    s.doc.set_root(Some(root)).unwrap();
    s.doc.navigate(1);
    assert_eq!(s.range("prop:Value", 0.), [0., 2.]);
    s.drive_parameter("prop:Value", None).unwrap();
    let id = s.doc.selection;
    s.doc
        .set_root(Some(
            scenic::new_node("Create.Value.FixtureIndex", id).unwrap(),
        ))
        .unwrap();
    s.action("driverhome");
    let output = |s: &Studio| {
        let mut mix = crate::engine::Mixer::new(s.doc.project.clone());
        // A driver publishes after its owner. The first frame uses the fallback.
        assert_eq!(&mix.frame(None, 0.).channels[6..9], &[255, 0, 0]);
        mix.frame(None, 0.).channels[6..9].to_vec()
    };
    assert!(raw(s.doc.node().unwrap(), "Value"));
    assert_eq!(output(&s), [0, 255, 0]);
    s.action("inline:1:mapvalue");
    assert_eq!(output(&s), [0, 0, 255]);
    s.action("clear:Value");
    assert_eq!(output(&s), [0, 255, 0]);
}
