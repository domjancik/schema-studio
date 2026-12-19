use crate::*;
#[test]
fn sample_is_isolated_and_revision_bound() {
    let mut s = Studio::new();
    s.desk_action("capture").unwrap();
    s.desk_action("color:ffb347").unwrap();
    let before = serde_json::to_string(&s.doc).unwrap();
    let depth = s.undo.len();
    s.desk_action("previewcue:0").unwrap();
    let sample = s
        .desk
        .sample
        .as_ref()
        .unwrap()
        .get(s.serial, &0)
        .unwrap()
        .as_ref()
        .unwrap();
    assert!(sample.contains_key(&s.doc.fixture));
    assert_eq!(before, serde_json::to_string(&s.doc).unwrap());
    assert_eq!(depth, s.undo.len());
    s.desk_action("release").unwrap();
    assert!(s.desk.sample.as_ref().unwrap().get(s.serial, &0).is_none());
}
#[test]
fn slot_status_checks_content_and_recovery() {
    let mut s = Studio::new();
    s.revisions.slots[s.slot_name - 1] = s.revisions().1;
    assert!(s.save_status().1);
    s.desk_action("capture").unwrap();
    assert!(!s.save_status().1);
    s.revisions.recovered = Some((s.slot_name, s.serial));
    assert!(s.save_status().0.contains("Recovered"));
    s.action("undo");
    assert!(s.save_status().1);
}
#[test]
fn navigate_and_keep() {
    let mut s = Studio::new();
    s.frame(p(1400., 850.));
    let open = |s: &mut Studio| {
        let q = s
            .canvas
            .hits
            .iter()
            .find(|h| h.key == "open:Fixture setup")
            .unwrap()
            .r
            .center();
        s.down(q, false);
        s.up(q);
        s.frame(s.size)
    };
    open(&mut s);
    assert!(s.nav.windows.transient.contains_key(&7));
    assert!(!s.persistent_layout().items.contains_key(&7));
    open(&mut s);
    assert_eq!(s.layout.floats.len(), 1);
    s.key("escape", false);
    assert!(s.layout.floats.is_empty());
    s.frame(s.size);
    open(&mut s);
    s.action("keep:8");
    assert!(s.persistent_layout().items.contains_key(&8));
    s.key("escape", false);
    assert_eq!(s.layout.floats.len(), 1);
    s.action("fixturepick:fixture-2");
    s.action("nav:back");
    assert_eq!(s.doc.fixture, "fixture-1");
    s.action("nav:forward");
    assert_eq!(s.doc.fixture, "fixture-2");
    assert_eq!(s.undo.len(), 0);
}
#[test]
fn conflict_import_and_disconnect() {
    let mut s = Studio::new();
    let old = s.doc.project.clone();
    let mut p = old.clone();
    p.name = "Repatched".into();
    p.fixtures[1].address = 2;
    p.fixtures[2].address = 3;
    s.write("project", json!(p)).unwrap();
    assert_eq!(old, s.doc.project);
    s.invoke("menu:repatch:apply");
    assert_eq!(s.undo.len(), 1);
    assert_eq!(s.doc.project.fixtures[0].address, 1);
    assert_eq!(s.doc.project.fixtures[3].address, 10);
    s.doc.project.validate().unwrap();
    s.history_step(false);
    s.action("fixturemodel:rgbw");
    s.invoke("menu:repatch:off");
    assert_eq!(s.doc.project.fixtures[0].output, map_add::NO_OUTPUT);
    s.history_step(false);
    assert_eq!(old, s.doc.project);
}
