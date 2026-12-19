use super::*;
#[test]
fn projection_with_pan_zoom_and_reversed_corners() {
    let mut s = Studio::new();
    let view = rect(57., 96., 650., 460.);
    s.map_pan = p(29., 18.);
    s.map_scale = 42.;
    s.map_tool("rect").unwrap();
    for plane in 0..3 {
        s.desk.plane = plane;
        let origin = view.center() + s.map_pan;
        let q = origin + 42. * [p(-3.525, 1.65), p(-3.525, -2.1), p(1.65, -2.1)][plane];
        let source = s.doc.project.clone();
        let n = if plane == 2 { 4 } else { 1 };
        let expected = s.doc.project.fixtures[..n]
            .iter()
            .map(|f| f.id.clone())
            .collect();
        s.start_sweep(view, q + P::splat(10.));
        s.finish_sweep(q - P::splat(10.), false);
        assert_eq!(s.group, expected);
        assert_eq!(s.doc.project, source);
        assert!(s.undo.is_empty());
    }
}
#[test]
fn concave_lasso_cancels_and_paint_handles_sparse_events() {
    let mut s = Studio::new();
    let view = rect(0., 0., 500., 500.);
    s.map_tool("paint").unwrap();
    s.start_sweep(view, p(110., 303.));
    s.finish_sweep(p(390., 303.), false);
    assert_eq!(s.group.len(), 4);
    let original = s.group.clone();
    let path = [
        p(111., 175.),
        p(390., 175.),
        p(390., 226.),
        p(160., 226.),
        p(160., 325.),
        p(111., 325.),
    ];
    s.map_tool("lasso").unwrap();
    for reverse in [false, true] {
        let mut points = path;
        if reverse {
            points.reverse()
        }
        s.start_sweep(view, points[0]);
        for q in &points[1..] {
            s.map_selection.sample(*q, &s.group)
        }
        let preview = s.map_selection.preview(&s.group);
        assert_eq!(preview.len(), 5);
        assert!(preview.contains(&s.doc.project.fixtures[0].id));
        assert!(!preview.contains(&s.doc.project.fixtures[1].id));
        s.abort_drag();
        assert_eq!(s.group, original);
        assert_eq!(s.map_selection.preview(&s.group), &original);
    }
}
