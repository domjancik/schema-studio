use crate::*;

pub const MIN_H: f32 = 113.;
pub fn room(r: Box2) -> bool {
    r.h >= MIN_H && r.w >= 274.
}

fn columns(width: f32, len: usize) -> usize {
    if len <= 1 || width < 274. {
        1
    } else if width >= 456. && len >= 3 {
        3
    } else {
        2
    }
}
pub fn row_count(n: &Node, width: f32) -> usize {
    let mut props = scenic::defaults(&n.behavior).unwrap_or_default();
    props.extend(n.properties.clone());
    let len = props.keys().filter(|k| !n.drivers.contains_key(*k)).count();
    n.drivers.len() + len.div_ceil(columns(width, len))
}
pub fn needs_float(n: &Node, r: Box2, enabled: bool) -> bool {
    let capacity = if enabled && room(r) {
        1 + ((r.h - MIN_H) / 35.) as usize
    } else {
        0
    };
    row_count(n, r.w) > capacity
}
impl Studio {
    // Resolve the property route on activation, never on hover.
    pub fn inline_action(&mut self, key: &str) -> Result<String, String> {
        let (id, action) = key
            .strip_prefix("inline:")
            .and_then(|k| k.split_once(':'))
            .ok_or("Missing control")?;
        let id = id.parse::<u64>().map_err(|_| "Invalid Block")?;
        if self.visible_root().and_then(|r| r.find(id)).is_none() {
            return Err("Block no longer visible".into());
        }
        if self.doc.selection != id {
            self.select_visible(id);
            self.publish(false);
        }
        Ok(action.into())
    }

    pub fn inline_rows(&self, c: &mut Canvas, r: Box2, n: &Node, tint: u32) {
        self.parameter_rows(c, r, n, tint, 1 + ((r.h - MIN_H) / 35.) as usize, 0)
    }
    pub fn parameter_rows(
        &self,
        c: &mut Canvas,
        r: Box2,
        n: &Node,
        tint: u32,
        rows: usize,
        offset: usize,
    ) {
        let mut props = scenic::defaults(&n.behavior).unwrap_or_default();
        props.extend(n.properties.clone());
        let spec = scenic::catalog().iter().find(|b| b.key == n.behavior);
        let row = |i: usize| r.part(12., 51. + i as f32 * 35., r.w - 24., 29.);
        let mut used = 0;
        for k in n.drivers.keys().skip(offset).take(rows) {
            let b = row(used);
            if drivers::color_driver(n, k) {
                c.action(
                    b,
                    format!("owner:{}:{k}", n.id),
                    "cable",
                    &format!("{k} · {}", self.driven_label(n, k)),
                    LILAC,
                );
                used += 1;
                continue;
            }
            let w = (b.w * 0.245).clamp(50., 130.);
            let name = b.part(0., 0., w, b.h);
            let live = self.driven_label(n, k);
            c.icon(name.at() + p(0., 1.), "cable", 12., LILAC);
            c.caption(name.part(14., 0., w - 14., 13.), k, 10.8, WHITE);
            c.parameter(name.part(0., 13., w - 4., 16.), &live, 12., MINT, true);
            c.hit(
                name,
                format!("owner:{}:{k}", n.id),
                format!("Open {k} driver · Live {live}"),
            );
            let (range, _) = self.displayed_range(c.scope, n, k);
            let expose = self.doc.fixture != DIR;
            let space = b.w - w - if expose { 30. } else { 0. };
            let width = (space * 0.31).clamp(38., 92.);
            let track = space - 2. * width - 8.;
            if track >= 28. {
                self.range_bar(c, b.part(w + width + 4., 0., track, b.h), n, k, true)
            }
            if expose {
                self.look_button(
                    c,
                    b.part(b.w - 27., 0., 27., b.h),
                    n,
                    &format!("range:{k}"),
                    true,
                )
            }
            for (j, (op, label)) in [("min", "From"), ("max", "To")].into_iter().enumerate() {
                self.cell(
                    c,
                    b.part(w + (space - width) * j as f32, 0., width, b.h),
                    n,
                    label,
                    &format!("slider:{op}:{k}"),
                    &json!(range[j]),
                    if j == 0 { LILAC } else { WHITE },
                );
            }
            used += 1;
        }
        if used == rows {
            return;
        }
        let mut fields: Vec<_> = props
            .iter()
            .filter(|(k, _)| !n.drivers.contains_key(*k))
            .collect();
        fields.sort_by_key(|(k, _)| match k.as_str() {
            "Type" | "Minimum" | "Axis" => 0,
            "Period" | "Maximum" => 1,
            _ => 2,
        });
        let columns = columns(r.w, fields.len());
        let skip = offset.saturating_sub(n.drivers.len()) * columns;
        for (i, (k, v)) in fields
            .into_iter()
            .skip(skip)
            .take(columns * (rows - used))
            .enumerate()
        {
            let b = row(used + i / columns);
            let w = (b.w + 6.) / columns as f32;
            let mut q = b.part((i % columns) as f32 * w, 0., w - 6., b.h);
            if crate::drivers::eligible(n, k, v) {
                let key = if self
                    .field
                    .as_ref()
                    .is_some_and(|f| f.key == format!("prop:{k}"))
                    && c.scope == self.active
                    && self.doc.selection == n.id
                    && self.focus.starts_with("inline:")
                    && !crate::phone::compact(self.size)
                    && !(self.display.touch && self.touch_input)
                {
                    "fielddrive".into()
                } else {
                    format!("inline:{}:drive:{k}", n.id)
                };
                c.driver_button(q.part(q.w - 27., 0., 27., q.h), key, k, false);
                q.w -= 29.;
            }
            if let Some(label) = references::label(&self.doc.project, n, k, v) {
                self.cell(c, q, n, k, &format!("refs:prop:{k}"), &json!(label), tint);
                continue;
            }
            if n.behavior == crate::layers::ABOVE && k == "Layer" {
                let label = self
                    .doc
                    .layer_choice(v.as_f64().unwrap_or_default() as usize);
                self.cell(c, q, n, "Source", "enum:Layer", &json!(label), tint);
                continue;
            }
            let options = spec
                .and_then(|b| b.info.get("options"))
                .and_then(|o| o.get(k))
                .and_then(Value::as_array);
            if self.doc.fixture != DIR
                && options.is_none()
                && (v.is_number()
                    || v.is_boolean()
                    || v.as_str().is_some_and(|s| s.starts_with('#')))
            {
                self.look_button(
                    c,
                    q.part(q.w - 27., 0., 27., q.h),
                    n,
                    &format!("prop:{k}"),
                    true,
                );
                q.w -= 29.;
            }
            let (action, value) = if let Some(opts) = options {
                (
                    format!("enum:{k}"),
                    opts.get(v.as_u64().unwrap_or(0) as usize).unwrap_or(v),
                )
            } else {
                let kind = if v.is_number() {
                    "slider"
                } else if v.is_boolean() {
                    "switch"
                } else {
                    "field"
                };
                (format!("{kind}:prop:{k}"), v)
            };
            self.cell(c, q, n, k, &action, value, tint);
        }
    }

    fn cell(
        &self,
        c: &mut Canvas,
        b: Box2,
        n: &Node,
        name: &str,
        action: &str,
        v: &Value,
        tone: u32,
    ) {
        let full = format!("inline:{}:{action}", n.id);
        let active = self
            .drag
            .as_ref()
            .filter(|d| c.scope == self.active && self.focus == full && d.moved);
        let field = self
            .field
            .as_ref()
            .filter(|f| f.color.is_none() && c.scope == self.active && self.focus == full);
        let color = if field.is_some() || active.is_some() {
            MINT
        } else {
            tone
        };
        let val = active.map(|d| d.change).or_else(|| v.as_f64());
        let txt = if let Some(f) = field {
            f.text.clone()
        } else if let Some(x) = val {
            crate::block::compact_number(x)
        } else if let Some(s) = v.as_str() {
            s.into()
        } else if let Some(flag) = v.as_bool() {
            if flag { "On".into() } else { "Off".into() }
        } else {
            "Edit".into()
        };
        c.outline(
            b,
            6.,
            if b.has(c.at) { 0x1b2535 } else { 0x141b29 },
            if b.has(c.at) || field.is_some() {
                color
            } else {
                0x384154
            },
        );
        c.clip(b.inset(1.));
        let opt = action.starts_with("enum:") || action.starts_with("refs:");
        let right = if opt { 20. } else { 7. };
        let numeric = val.is_some() && field.is_none() && !opt;
        let text_width = if numeric {
            readout::width("-99.999", 12.5, true)
        } else {
            crate::panel_kit::width(&txt, 12.5)
        };
        let mut width = (text_width + 2.).clamp(12., b.w.max(26.) * 0.52);
        let endpoint = action.starts_with("slider:min:") || action.starts_with("slider:max:");
        if endpoint && b.w < 76. {
            width = (b.w - right - 3.).max(1.);
        }
        if numeric && name == "Period" {
            // Reserve a fixed label column, even when the value changes sign.
            width = width.min((b.w - right - 51.).max(42.));
        }
        let x = b.w - right - width;
        if field.is_none() && (!endpoint || b.w >= 76.) {
            let label = if numeric && x - 10. < panel_kit::width(name, 11.7) + 1. {
                match name {
                    "Minimum" => "Min",
                    "Maximum" => "Max",
                    _ => name,
                }
            } else {
                name
            };
            c.caption(b.part(7., 0., x - 10., b.h - 1.), label, 11.7, DIM);
        }
        if opt {
            c.icon(p(b.end().x - 18., b.y + 8.), "chevron-down", 13., color)
        }
        if txt.starts_with('#') && field.is_none() {
            c.dot(b.at() + p(x - 12., 14.), 6., col(&txt))
        }
        if let Some(f) = field {
            f.editor
                .draw(c, b.part(5., 2., b.w - 10., b.h - 4.), &txt, 12.5, "");
        } else if numeric {
            c.parameter(b.part(x, 0., width, b.h - 1.), &txt, 12.5, color, true);
        } else {
            let cap = if text_width <= width {
                txt.chars().count()
            } else {
                ((b.w - x - right) / 7.3 + 0.1).max(3.) as usize
            };
            c.bold(b.at() + p(x, 6.), short(&txt, cap), 12.5, color);
        }
        if !endpoint && let (Some(key), Some(x)) = (action.strip_prefix("slider:"), val) {
            let [lo, hi] = active
                .map(|d| d.bounds)
                .unwrap_or_else(|| Self::property_range(&n.behavior, key, x));
            let a = b.at() + p(5., b.h - 3.);
            c.line(
                a,
                a + p(
                    (b.w - 10.) * ((x - lo) / (hi - lo)).clamp(0., 1.) as f32,
                    0.,
                ),
                2.,
                color,
            );
        }
        c.pop();
        if endpoint && b.has(c.at) {
            c.port_hint = Some(format!(
                "{name}  ·  {txt}    /    Drag or click for exact entry"
            ))
        }
        c.hit(b, full, format!("{} {name} {txt}", title(&n.behavior)));
    }
}
