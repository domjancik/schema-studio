use super::*;

fn start(s: &mut Studio) {
    s.open_placement(1, p(100., 100.), [1., 2.5, 3.], None);
}
fn choose(s: &mut Studio, k: &str) {
    s.popup = None;
    s.place_action(k).unwrap();
}
#[test]
fn new_fixtures_follow_patch_and_legacy_offsets_can_be_released() {
    let mut s = Studio::new();
    start(&mut s);
    choose(&mut s, "apply");
    let i = s.doc.fixture_index().unwrap();
    let f = &s.doc.project.fixtures[i];
    assert!(f.setup_channel.is_none());
    assert!(f.address > 1);
    let offset = usize::from(f.address - 1);
    assert_eq!(f.channel_offset(), offset);
    s.write("fixture:setup_channel", json!(0)).unwrap();
    let legacy = s.doc.project.clone();
    assert_eq!(legacy.fixtures[i].channel_offset(), 0);
    s.action("usepatchoffset");
    assert_eq!(s.doc.project.fixtures[i].channel_offset(), offset);
    assert!(s.doc.project.fixtures[i].setup_channel.is_none());
    s.action("undo");
    assert_eq!(s.doc.project, legacy);
}

#[test]
fn unpatched_fixture_evaluates_without_occupying_or_writing_slots() {
    let mut s = Studio::new();
    s.desk_action("blank").unwrap();
    s.desk_action("blank").unwrap();
    start(&mut s);
    choose(&mut s, "output:0");
    choose(&mut s, "apply");
    start(&mut s);
    choose(&mut s, "apply");
    let p = &s.doc.project;
    assert_eq!(p.fixtures.len(), 2);
    for f in &p.fixtures {
        assert_eq!(f.output, NO_OUTPUT);
        assert_eq!(p.footprint(f).unwrap(), 3);
        assert!(schema_rs::output_patch::spans(p, f).unwrap().is_empty());
        assert_eq!(crate::pixel::suggest_patch(p, f).unwrap().2, "No output");
    }
    let mut engine = EngineSession::new(p.clone()).unwrap();
    let snapshot = engine.advance(1. / 60.).unwrap().snapshot;
    assert!(snapshot.universes.is_empty() && snapshot.destination_universes.is_empty());
    assert!(snapshot.fixtures.iter().all(|f| f.result.colors.is_some()));
    let mut restored = EngineSession::decode_session(&engine.encode_session().unwrap()).unwrap();
    let saved = restored.advance(1. / 60.).unwrap();
    assert_eq!(saved.project.fixtures, p.fixtures);
    assert!(saved.snapshot.universes.is_empty() && saved.snapshot.destination_universes.is_empty());
    let before = p.clone();
    choose(&mut s, "route");
    choose(&mut s, "output:1");
    choose(&mut s, "apply");
    let after = s.doc.project.clone();
    assert_eq!(after.content, before.content);
    assert_eq!(after.fixtures[0], before.fixtures[0]);
    assert_eq!(after.fixtures[1].address, 1);
    let snap = EngineSession::new(after)
        .unwrap()
        .advance(1. / 60.)
        .unwrap()
        .snapshot;
    assert!(snap.destination_universes.is_empty());
    assert!(snap.universes[&0][..3].iter().all(|v| *v > 0));
    s.history_step(false);
    assert_eq!(s.doc.project, before);
}

#[test]
fn full_universe_cannot_silently_patch_somewhere_else() {
    let mut s = Studio::new();
    let f = &mut s.doc.project.fixtures[0];
    f.model = FixtureModel::Rgbw;
    f.pixel_positions = vec![[0.; 3]; 128];
    for f in &mut s.doc.project.fixtures[1..] {
        f.universe = 2;
    }
    let before = s.doc.project.clone();
    start(&mut s);
    assert!(s.place_action("apply").is_err());
    assert_eq!(s.doc.project, before);
    choose(&mut s, "output:0");
    choose(&mut s, "apply");
    let new = s.doc.project.fixtures.last().unwrap();
    assert_eq!(new.output, NO_OUTPUT);
    s.transport_action("route").unwrap();
    let new = s.doc.project.fixtures.last().unwrap();
    assert_eq!((new.universe, new.address), (1, 1));
    assert!(new.output.is_empty());
}

#[test]
fn first_free_is_scoped_by_controller_universe_and_footprint() {
    let mut s = Studio::new();
    s.transport_action("add").unwrap();
    s.transport_action("pack:510").unwrap();
    start(&mut s);
    choose(&mut s, "output:2");
    choose(&mut s, "model:1");
    s.write_universe(json!(7)).unwrap();
    choose(&mut s, "apply");
    let f = s.doc.project.fixtures.last_mut().unwrap();
    f.address = 509;
    let id = f.output.clone();
    start(&mut s);
    s.write_universe(json!(8)).unwrap();
    choose(&mut s, "apply");
    let f = s.doc.project.fixtures.last().unwrap();
    assert_eq!((&f.output, f.universe, f.address), (&id, 8, 3));
    start(&mut s);
    choose(&mut s, "output:1");
    choose(&mut s, "apply");
    assert_eq!(s.doc.project.fixtures.last().unwrap().address, 25);
    assert!(!s.doc.project.output.enabled);
    start(&mut s);
    assert!(s.write_universe(json!(32768)).is_err());
}

#[test]
fn snapping_uses_displayed_grid_and_rejects_distant_or_cross_pane_clicks() {
    let mut s = Studio::new();
    s.map_pan = p(21., -13.);
    s.map_scale = 10.;
    let mut c = Canvas::default();
    let r = rect(33., 4., 400., 490.);
    c.hit(r, "map", "Map");
    let mut hit = c.hits.pop().unwrap();
    let center = r.center() + s.map_pan;
    let pos = center + p(45., -71.);
    for (plane, expected) in [[4., 2.5, -8.], [4., 8., 0.], [0., 8., 4.]]
        .into_iter()
        .enumerate()
    {
        s.desk.plane = plane;
        assert_eq!(s.snapped(r, pos), (center + p(40., -80.), expected));
    }
    s.map_tap(&hit, pos, 0., false);
    s.map_tap(&hit, pos + p(50., 0.), 0.1, false);
    s.map_tap(&hit, pos, 0.2, false);
    hit.pane = 2;
    s.map_tap(&hit, pos, 0.3, false);
    s.map_tap(&hit, pos, 0.9, false);
    assert!(s.popup.is_none());
    s.map_tap(&hit, pos, 1., false);
    assert!(s.popup.is_some());
    let before = s.doc.project.clone();
    s.key("escape", false);
    assert!(s.popup.is_none());
    assert_eq!(s.doc.project, before);
}
