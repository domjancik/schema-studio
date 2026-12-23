//! Guarded changes to the pinned engine in OUT_DIR only. Keep the source export pristine.
use std::{env, fs, path::Path};
fn patch(file: &str, changes: &[(&str, &str)]) {
    let path = format!("../headless/src/{file}");
    println!("cargo:rerun-if-changed={path}");
    let mut src = fs::read_to_string(path).unwrap().replacen("//!", "//", 1);
    for &(needle, replacement) in changes {
        let count = if needle.starts_with("performance_parameters: &self.") {
            2
        } else {
            1
        };
        assert_eq!(
            src.matches(needle).count(),
            count,
            "Review downstream change to {file} at {needle}"
        );
        src = src.replacen(needle, replacement, count);
    }
    fs::write(Path::new(&env::var_os("OUT_DIR").unwrap()).join(file), src).unwrap();
}
fn main() {
    println!("cargo:rerun-if-env-changed=STUDIO_CANDIDATE");
    patch(
        "engine.rs",
        &[
            (
                "live.result =",
                r#"for (key,node) in &staged.nodes {
            if node.progress.is_some(){ live.nodes.insert(format!("show/{key}"),node.clone()); }
        }
        live.result ="#,
            ),
            (
                "performance_parameters: crate::performance::Parameters,",
                "performance_parameters: crate::performance::Parameters, pub(crate) trims: crate::live::Trims,",
            ),
            (
                "performance_parameters: self.performance_parameters.clone(),",
                "performance_parameters: self.performance_parameters.clone(), trims:self.trims.clone(),",
            ),
            (
                "performance_parameters: BTreeMap::new(),",
                "performance_parameters: BTreeMap::new(), trims:Default::default(),",
            ),
            (
                "self.performance_gains.clone_from(&live.performance_gains);",
                "self.trims.clone_from(&live.trims); self.performance_gains.clone_from(&live.performance_gains);",
            ),
            (
                "performance_parameters: &'a crate::performance::Parameters,",
                "performance_parameters: &'a crate::performance::Parameters, trims: crate::live::Bound<'a>,",
            ),
            (
                "performance_parameters: &self.performance_parameters,",
                "performance_parameters: &self.performance_parameters, trims: crate::live::bind(&self.trims,&fixture.id,layer,&stack.root),",
            ),
            (
                "props.extend(state.driven.clone());",
                "props.extend(state.driven.clone()); if !c.prefix.contains(\"@plugin/\"){ crate::live::apply(&c.trims,n,&mut props); }",
            ),
            (
                // Apply live ranges only during evaluation. Snapshot restore shares the latch.
                "let bank = evaluate(driver, c);",
                "let bank = evaluate(driver, c); let changed = crate::live::range(&c.trims,n,key); let n = changed.as_ref().unwrap_or(n);",
            ),
            (
                "Ok(spans) => {",
                "Ok(spans) if spans.is_empty() => {}, Ok(spans) => {",
            ),
        ],
    );
    let field = r#"#[serde(default,skip_serializing_if="std::collections::BTreeMap::is_empty")]
        pub map_images: crate::map_images::Images,"#;
    patch(
        "model.rs",
        &[
            (
                "pub struct Project {",
                &format!("pub struct Project {{ {field}"),
            ),
            (
                "dmx_models: crate::output_design::default_models(),",
                "map_images: Default::default(), dmx_models: crate::output_design::default_models(),",
            ),
            (
                "self.dimming.validate()?;",
                "crate::map_images::validate(&self.map_images)?; self.dimming.validate()?;",
            ),
        ],
    );
    patch(
        "storage_formats.rs",
        &[
            (
                "pub struct Layout{",
                &format!("pub struct Layout{{ {field}"),
            ),
            (
                "project.dimming = self.dimming.clone();",
                "project.map_images=self.map_images.clone(); project.dimming = self.dimming.clone();",
            ),
        ],
    );
    patch(
        "runtime.rs",
        &[
            (
                "dimming: project.dimming,",
                "map_images: project.map_images, dimming: project.dimming,",
            ),
            (
                "project.dimming = layout.dimming;",
                "project.map_images=layout.map_images; project.dimming = layout.dimming;",
            ),
        ],
    );
}
