use super::*;

#[test]
fn value_to_color_reports_and_lights_every_pixel() {
    let mut p = seed();
    let fixture = p.fixtures.last_mut().unwrap();
    fixture.pixel_positions = vec![[0.; 3], [0.1, 0., 0.], [0.2, 0., 0.]];
    let id = fixture.id.clone();
    let start = fixture.address as usize - 1;
    let mut root = scenic::new_node("Convert.Value.ToColor", 1).unwrap();
    let mut source = scenic::new_node("Create.Value", 2).unwrap();
    source.properties.insert("Value".into(), json!(0.4));
    root.children.push(source);
    p.content.get_mut(&id).unwrap()[0].as_mut().unwrap().root = root;
    let mut mix = Mixer::new(p);
    let job = Job {
        watch: Some(DebugFocus { fixture: id, layer: 0, node: 1 }),
        ..Default::default()
    };
    let read = mix.frame(Some(job), 0.);
    assert_eq!(read.message, "");
    let signal = &read.outputs["0/1"];
    assert_eq!(signal.value, Some(0.4));
    assert!(matches!(&signal.extra[0], crate::signals::Signal::Colors(3, colors)
        if colors == &[0x666666; 3]));
    assert_eq!(&read.channels[start..start + 9], &[102; 9]);
}

#[test]
fn sample_switch_freezes_the_last_color_and_resumes_the_running_input() {
    let mut p = seed();
    let mut root = scenic::new_node("Modify.SampleAndHold", 1).unwrap();
    root.children
        .push(scenic::new_node("Create.Color", 2).unwrap());
    root.children[0]
        .properties
        .insert("Color".into(), json!("#ff0000"));
    p.content.get_mut("fixture-1").unwrap()[0]
        .as_mut()
        .unwrap()
        .root = root;
    let mut mix = Mixer::new(p.clone());
    let mut s = Studio::new();
    s.doc = Doc::new(p);
    s.doc.navigate(1);
    let frame = |s: &Studio, m: &mut Mixer| {
        let read = m.frame(
            Some(Job {
                project: Some(s.doc.playback_project()),
                watch: s.doc.watch(),
                serial: s.serial,
                ..Default::default()
            }),
            0.,
        );
        assert_eq!(read.message, "");
        read.channels[..3].to_vec()
    };
    let set_color = |s: &mut Studio, hex: &str| {
        s.doc.navigate(2);
        s.write("prop:Color", json!(hex)).unwrap();
        s.doc.navigate(1);
    };
    assert_eq!(frame(&s, &mut mix), [255, 0, 0]);
    set_color(&mut s, "#00ff00");
    assert_eq!(frame(&s, &mut mix), [255, 0, 0]);
    s.action("switch:prop:Sample");
    assert_eq!(frame(&s, &mut mix), [0, 255, 0]);
    s.action("switch:prop:Sample");
    assert_eq!(frame(&s, &mut mix), [0, 255, 0]);
    set_color(&mut s, "#0000ff");
    assert_eq!(frame(&s, &mut mix), [0, 255, 0]);
    s.action("switch:prop:Sample");
    assert_eq!(frame(&s, &mut mix), [0, 0, 255]);
}

fn fade() -> Node {
    let mut root = scenic::new_node("Transition.Fade", 1).unwrap();
    root.properties.insert("Duration".into(), json!(0.1));
    for (id, color) in [(2, "#ff0000"), (3, "#00ff00")] {
        let mut n = scenic::new_node("Create.Color", id).unwrap();
        n.properties.insert("Color".into(), json!(color));
        root.children.push(n);
    }
    root
}
fn scene() -> Project {
    let mut p = seed();
    for f in p.fixtures.iter().take(3) {
        p.content.get_mut(&f.id).unwrap()[0].as_mut().unwrap().root = fade();
    }
    p
}
#[test]
fn session_resolves_unmanaged_fades_once_even_without_ui_frames() {
    let doc = scene();
    let mut mix = Mixer::new(doc.clone());
    let mut s = Studio::new();
    s.doc = Doc::new(doc);
    let history = mix.session.history()["entries"].clone();
    let count = s.undo.len();
    let id = s.doc.fixture.clone();
    let before = mix.frame(None, 0.).samples[0];
    let mut adoption_frames = 0;
    for _ in 0..16 {
        mix.frame(None, 0.);
        if mix.read.evaluated_revision.unwrap() != mix.read.snapshot_revision {
            adoption_frames += 1;
            assert_eq!(mix.read.evaluated_revision, Some(0));
            assert!(mix.read.resolved.is_some());
        }
    }
    assert_eq!(adoption_frames, 1);
    assert_eq!(
        mix.read.evaluated_revision,
        Some(mix.read.snapshot_revision)
    );
    assert!(before.x > before.y && mix.read.samples[0].y > mix.read.samples[0].x);
    for f in mix.live.fixtures.iter().take(3) {
        assert_eq!(mix.live.content[&f.id][0].as_ref().unwrap().root.id, 3)
    }
    assert_eq!(mix.live, mix.session.publication().project);
    assert_eq!(mix.session.history()["entries"], history);
    assert_eq!(s.doc.root().unwrap().id, 1);
    let delayed: Readout =
        serde_json::from_str(&serde_json::to_string(&mix.read).unwrap()).unwrap();
    s.ingest(delayed.clone());
    s.ingest(delayed);
    assert_eq!(s.doc.fixture, id);
    assert_eq!(s.doc.root().unwrap().id, 3);
    assert_eq!(s.doc.selection, 3);
    assert_eq!(s.undo.len(), count);
    assert_eq!(s.synced, 1);
    let tick = mix.read.tick;
    let next = mix.frame(
        Some(Job {
            ack: s.synced,
            serial: s.serial,
            ..Default::default()
        }),
        0.,
    );
    assert!(next.resolved.is_none());
    assert_eq!(next.tick, tick + 1);
    assert!(next.fades.is_empty());
}

#[test]
fn delayed_publish_cannot_reset_a_newer_edit() {
    let mut s = Studio::new();
    let original = scene();
    s.doc = Doc::new(original.clone());
    let mut mix = Mixer::new(original.clone());
    for _ in 0..16 {
        mix.frame(None, 0.);
    }
    let old = mix.read.clone();
    s.edit("Move", |d| {
        d.project.fixtures[0].position[0] = 9.;
        Ok(())
    })
    .unwrap();
    s.ingest(old);
    assert_eq!(s.doc.project.fixtures[0].position[0], 9.);
    assert_eq!(s.synced, 0);
    let updated = mix
        .frame(
            Some(Job {
                project: Some(s.doc.project.clone()),
                serial: s.serial,
                ..Default::default()
            }),
            0.,
        )
        .clone();
    assert!(updated.message.is_empty());
    s.ingest(updated);
    assert_eq!(s.doc.project.fixtures[0].position[0], 9.);
    assert_eq!(s.doc.root().unwrap().id, 3);
    assert_eq!(s.undo.len(), 1);
}

#[test]
fn assignments_are_resolved_by_the_session_not_only_ticked() {
    let mut p = seed();
    let mut stack = p.content["fixture-1"][0].as_ref().unwrap().clone();
    stack.name = "New assignment".into();
    stack.root = fade().children.remove(1);
    let mut owner = scenic::new_node("Assign.Fixture", 1).unwrap();
    owner.properties.extend(
        json!({"Enabled":true,"Fixture":"fixture-1","Stack":"green","Duration":0.0})
            .as_object()
            .unwrap()
            .clone(),
    );
    p.director[0] = Some(Stack {
        name: "Assign".into(),
        root: owner,
        enabled: true,
    });
    let mut mix = Mixer::new(p);
    let r = mix.frame(
        Some(Job {
            ops: vec![json!({"type":"stack","name":"green","stack":stack})],
            ..Default::default()
        }),
        0.,
    );
    assert_eq!(r.message, "");
    assert_eq!(
        r.resolved.as_ref().unwrap().content["fixture-1"][0].as_ref(),
        Some(&stack)
    );
    let after = mix.frame(None, 0.);
    assert!(after.samples[0].y > after.samples[0].x);
    assert_eq!(after.sync, 1);
}

#[test]
fn session_batch_keeps_unrelated_fade_clock_and_authored_driver_bases() {
    let project = scene();
    let mut mix = Mixer::new(project.clone());
    for _ in 0..4 {
        mix.frame(None, 0.);
    }
    let mut next = project.clone();
    next.fixtures[1].dimmer = 0.5;
    next.content.get_mut("fixture-4").unwrap()[1] =
        Some(next.content["fixture-4"][0].clone().unwrap());
    let cmd = changes::plan(&project, &next).unwrap();
    assert!(matches!(cmd, Command::Batch { .. }));
    let r = mix.frame(
        Some(Job {
            project: Some(next.clone()),
            ..Default::default()
        }),
        0.,
    );
    assert_eq!(r.message, "");
    assert!(r.fades["fixture-1/0/1"] > 0.5);
    assert_eq!(mix.session.publication().project, next);
    assert_eq!(
        mix.session.history()["entries"].as_array().unwrap().len(),
        1 // the evaluation worker owns no authored undo
    );
    assert!(
        mix.session
            .command(Command::Blackout { enabled: true }, Some(0))
            .is_err()
    );
    assert!(!mix.session.publication().snapshot.blackout);
}

#[test]
fn field_edit_during_adoption_keeps_the_edited_destination_only() {
    let mut draft = scene();
    let mut mix = Mixer::new(draft.clone());
    for _ in 0..16 {
        mix.frame(None, 0.);
    }
    let root = &mut draft.content.get_mut("fixture-1").unwrap()[0]
        .as_mut()
        .unwrap()
        .root;
    root.children[1]
        .properties
        .insert("Color".into(), json!("#0022ff"));
    let expected = root.children[1].clone();
    let r = mix.frame(
        Some(Job {
            project: Some(draft),
            serial: 1,
            ..Default::default()
        }),
        0.,
    );
    assert_eq!(r.message, "");
    assert!(r.fades.is_empty());
    assert_eq!(
        r.resolved.as_ref().unwrap().content["fixture-1"][0]
            .as_ref()
            .unwrap()
            .root,
        expected
    );
}

#[test]
fn same_named_recalls_between_frames_both_reach_the_live_session() {
    let p = seed();
    let mut mix = Mixer::new(p.clone());
    let mut draft = EngineSession::new(p.clone()).unwrap();
    let mut jobs = vec![];
    let mut revision = 0;
    for (index, color) in ["#ff0000", "#00ff00"].into_iter().enumerate() {
        let mut root = scenic::new_node("Create.Color", 1).unwrap();
        root.properties.insert("Color".into(), json!(color));
        let entries = p
            .fixtures
            .iter()
            .take(3)
            .map(|f| schema_rs::model::ContentEntry {
                fixture: f.id.clone(),
                layer: 0,
                stack: Some(Stack {
                    name: "Same".into(),
                    enabled: true,
                    root: root.clone(),
                }),
            })
            .collect();
        let intent = Command::FadeContent {
            entries,
            duration: 0.25,
        };
        revision = draft.command(intent.clone(), Some(revision)).unwrap();
        jobs.push(Job {
            intent: Some(intent),
            serial: index as u64 + 1,
            project: Some(draft.publication().project),
            ..Default::default()
        });
    }
    jobs.push(Job {
        serial: 2,
        ..Default::default()
    });
    let wire = serde_json::to_string(&jobs).unwrap();
    assert_eq!(wire.matches("fade_content").count(), 2);
    let last = mix.drain(serde_json::from_str::<Vec<Job>>(&wire).unwrap());
    let r = mix.frame(last, 0.);
    assert_eq!(r.message, "");
    assert_eq!(r.snapshot_revision, 2);
    assert!(r.resolved.is_none());
    assert_eq!(mix.live, draft.publication().project);
    let root = &mix.live.content["fixture-1"][0].as_ref().unwrap().root;
    assert_eq!(root.children[0].behavior, "Transition.Fade");
    assert_eq!(root.children[0].children[1].properties["Color"], "#ff0000");
    let expected = root.children[1].clone();
    for _ in 0..24 {
        mix.frame(None, 0.);
    }
    assert_eq!(
        mix.session.history()["entries"].as_array().unwrap().len(),
        1 // transient playback never adds project history
    );
    for f in mix.live.fixtures.iter().take(3) {
        assert_eq!(mix.live.content[&f.id][0].as_ref().unwrap().root, expected);
    }
}
