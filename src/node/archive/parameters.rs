use super::*;
use schema_rs::performance::ParameterTarget;

impl Connection {
    fn parameter_node(&self, target: &ParameterTarget) -> Option<&Node> {
        self.latest
            .as_ref()?
            .project
            .content
            .get(&target.fixture)?
            .get(target.layer)?
            .as_ref()?
            .root
            .find(target.node)
            .filter(|n| n.behavior == target.behavior)
    }
    pub(crate) fn parameter_value(&self, id: &str) -> Value {
        let Ok(t) = serde_json::from_str::<ParameterTarget>(id) else {
            return Value::Null;
        };
        if let Some(cmd) = self.archive.queued.get(id) {
            return cmd["value"].clone();
        }
        if let Some(item) = self.archive.performance["parameters"]
            .as_array()
            .and_then(|list| list.iter().find(|v| v["target"] == json!(t)))
        {
            return item["value"].clone();
        }
        self.parameter_node(&t)
            .map_or(Value::Null, |n| crate::input::prop(n, &t.key))
    }
    pub(crate) fn param_range(&self, id: &str, x: f64) -> [f64; 2] {
        serde_json::from_str::<ParameterTarget>(id).map_or([0., 1.], |t| {
            Studio::property_range(&t.behavior, &format!("prop:{}", t.key), x)
        })
    }
    pub(crate) fn queue_parameter(&mut self, id: &str, v: Value) -> Result<(), String> {
        let target: ParameterTarget = serde_json::from_str(id).map_err(|_| "Invalid parameter")?;
        if !self.ready()
            || self.previewing()
            || !self.archive.armed
            || self.archive.page != "perform"
            || !self.archive.parameters
            || !v.is_number()
            || self.parameter_node(&target).is_none()
            || self.archive.performance["revision"] != self.archive.revision()?
        {
            return Err("Refresh performance and arm live controls".into());
        }
        self.archive.queued.insert(id.to_owned(),json!({"action":"set_parameter","expected_revision":self.archive.revision()?,"target":target,"value":v}));
        Ok(())
    }
}
impl Studio {
    pub(super) fn live_parameters(
        &self,
        c: &mut Canvas,
        w: f32,
        row: &mut impl FnMut(f32) -> Box2,
    ) {
        let n = &self.node;
        let a = &n.archive;
        let mut count = 0;
        if let Some(block) = self.doc.node().filter(|_| n.checkout.is_some()) {
            let mut t = ParameterTarget {
                fixture: self.doc.fixture.clone(),
                layer: self.doc.layer,
                node: block.id,
                behavior: block.behavior.clone(),
                key: String::new(),
            };
            if let Some(source) = n.parameter_node(&t) {
                c.section(
                    row(27.),
                    "sliders-horizontal",
                    "Selected Block",
                    &format!("L{} · #{}", t.layer + 1, t.node),
                );
                c.caption(
                    row(22.),
                    &format!("{} · {}", t.fixture, t.behavior),
                    12.,
                    WHITE,
                );
                if let Ok(props) = scenic::defaults(&source.behavior) {
                    for (key, value) in props {
                        if !value.is_number() {
                            continue;
                        }
                        t.key = key.clone();
                        let id = json!(t).to_string();
                        let title = if source.drivers.contains_key(&key) {
                            format!("{key} · driven")
                        } else {
                            key
                        };
                        if a.armed {
                            self.value_row(
                                c,
                                row(55.),
                                &format!("nodeparam:{id}"),
                                &title,
                                n.parameter_value(&id),
                            )
                        } else {
                            c.caption(row(23.), &title, 12., DIM)
                        }
                        count += 1
                    }
                }
            }
        }
        if count == 0 {
            c.caption(row(26.), "Edit node · select a numeric Block", 12., DIM)
        }
        c.section(row(28.), "activity", "Held on node", "");
        for item in a.performance["parameters"].as_array().into_iter().flatten() {
            let Ok(t) = serde_json::from_value::<ParameterTarget>(item["target"].clone()) else {
                continue;
            };
            let id = item["target"].to_string();
            let heading = format!("{} · L{} · #{} · {}", t.fixture, t.layer + 1, t.node, t.key);
            let q = row(25.);
            c.caption(q.part(0., 0., w - 80., q.h), &heading, 12., WHITE);
            c.right(
                q,
                &format!("{:.3}", item["value"].as_f64().unwrap_or(0.)),
                12.,
                MINT,
            );
            if item["releasing"] == true {
                c.caption(row(25.), "Releasing…", 12., DIM);
                continue;
            }
            let driven = n
                .parameter_node(&t)
                .is_none_or(|p| p.drivers.contains_key(&t.key));
            let q = row(37.);
            let width = (w - 10.) / 3.;
            c.btn(
                q.part(0., 0., width, 32.),
                format!("node:vault:paramrelease:{id}"),
                "Release",
                false,
            );
            if !driven {
                c.btn(
                    q.part(width + 5., 0., width, 32.),
                    format!("node:vault:paramcapture:{id}"),
                    "Capture",
                    false,
                );
                c.btn(
                    q.part(2. * width + 10., 0., width, 32.),
                    format!("node:vault:parampromote:{id}"),
                    "Commit…",
                    false,
                );
            } else {
                c.right(q, "Driver preserved", 12., GOLD)
            }
        }
    }
}
