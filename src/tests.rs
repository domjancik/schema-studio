use crate::*;

#[test]
fn conflict_recovery_plans_the_entire_span_and_never_commits() {
    let mut s = Studio::new();
    for cmd in ["blank", "blank"] {
        s.desk_action(cmd).unwrap();
    }
    s.desk.settings["Address"] = json!(10);
    s.desk_action("patch").unwrap();
    let original = s.doc.project.clone();
    let undo = s.undo.len();
    s.desk.settings["Count"] = json!(1);
    s.desk.settings["Address"] = json!(12);
    let plan = s.patch_preview().unwrap();
    assert_eq!(plan.conflicts.len(), 2);
    assert_eq!(plan.next, Some((0, 19)));
    assert!(s.desk_action("patch").is_err());
    s.desk_action("nextpatch").unwrap();
    assert_eq!(s.patch_plan().unwrap()[0].address, 19);
    assert_eq!(s.doc.project, original);
    assert_eq!(s.undo.len(), undo);
    s.doc.project.fixtures[0].address = 509;
    s.desk.settings["Address"] = json!(508);
    assert_eq!(s.patch_preview().unwrap().next, Some((1, 1)));
}

#[test]
fn custom_stack_color_release_preserves_motion_and_guards_unrelated_edits() {
    let mut s = Studio::new();
    let old = s.doc.project.clone();
    s.desk_write("Color", json!("#ffb347")).unwrap();
    assert_eq!(s.desk_read("Color"), json!("#ffb347"));
    let a = &s.doc.fixture;
    assert_eq!(
        s.doc.stack().unwrap().root.drivers,
        old.content[a][0].as_ref().unwrap().root.drivers
    );
    s.desk_action("release").unwrap();
    assert_eq!(s.doc.project, old);
    s.desk_write("Color", json!("#ffb347")).unwrap();
    s.doc.layers_mut()[0].as_mut().unwrap().root.bypassed = true;
    assert!(s.desk_action("release").is_err());
    assert!(s.doc.stack().unwrap().root.bypassed);
}

#[test]
fn mixed_custom_color_requires_support_on_every_target() {
    let mut s = Studio::new();
    s.desk_action("all").unwrap();
    let id = s.doc.project.fixtures[1].id.clone();
    s.doc.project.content.get_mut(&id).unwrap()[0]
        .as_mut()
        .unwrap()
        .enabled = false;
    let old = s.doc.project.clone();
    assert!(s.desk_write("Color", json!("#ffb347")).is_err());
    assert_eq!(s.doc.project, old);
    assert!(s.doc.show.manual.is_empty());
}

#[test]
fn fitting_on_resize_respects_manual_camera_and_keeps_fixtures_visible() {
    let mut s = Studio::new();
    s.stage_bounds(rect(0., 0., 375., 174.));
    for h in [174., 710.] {
        s.stage_bounds(rect(0., 0., 375., h));
        let m = s.camera.frame(s.view()).1;
        for j in 0..s.visible_count() {
            let q = geometry::project(m, s.position(j), s.view()).unwrap();
            assert!(q.y > 43. && s.stage.inset(14.).has(q));
        }
    }
    s.camera.distance *= 0.5;
    let manual = s.camera;
    s.stage_bounds(rect(0., 0., 400., 180.));
    assert!(s.camera == manual);
}

#[test]
fn pixel_stage_uses_existing_view_and_restores_layout() {
    let mut s = Studio::new();
    s.action("led");
    let items = s.layout.items.clone();
    let before = s.doc.project.clone();
    s.pixel_action("stage").unwrap();
    assert_eq!(s.layout.maximized, Some(3));
    s.toggle_panel(Some(3)).unwrap();
    assert_eq!(s.layout.items, items);
    assert_eq!(s.doc.project, before);
}
#[test]
fn neighboring_slots_remain_distinct_during_drag() {
    let ports = ports::Ports::get("Combine.Multiply");
    let area = rect(0., 0., 800., 500.);
    for unit in [38., 120., 245.] {
        let targets = [0, 1].map(|i| {
            let owner = i + 1;
            let body = rect(400. + (i as f32 - 1.) * unit, 180., unit, unit * 0.4);
            Target::on(
                3,
                area,
                body,
                unit,
                400.,
                Slot {
                    owner,
                    index: 1 - i as usize,
                    wrap: false,
                },
                ports,
                false,
            )
            .unwrap()
        });
        for (t, other) in [(&targets[0], &targets[1]), (&targets[1], &targets[0])] {
            assert_eq!(
                drops::pick(&targets, Some(other), t.mark)
                    .unwrap()
                    .address(),
                t.address()
            );
        }
    }
}
#[test]
fn magnetic_release_respects_pane_edges() {
    let area = rect(10., 10., 300., 160.);
    let target = Target::on(
        1,
        area,
        rect(50., 80., 200., 88.),
        200.,
        150.,
        Slot {
            owner: 1,
            index: 0,
            wrap: true,
        },
        ports::Ports::get("Combine.Multiply"),
        false,
    )
    .unwrap();
    let all = std::slice::from_ref(&target);
    let close = p(target.zone.x - 4., target.mark.y);
    assert!(drops::pick(all, None, close).is_none());
    assert!(drops::pick(all, Some(&target), close).is_some());
    assert!(drops::pick(all, Some(&target), p(150., 171.)).is_none());
}

fn branch() -> Doc {
    let mut d = Doc::new(seed());
    d.route.push((1, "Value".into()));
    d.selection = 5;
    d
}
#[test]
fn nested_move_and_reorder() {
    let mut d = branch();
    d.move_to(
        5,
        false,
        Slot {
            owner: 8,
            index: 0,
            wrap: false,
        },
    )
    .unwrap();
    d.validate().unwrap();
    assert_eq!(
        d.root()
            .unwrap()
            .find(8)
            .unwrap()
            .children
            .iter()
            .map(|x| x.id)
            .collect::<Vec<_>>(),
        [5, 3]
    );
    assert!(d.node().unwrap().find(6).is_some());
    d.move_to(
        5,
        false,
        Slot {
            owner: 8,
            index: 2,
            wrap: false,
        },
    )
    .unwrap();
    assert_eq!(d.root().unwrap().find(8).unwrap().children[1].id, 5);
    assert!(
        d.move_to(
            5,
            false,
            Slot {
                owner: 6,
                index: 0,
                wrap: false
            }
        )
        .is_err()
    );
    d.move_to(
        5,
        true,
        Slot {
            owner: 3,
            index: 0,
            wrap: true,
        },
    )
    .unwrap();
    assert_eq!(d.node().unwrap().children[0].id, 3);
    assert!(d.root().unwrap().find(6).is_some());
    d.validate().unwrap();
}
#[test]
fn persistent_pin() {
    let mut d = branch();
    let b = Pin {
        fixture: d.fixture.clone(),
        layer: 0,
        id: 5,
        key: "Minimum".into(),
        behavior: d.node().unwrap().behavior.clone(),
    };
    d.switch("fixture-2".into(), 0);
    b.write(&mut d, json!(0.76)).unwrap();
    assert_eq!(prop(b.target(&d).unwrap(), "Minimum"), json!(0.76));
    d.validate().unwrap();
}
#[test]
fn matches_engine() {
    let mut m = Mixer::new(seed());
    let mut e = schema_rs::engine::Engine::new(seed()).unwrap();
    for _ in 0..60 {
        let r = m.frame(None, 0.);
        e.tick(1. / 60.);
        let a = e.current_snapshot();
        assert_eq!(
            r.channels,
            a.universes
                .values()
                .next()
                .unwrap()
                .iter()
                .take(512)
                .copied()
                .collect::<Vec<_>>()
        )
    }
}
#[test]
fn drivers_reserve_grid_space_and_follow_folds() {
    use crate::drivers::{GUTTER, Grid, LINK};
    let mut d = branch();
    d.navigate(3);
    for (key, id) in [("Minimum", 9), ("Maximum", 10)] {
        let osc = scenic::new_node("Create.Value.LFO", id).unwrap();
        d.selected().unwrap().drivers.insert(key.into(), osc);
    }
    let root = d.visible_root(true).unwrap();
    let measure = |fold, inline| Grid::new(root, &fold, inline).span(root);
    let regular = measure(BTreeSet::new(), false);
    assert_eq!((regular.w, regular.h), (1., 2.));
    let all = measure(BTreeSet::new(), true);
    assert!((all.w - (5. + 3. * GUTTER)).abs() < 0.001);
    assert!((all.h - (5. + 2. * LINK)).abs() < 0.001);
    let collapsed = measure(BTreeSet::from([8]), true);
    assert!((collapsed.w - (3. + GUTTER)).abs() < 0.001);
    assert_eq!(measure(BTreeSet::from([3]), true).w, all.w);
}

#[test]
fn inline_drivers_keep_routes_separate_and_preserve_view() {
    let mut s = Studio::new();
    s.doc = branch();
    let original = s.doc.project.clone();
    s.zoom = 1.4;
    s.pan = p(4., 7.);
    s.action("drivers");
    assert_eq!(s.visible_root().unwrap().id, 1);
    assert_eq!(s.doc.selection, 5);
    s.action("block:7");
    assert!(s.doc.route.is_empty());
    let slot = Slot {
        owner: 8,
        index: 0,
        wrap: false,
    };
    assert!(
        s.edit("Invalid", |d| d.connect(true, None, 7, false, slot))
            .is_err()
    );
    assert_eq!(s.doc.project, original);
    assert!(s.undo.is_empty());
    s.edit("Move", |d| d.connect(true, None, 5, false, slot))
        .unwrap();
    assert_eq!(s.doc.route, [(1, "Value".to_string())]);
    s.action("drivers");
    assert_eq!(s.visible_root().unwrap().id, 2);
    assert_eq!((s.zoom, s.pan), (1.4, p(4., 7.)));
    s.action("undo");
    assert_eq!(s.doc.project, original);
    assert_eq!(s.doc.selection, 7);
}

#[test]
fn panel_kit_preserves_fixture_identity_and_bank_selection() {
    let mut s = Studio::new();
    let mut c = Canvas::default();
    s.rig.channels = vec![0; 512];
    s.rig.channels[32] = 127;
    let r = rect(0., 0., 218., 470.);
    c.clip(r);
    s.panel(&mut c, 1, r, "Fixtures");
    for fixture in &s.doc.project.fixtures {
        assert!(
            c.ops
                .iter()
                .any(|shape| matches!(shape,Shape::Text(_,t,..) if t==&fixture.name))
        );
    }
    s.action("channelbank:5:1");
    for (id, range) in [(5, "CH 033–064"), (6, "CH 001–032")] {
        let mut c = Canvas::default();
        c.clip(r);
        s.panel(&mut c, id, r, "Output");
        assert!(
            c.ops
                .iter()
                .any(|shape| matches!(shape,Shape::Text(_,t,..) if t==range))
        );
    }
    assert!(s.undo.is_empty());
}
#[test]
fn inactive_layer_and_pin_shortcuts_preserve_identity() {
    let mut s = Studio::new();
    s.doc.layers_mut()[1] = s.doc.layers()[0].clone();
    let original = s.doc.project.clone();
    let route = s.doc.route.clone();
    s.action("enable:1");
    assert_eq!(s.doc.layer, 0);
    assert_eq!(s.doc.route, route);
    assert!(s.doc.layers()[0].as_ref().unwrap().enabled);
    assert!(!s.doc.layers()[1].as_ref().unwrap().enabled);
    s.action("undo");
    let id = s.layout.next;
    s.action("pin:Minimum");
    s.action("fixturepick:fixture-2");
    s.action(&format!("preset:mid:bind:{id}"));
    assert_eq!(s.read(&format!("bind:{id}")), json!(0.5));
    s.action(&format!("pinhome:{id}"));
    assert_eq!(s.doc.selection, 3);
    assert_eq!(s.doc.route, route);
    s.action("undo");
    assert_eq!(s.doc.project, original);
}
#[test]
fn controller_pad_events_are_accepted_by_capture_engine() {
    let mut mixer = Mixer::new(seed());
    for level in [0, 25, 50, 75, 100] {
        let job = Job {
            ops: vec![json!({"type":"controller","index":0,"value":level as f64/100.})],
            ..Default::default()
        };
        assert_eq!(mixer.frame(Some(job), 0.).message, "");
    }
}
fn replacement(owner: u64) -> Target {
    let body = rect(8., 20., 228., 90.);
    Target::over(
        1,
        rect(0., 0., 500., 350.),
        body,
        owner,
        ports::Ports::get("Combine.Multiply"),
    )
    .unwrap()
}
#[test]
fn replacement_preserves_input_order_and_driver_ranges() {
    let mut d = branch();
    d.navigate(3);
    let min = d.node().unwrap().properties["Minimum"].clone();
    let n = d.selected().unwrap();
    n.drivers.insert(
        "Minimum".into(),
        scenic::new_node("Create.Value.LFO", 9).unwrap(),
    );
    n.driver_ranges.insert("Minimum".into(), [0.1, 0.8]);
    let before = d.project.clone();
    let mut s = Studio::new();
    s.doc = d;
    s.edit("Replace", |doc| {
        replacement(3).apply(doc, true, None, 5, false)
    })
    .unwrap();
    let result = s.doc.node().unwrap();
    assert_eq!(result.id, 5);
    assert_eq!(
        result.children.iter().map(|n| n.id).collect::<Vec<_>>(),
        [6, 4]
    );
    assert_eq!(result.drivers["Minimum"].id, 9);
    assert_eq!(result.driver_ranges["Minimum"], [0.1, 0.8]);
    assert_ne!(result.properties["Minimum"], min);
    s.action("undo");
    assert_eq!(s.doc.project, before);
    assert!(
        s.edit("Blocked", |doc| replacement(3).apply(
            doc,
            true,
            Some("Create.Value.LFO"),
            0,
            false
        ))
        .is_err()
    );
    assert_eq!(s.doc.project, before);
    assert!(s.undo.is_empty());
}
#[test]
fn center_replacement_releases_at_both_seams() {
    let center = replacement(3);
    let body = rect(8., 20., 228., 90.);
    let target = move |wrap| {
        Target::on(
            1,
            center.area,
            body,
            body.w,
            body.center().x,
            Slot {
                owner: 3,
                index: 0,
                wrap,
            },
            center.receiver.unwrap(),
            !wrap,
        )
        .unwrap()
    };
    let targets = [target(false), center, target(true)];
    for i in [0, 2] {
        let seam = &targets[i];
        assert!(
            drops::pick(&targets, Some(seam), body.center())
                .unwrap()
                .replace
        );
        assert_eq!(
            drops::pick(&targets, Some(&targets[1]), seam.connection)
                .unwrap()
                .address(),
            seam.address()
        );
    }
}
#[test]
fn navigate_driver() {
    let mut d = branch();
    d.navigate(6);
    assert_eq!(d.route, [(1, "Value".to_owned())]);
    assert_eq!(d.node().unwrap().id, 6)
}
#[test]
fn bundle_round_trip() {
    let d = branch();
    let b: schema_rs::bundle::Bundle = serde_json::from_value(d.bundle().unwrap()).unwrap();
    let mix =
        bridge::bundled(d.project.clone(), Some(&serde_json::to_string(&b).unwrap())).unwrap();
    assert_eq!(mix.publication().project, d.project)
}
#[test]
fn workspace_splits() {
    let mut layout = Layout::default();
    layout.place(5, Some((4, 0)), Box2::default());
    layout.check().unwrap();
    let saved = serde_json::to_string(&layout).unwrap();
    let mut other: Layout = serde_json::from_str(&saved).unwrap();
    assert_eq!(other.tiles(p(1100., 700.)).panes.len(), 6);
    other.items.remove(&5);
    assert!(other.check().is_err());
}
#[test]
fn channel_test_is_temporary() {
    let mut m = Mixer::new(seed());
    let mut job = Job::default();
    job.ops
        .push(json!({"type":"channel_test","owner":"atelier","universe":0,"channels":{"1":233}}));
    let r = m.frame(Some(job), 0.);
    assert_eq!(r.message, "");
    assert!(r.lease.contains("233"));
    assert_eq!(r.channels[0], 233);
    let mut release = Job::default();
    release
        .ops
        .push(json!({"type":"channel_test","owner":"atelier","universe":0,"channels":{}}));
    assert_eq!(m.frame(Some(release), 0.).lease, "Inactive");
}
#[test]
fn live_scrub() {
    let d = branch();
    let n = d.node().unwrap();
    let mut m = Mixer::new(d.project.clone());
    let mut job = Job::default();
    job.scrub = Some((
        Pin {
            fixture: d.fixture.clone(),
            layer: 0,
            id: n.id,
            key: "Minimum".into(),
            behavior: n.behavior.clone(),
        },
        0.21,
    ));
    let r = m.frame(Some(job), 0.);
    assert_eq!(r.message, "");
}
#[test]
fn inline_threshold_and_ranges() {
    assert!(!crate::inline::room(rect(0., 0., 266., 130.)));
    assert!(!crate::inline::room(rect(0., 0., 350., 104.)));
    assert!(crate::inline::room(rect(0., 0., 310., 120.)));
    let mut s = Studio::new();
    s.doc = Doc::new(seed());
    let orig = s.doc.project.clone();
    s.action("inline:1:slider:min:Value");
    assert_eq!(s.field.as_ref().unwrap().key, "min:Value");
    for key in ["0", ".", "2", "enter"] {
        s.key(key, false);
    }
    assert_eq!(s.doc.node().unwrap().driver_ranges["Value"], [0.2, 0.91]);
    s.action("undo");
    assert_eq!(s.doc.project, orig);
    s.doc = branch();
    s.action("inline:3:slider:prop:Minimum");
    assert_eq!(s.doc.selection, 3);
    s.key("escape", false);
    assert_eq!(s.doc.project, orig);
}

#[test]
fn range_gestures_match_the_readout_and_typing_keeps_precision() {
    assert_eq!(block::snap_number(0.6200001540859749), 0.62);
    assert_eq!(block::snap_number(-0.126876), -0.127);
    assert_eq!(block::snap_number(-0.00001).to_string(), "0");
    let mut s = Studio::new();
    s.doc = Doc::new(seed());
    assert!(s.range_endpoint("prop:Minimum"));
    assert!(s.range_endpoint("sample:1:1:High"));
    assert!(!s.range_endpoint("prop:Period"));
    s.write("min:Value", json!(0.1)).unwrap();
    s.bump("slider:min:Value", -1.);
    assert_eq!(s.read("min:Value"), json!(0.09));
    s.action("inline:1:slider:min:Value");
    s.field.as_mut().unwrap().text = "0.12345678".into();
    s.key("enter", false);
    assert_eq!(s.read("min:Value"), json!(0.12345678));
    s.bump("slider:min:Value", 1.);
    assert!((s.read("min:Value").as_f64().unwrap() - 0.13345678).abs() < 1e-14);
}

#[test]
fn pending_range_matches_only_the_active_driver_and_view() {
    let mut s = Studio::new();
    s.doc = Doc::new(seed());
    s.action("inline:1:slider:min:Value");
    let owner = s.doc.node().unwrap().clone();
    for key in ["0", ".", "2", "3", "7"] {
        s.key(key, false);
    }
    assert_eq!(
        s.displayed_range(0, &owner, "Value"),
        ([0.237, 0.91], Some(0))
    );
    assert_eq!(s.displayed_range(4, &owner, "Value"), ([0.04, 0.91], None));
    assert_eq!(s.displayed_range(0, &owner, "Other"), ([0., 1.], None));
    for text in ["-", "NaN", "1e999"] {
        s.field.as_mut().unwrap().text = text.into();
        assert_eq!(s.displayed_range(0, &owner, "Value"), ([0.04, 0.91], None));
    }
    s.key("escape", false);
    assert_eq!(s.doc.node().unwrap().driver_ranges["Value"], [0.04, 0.91]);
    assert!(s.undo.is_empty());
}
