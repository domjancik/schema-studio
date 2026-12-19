//! Embedded Map plane graphics. Authoring metadata only, with no external paths.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

pub type Images = BTreeMap<String, Graphic>;
pub const MAX_ENCODED: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graphic {
    pub name: String,
    /// Self-contained PNG or JPEG, standard base64.
    pub data: Arc<str>,
    /// Centre in the plane's two world axes, in metres.
    pub center: [f64; 2],
    pub width_m: f64,
    pub opacity: f64,
    pub visible: bool,
}
pub fn validate(images: &Images) -> Result<(), String> {
    for (plane, g) in images {
        if !matches!(plane.as_str(), "top" | "front" | "side")
            || g.name.is_empty()
            || g.name.len() > 255
            || g.name
                .chars()
                .any(|c| c.is_control() || c == '/' || c == '\\')
            || g.data.len() > MAX_ENCODED
            || g.data.len() % 4 != 0
            || !(g.data.starts_with("iVBORw0KGgo") || g.data.starts_with("/9j/"))
            || !g.center.iter().all(|x| x.abs() <= 100_000.)
            || !(0.01..=100_000.).contains(&g.width_m)
            || !(0.0..=1.0).contains(&g.opacity)
        {
            return Err(format!("Invalid Map image or alignment for {plane}"));
        }
    }
    Ok(())
}
