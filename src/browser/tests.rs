use super::*;

#[test]
fn bookmarks_stay_personal_and_ordered_across_history() {
    let mut s = Studio::new();
    let old = s.doc.bundle().unwrap();
    let rev = s.revisions();
    for cmd in ["star:Create.Value.LFO", "star:Create.Color", "favorites"] {
        s.shelf_action(cmd).unwrap()
    }
    assert_eq!(s.browser.choices, ["Create.Value.LFO", "Create.Color"]);
    s.shelf_action("favup:Create.Color").unwrap();
    let data = serde_json::to_string(&s.browser.personal).unwrap();
    s.browser.personal = serde_json::from_str(&data).unwrap();
    s.refresh_library();
    assert_eq!(s.browser.choices, ["Create.Color", "Create.Value.LFO"]);
    assert!(s.undo.is_empty());
    assert_eq!(s.doc.bundle().unwrap(), old);
    assert_eq!(rev, s.revisions());
}

#[test]
fn recent_requires_accepted_insertion_and_drops_rejected_changes() {
    let mut s = Studio::new();
    s.shelf_action("recent").unwrap();
    s.action("add:missing");
    assert!(s.browser.choices.is_empty());
    s.action("add:Create.Value.LFO");
    assert_eq!(s.browser.choices, ["Create.Value.LFO"]);
    let data = serde_json::to_string(&s.browser.personal).unwrap();
    assert!(!data.contains(&s.doc.fixture));
    assert!(data.contains("Modify.Color.Dim"));
    s.history_step(false);
    assert!(s.browser.choices.is_empty());
    s.history_step(true);
    assert_eq!(s.browser.choices, ["Create.Value.LFO"]);
    s.action("remove:one");
    assert!(s.browser.choices.is_empty());
}
#[test]
fn driver_context_can_outrank_newer_use_elsewhere() {
    let mut s = Studio::new();
    s.action("add:Create.Value.LFO");
    s.doc.navigate(1);
    s.action("add:Create.Color");
    s.shelf_action("recent").unwrap();
    assert_eq!(s.browser.choices, ["Create.Color", "Create.Value.LFO"]);
    s.doc.navigate(3);
    s.shelf_action("suggest").unwrap();
    assert_eq!(s.browser.choices, ["Create.Value.LFO", "Create.Color"]);
    s.doc.navigate(1);
    s.refresh_suggestions();
    assert_eq!(s.browser.choices[0], "Create.Color");
    s.shelf_action("clear").unwrap();
    assert!(s.browser.choices.is_empty());
}

#[test]
fn palette_is_project_metadata_and_preserves_extensions_in_bundle_and_history() {
    let mut s = Studio::new();
    let mut project = seed();
    project.authoring =
        Some(serde_json::from_value(json!({"version":1,"extensions":{"example":42}})).unwrap());
    s.doc = Doc::new(project);
    let rev = s.revisions();
    s.name_group("new:Create.Color", " Color ").unwrap();
    assert_ne!(rev, s.revisions());
    assert!(s.name_group("new:", "color").is_err());
    assert!(s.name_group("new:", " ").is_err());
    assert_eq!(s.undo.len(), 1);
    s.shelf_action("include:0:Create.Value").unwrap();
    s.shelf_action("blockup:Create.Value").unwrap();
    assert_eq!(s.browser.choices, ["Create.Value", "Create.Color"]);
    s.shelf_action("include:0:Plugin.Unavailable").unwrap();
    assert_eq!(s.browser.choices.len(), 2);
    s.name_group("rename", "Wash").unwrap();
    let b = s.doc.bundle().unwrap();
    assert_eq!(b["project"]["authoring"]["extensions"]["example"], 42);
    let d = Doc::new(serde_json::from_value(b["project"].clone()).unwrap());
    assert_eq!(
        d.palette().unwrap().groups[0].blocks,
        ["Create.Value", "Create.Color", "Plugin.Unavailable"]
    );
    assert_eq!(d.palette(), s.doc.palette());
    s.name_group("new:", "Spatial").unwrap();
    s.shelf_action("groupup:").unwrap();
    assert_eq!(s.doc.palette().unwrap().groups[0].name, "Spatial");
    s.shelf_action("confirm").unwrap();
    s.shelf_action("open:0").unwrap();
    s.shelf_action("exclude:Plugin.Unavailable").unwrap();
    s.history_step(false);
    assert_eq!(d.palette(), s.doc.palette());
    s.history_step(true);
    assert_eq!(s.doc.palette().unwrap().groups[0].blocks.len(), 2);
    s.shelf_action("confirm").unwrap();
    assert!(s.doc.palette().is_none());
    s.history_step(false);
    assert_eq!(s.doc.palette().unwrap().groups.len(), 1);
}
