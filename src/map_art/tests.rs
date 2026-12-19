use super::*;
use schema_rs::migrations::Kind;

fn sample() -> Loaded {
    let mut out = Cursor::new(vec![]);
    let img = image::RgbaImage::from_pixel(100, 60, image::Rgba([85, 88, 133, 197]));
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    prepare("plan.png".into(), out.into_inner())
}
#[test]
fn map_images_survive_engine_project_layout_session_and_bundle_storage() {
    let mut s = Studio::new();
    assert!(json!(s.doc.project).get("map_images").is_none());
    for i in 0..3 {
        s.apply_graphic(i, s.serial, sample()).unwrap();
        s.desk.plane = i;
        s.art_value("width", json!(i + 8)).unwrap();
        s.art_value("y", json!(i as f64 - 1.)).unwrap();
    }
    let project = &s.doc.project;
    let job = Job {
        project: Some(project.clone()),
        ..Default::default()
    }
    .for_evaluation();
    let mut evaluated = job.project.unwrap();
    assert!(evaluated.map_images.is_empty());
    evaluated.name = "Worker adoption".into();
    let mut client = Studio::new();
    client.doc.project = project.clone();
    client.ingest(Readout {
        revision: client.serial,
        sync: client.synced + 1,
        resolved: Some(evaluated),
        ..Default::default()
    });
    assert_eq!(client.doc.project.name, "Worker adoption");
    assert_eq!(client.doc.project.map_images, project.map_images);
    let session = EngineSession::new(project.clone()).unwrap();
    let raw = session
        .storage_snapshot(Kind::Project, None, vec![], None)
        .unwrap();
    let copy: Project = serde_json::from_str(&raw).unwrap();
    assert_eq!(copy.map_images, project.map_images);
    let raw = session
        .storage_snapshot(Kind::Layout, None, vec![], None)
        .unwrap();
    let mut other = EngineSession::new(seed()).unwrap();
    other.compose_project(Some(raw), None, None).unwrap();
    assert_eq!(other.publication().project.map_images, project.map_images);
    let restored = EngineSession::decode_session(&session.encode_session().unwrap()).unwrap();
    assert_eq!(
        restored.publication().project.map_images,
        project.map_images
    );
    let mut imported = Studio::new();
    imported.write("bundle", s.doc.bundle().unwrap()).unwrap();
    assert_eq!(imported.doc.project.map_images, project.map_images);
    assert_eq!(imported.doc.project.content, project.content);
    assert!(!imported.doc.project.output.enabled);
    let mut bad = json!(project);
    bad["map_images"]["top"]["data"] = json!("iVBORw0KGgoAAA==");
    assert!(imported.write("project", bad).is_err());
    assert_eq!(imported.doc.project.map_images, project.map_images);
}
#[test]
fn stale_cancelled_and_invalid_map_loads_leave_the_previous_graphic_alone() {
    let mut s = Studio::new();
    s.apply_graphic(0, s.serial, sample()).unwrap();
    let before = s.doc.project.clone();
    let n = s.undo.len();
    assert!(s.apply_graphic(1, s.serial - 1, sample()).is_err());
    assert!(
        s.apply_graphic(0, s.serial, prepare("bad.png".into(), vec![0; 10]))
            .is_err()
    );
    s.apply_graphic(0, s.serial, Ok(None)).unwrap();
    assert!(s.art_value("opacity", json!(101)).is_err());
    assert!(s.art_value("width", json!(-2)).is_err());
    assert_eq!(s.doc.project, before);
    assert_eq!(s.undo.len(), n);
    s.move_image(p(32., -64.), 400.).unwrap();
    assert_eq!(s.plane_image().unwrap().center, [1., -2.]);
    s.desk.plane = 1;
    s.apply_graphic(1, s.serial, sample()).unwrap();
    s.move_image(p(32., -64.), 400.).unwrap();
    assert_eq!(s.plane_image().unwrap().center, [1., 2.]);
    s.image_action("clear").unwrap();
    assert!(s.plane_image().is_none());
    s.history_step(false);
    assert_eq!(s.plane_image().unwrap().center, [1., 2.]);
}
#[test]
fn image_loading_preserves_alpha_and_bounds_large_artwork() {
    let mut out = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2500, 250, image::Rgba([1, 2, 3, 128]))
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    let (_, stored) = prepare("long.png".into(), out.into_inner())
        .unwrap()
        .unwrap();
    assert!(stored.len() <= MAX_ENCODED);
    let reduced = decode(&STANDARD.decode(stored.as_bytes()).unwrap(), true)
        .unwrap()
        .into_rgba8();
    assert_eq!(reduced.width(), 2048);
    assert_eq!(reduced.get_pixel(2, 2)[3], 128);
}
