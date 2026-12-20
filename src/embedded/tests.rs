use super::*;
#[test]
fn all_offered_examples_evaluate_with_output_disabled() {
    let mut count = 0;
    let mut failures = vec![];
    for b in scenic::catalog().iter().filter(|b| supported(b.key)) {
        count += 1;
        let trial = example(b.key).and_then(Sandbox::new).and_then(|mut s| {
            assert!(!s.engine.publication().project.output.enabled);
            s.advance(0.05)?;
            if s.outputs.get(&1).is_none() {
                return Err("No root bank".into());
            }
            s.dispatch(Edit::Bypass)?;
            s.advance(0.05)?;
            Ok(())
        });
        if let Err(e) = trial {
            failures.push((b.key, e))
        }
    }
    println!("{count} live examples");
    assert!(failures.is_empty(), "{failures:?}");
    assert!(count >= 25);
    assert!(!supported("Create.Value.OSC"));
}
fn color(s: &Sandbox) -> u32 {
    match &s.outputs[&1].extra[0] {
        signals::Signal::Colors(_, c) => c[0],
        _ => panic!("Expected color"),
    }
}
#[test]
fn engine_tracks_sine_range_manual_value_and_color() {
    let mut s = Sandbox::new(example(DIMMER).unwrap()).unwrap();
    s.advance(0.1).unwrap();
    let a = color(&s);
    s.advance(0.22).unwrap();
    assert_ne!(a, color(&s));
    s.dispatch(Edit::Set("1:High".into(), json!(0.4))).unwrap();
    assert_eq!(s.export().root.driver_ranges["Value"], [0.1, 0.4]);
    s.dispatch(Edit::Driver(false)).unwrap();
    s.dispatch(Edit::Driver(true)).unwrap();
    assert_eq!(s.export().root.driver_ranges["Value"], [0.1, 0.4]);
    s.dispatch(Edit::Driver(false)).unwrap();
    s.dispatch(Edit::Set("1:Value".into(), json!(0.5))).unwrap();
    s.dispatch(Edit::Select(2)).unwrap();
    assert!(s.dispatch(Edit::Set("1:Value".into(), json!(0.3))).is_err());
    s.dispatch(Edit::Set("2:Color".into(), json!("#ff0000")))
        .unwrap();
    s.advance(0.).unwrap();
    assert_eq!(color(&s), 0x800000);
    s.dispatch(Edit::Select(1)).unwrap();
    assert_eq!(s.node().properties.len(), 1);
    for (value, expected) in [(0., 0), (1., 0xff0000)] {
        s.dispatch(Edit::Set("1:Value".into(), json!(value)))
            .unwrap();
        s.advance(0.).unwrap();
        assert_eq!(color(&s), expected);
    }
    s.dispatch(Edit::Set("1:Value".into(), json!(0.))).unwrap();
    s.dispatch(Edit::Bypass).unwrap();
    s.advance(0.).unwrap();
    assert_eq!(color(&s), 0xff0000);
}
fn start(s: &mut Studio, topic: &str) {
    s.frame(p(1600., 1024.));
    s.action(&format!("guide:{topic}"));
    s.frame(s.size);
    let key = s
        .canvas
        .hits
        .iter()
        .find(|h| h.key.starts_with("example:run:"))
        .expect("Try live example")
        .key
        .clone();
    s.action(&key);
    s.frame(s.size);
    assert!(s.nav.guide.host.open.is_some(), "{}", s.info);
}
#[test]
fn guide_controls_cancel_reset_insert_and_undo() {
    let mut s = Studio::new();
    let before = (
        s.doc.project.clone(),
        s.serial,
        s.undo.len(),
        s.doc.selection,
    );
    start(&mut s, DIMMER);
    s.key("delete", false);
    s.key("backspace", false);
    assert_eq!(s.doc.project, before.0);
    let key = "slider:sample:1:1:High";
    let at = s
        .canvas
        .hits
        .iter()
        .find(|h| h.key == key)
        .unwrap()
        .r
        .center();
    s.down(at, false);
    s.time += 0.05;
    s.motion(at - p(76., 0.));
    assert!(s.read("sample:1:1:High").as_f64().unwrap() < 1.);
    s.cancel();
    assert_eq!(s.read("sample:1:1:High"), json!(1.));
    s.bump(key, -1.);
    assert_eq!(s.read("sample:1:1:High"), json!(0.99));
    s.action("example:1:reset");
    assert!(s.write("sample:1:1:High", json!(0.1)).is_err());
    assert_eq!(s.read("sample:2:1:High"), json!(1.));
    s.action("example:2:select:3");
    s.write("sample:2:3:Period", json!(3.5)).unwrap();
    s.action("example:2:review");
    s.action("example:2:cancel");
    assert_eq!(
        before,
        (
            s.doc.project.clone(),
            s.serial,
            s.undo.len(),
            s.doc.selection
        )
    );
    assert!(s.example_action("2:insert").is_err());
    s.action("example:2:review");
    s.example_action("2:insert").unwrap();
    assert_eq!(s.undo.len(), before.2 + 1);
    let n = s.doc.node().unwrap();
    assert_eq!(n.behavior, DIMMER);
    assert_eq!(n.drivers["Value"].properties["Period"], json!(3.5));
    assert!(n.id > before.3);
    s.history_step(false);
    assert_eq!(s.doc.project, before.0);
}
#[test]
fn stale_target_is_rejected_and_layer_copy_is_independent() {
    let mut s = Studio::new();
    start(&mut s, "Modify.Value.MapTo");
    let old = s.doc.layers().to_vec();
    s.example_action("1:review").unwrap();
    s.serial += 1;
    assert!(s.example_action("1:layer").is_err());
    assert_eq!(old, s.doc.layers());
    s.example_action("1:review").unwrap();
    s.example_action("1:layer").unwrap();
    assert_eq!(&s.doc.layers()[..old.len()], old.as_slice());
    assert_eq!(s.doc.layer, old.len());
    assert_eq!(s.doc.node().unwrap().behavior, "Modify.Value.MapTo");
}
