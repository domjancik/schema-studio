//! The same property projection as Inspector, expanded into thumb-sized steps.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Number,
    Integer,
    Choice,
    Hue,
    Swatch,
    Channel,
    Toggle,
    Text,
    Reference,
    Case,
}
pub(crate) struct Parameter {
    pub key: String,
    pub name: String,
    pub property: String,
    pub kind: Kind,
}
impl Parameter {
    pub fn numeric(&self) -> bool {
        matches!(
            self.kind,
            Kind::Number | Kind::Integer | Kind::Choice | Kind::Hue | Kind::Channel
        )
    }
    pub fn display(&self, s: &Studio) -> String {
        let v = s.read(&self.key);
        let Some(n) = s.doc.node() else {
            return String::new();
        };
        match self.kind {
            Kind::Choice => s.choice_name(&self.property, v.as_f64().unwrap_or_default() as usize),
            Kind::Toggle => {
                if v == true {
                    "On".into()
                } else {
                    "Off".into()
                }
            }
            Kind::Reference => {
                references::label(&s.doc.project, n, &self.property, &v).unwrap_or_default()
            }
            Kind::Case => {
                select_block::label(&s.doc.project, n, self.key[7..].parse().unwrap_or_default())
            }
            Kind::Hue => format!("{}°", v),
            _ => {
                if let Some(num) = v.as_f64() {
                    block::compact_number(num)
                } else {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                }
            }
        }
    }
}
impl Studio {
    pub(crate) fn parameters_for_dial(&self, hand: bool) -> Vec<Parameter> {
        let Some(n) = self.doc.node() else {
            return vec![];
        };
        let meta = scenic::catalog().iter().find(|s| s.key == n.behavior);
        let mut fields = Vec::new();
        for (k, v) in select_block::parameters(n) {
            let mut push = |key: String, name: String, kind: Kind| {
                fields.push(Parameter {
                    key,
                    name,
                    property: k.clone(),
                    kind,
                })
            };
            let key = format!("prop:{k}");
            if let Some(i) = select_block::slot(n, &k, &v) {
                if hand {
                    push(format!("caseat:{i}"), k.clone(), Kind::Case)
                }
                continue;
            }
            if references::label(&self.doc.project, n, &k, &v).is_some() {
                if hand {
                    push(key, k.clone(), Kind::Reference)
                }
            } else if meta
                .and_then(|m| m.info.get("options")?.get(&k)?.as_array())
                .is_some_and(|a| !a.is_empty())
            {
                if hand {
                    push(format!("choice:{k}"), k.clone(), Kind::Choice)
                }
            } else if let Some(rgb) = v
                .as_str()
                .filter(|text| color_picker::is_color(&key, text))
                .and_then(|text| color_input::parse(text).ok())
            {
                if hand {
                    // A neutral has no hue. Use the picker to set saturation and brightness.
                    if color_input::to_hsv(rgb)[1] == 0. {
                        push(key, k.clone(), Kind::Swatch)
                    } else {
                        push(format!("rgb:Hue:{k}"), format!("{k} · Hue"), Kind::Hue)
                    }
                }
                for channel in ["Red", "Green", "Blue"] {
                    push(
                        format!("rgb:{channel}:{k}"),
                        format!("{k} · {channel}"),
                        Kind::Channel,
                    )
                }
            } else if v.is_number() {
                let integer = meta.is_some_and(|m| {
                    m.info
                        .get("parameter_types")
                        .and_then(|types| types.get(&k))
                        .and_then(Value::as_str)
                        == Some("Int32")
                });
                push(
                    key,
                    k.clone(),
                    if integer { Kind::Integer } else { Kind::Number },
                )
            } else if hand {
                if let Some(vec) = v
                    .as_array()
                    .filter(|a| !a.is_empty() && a.iter().all(Value::is_number))
                {
                    for i in 0..vec.len() {
                        let axis = if vec.len() <= 4 {
                            ["X", "Y", "Z", "W"][i].into()
                        } else {
                            (i + 1).to_string()
                        };
                        push(
                            format!("component:{i}:{key}"),
                            format!("{k} · {axis}"),
                            Kind::Number,
                        );
                    }
                } else {
                    push(
                        key,
                        k.clone(),
                        if v.is_boolean() {
                            Kind::Toggle
                        } else {
                            Kind::Text
                        },
                    )
                }
            }
            if n.drivers.contains_key(&k)
                && !drivers::grouped(n, &k)
                && (v.is_number() || hand)
                && !select_block::raw(n, &k)
            {
                push(format!("min:{k}"), format!("{k} · From"), Kind::Number);
                push(format!("max:{k}"), format!("{k} · To"), Kind::Number);
            }
            if hand {
                for child in drivers::components(n, &k)
                    .filter(|key| n.drivers.contains_key(*key) && !select_block::raw(n, key))
                {
                    for (prefix, label) in [("min", "From"), ("max", "To")] {
                        fields.push(Parameter {
                            key: format!("{prefix}:{child}"),
                            name: format!("{child} · {label}"),
                            property: child.into(),
                            kind: Kind::Number,
                        });
                    }
                }
            }
        }
        fields
    }
    pub(crate) fn hand_fields(&self) -> &[Parameter] {
        &self.dial.fields
    }
    pub(crate) fn hand_field(&self) -> Option<&Parameter> {
        if !self.dial.hand {
            return None;
        }
        self.dial.fields.iter().find(|p| p.key == self.dial.key)
    }
    pub(crate) fn choose_parameter(&mut self, key: &str) -> Result<(), String> {
        if !self.dial.hand || !self.dial.fields.iter().any(|p| p.key == key) {
            return Err("Parameter unavailable".into());
        }
        self.dial.key = key.into();
        self.focus.clear();
        Ok(())
    }
    pub(crate) fn choice_options(&self, property: &str) -> &'static [Value] {
        self.doc
            .node()
            .and_then(|n| scenic::catalog().iter().find(|s| s.key == n.behavior))
            .and_then(|m| m.info.get("options")?.get(property)?.as_array())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub(crate) fn choice_name(&self, property: &str, i: usize) -> String {
        if property == "Layer" && self.doc.node().is_some_and(|n| n.behavior == layers::ABOVE) {
            self.doc.layer_choice(i)
        } else {
            self.choice_options(property)
                .get(i)
                .and_then(Value::as_str)
                .unwrap_or("Choose")
                .into()
        }
    }
    pub(super) fn wheel_scale(&self, key: &str, bounds: [f64; 2]) -> Scale {
        let mut s = scale(key, bounds);
        if key.starts_with("choice:")
            || self
                .hand_field()
                .is_some_and(|p| p.key == key && p.kind == Kind::Integer)
        {
            s.quantum = 1.;
        }
        s
    }
    pub(super) fn adjust_field(
        &mut self,
        dir: Option<ui_core::precision::Direction>,
    ) -> Result<bool, String> {
        let Some(p) = self.hand_field() else {
            return Ok(false);
        };
        let key = p.key.clone();
        match (p.kind, dir) {
            (Kind::Choice, Some(dir)) => {
                let index = self.read(&key).as_f64().unwrap_or_default() as usize;
                if let Some(next) = step(index, self.choice_options(&p.property).len(), dir, true) {
                    self.write(&key, json!(next))?
                }
            }
            (Kind::Choice, None) => self.open_reference("dial-options")?,
            (Kind::Toggle, _) => self.action(&format!("switch:{key}")),
            (Kind::Reference, _) => self.open_reference(&key)?,
            (Kind::Case, _) => self.action(&key),
            (Kind::Text | Kind::Swatch, _) => self.action(&format!("field:{key}")),
            (Kind::Hue, None) => self.action("dial:color"),
            _ => return Ok(false),
        }
        Ok(true)
    }
}
