use crate::*;

pub const MIN_H: f32 = 113.;
pub fn room(r: Box2) -> bool {
    r.h >= MIN_H && r.w >= 274.
}

// Reserve room for the value and trailing actions before choosing the grid.
// Loading a longer property name must also change Quick Edit's scroll extent.
fn columns<'a>(width: f32, keys: impl Iterator<Item = &'a String>) -> usize {
    let mut count = 0usize;
    let mut min = 144f32;
    for key in keys {
        count += 1;
        let label = match key.as_str() {
            "Maximum" => "Max",
            "Minimum" => "Min",
            "Source Min" => "In min",
            "Source Max" => "In max",
            other => other,
        };
        // 58 for actions, 17 for insets, 40 for a compact numeric readout.
        // Short names can still share a row at the standard 346 px width.
        let advance = panel_kit::width(label, 11.7);
        if advance > 46. {
            min = min.max(119. + advance);
        }
    }
    (((width - 18.) / (min + 6.)).floor() as usize).clamp(1, count.clamp(1, 3))
}
// A mapping owns a heading and a rail. Use the same row units for the
// inline capacity, scroll window, and the mapping shortcut on a driver link.
fn driver_rows(n: &Node, k: &str) -> usize {
    if drivers::grouped(n, k) { 1 } else { 2 }
}
// A mode change can hide a running driver. Keep the mode switch above the range
// rows even when only the first row fits inside the Block.
fn leading_mode(n: &Node) -> bool {
    select_block::modes(&n.behavior).is_some()
        && n.behavior != schema_rs::recipes::BOUNDS
        && !n.drivers.contains_key("Mode")
        && select_block::drivers(n).next().is_some()
}
pub fn mapping_row(n: &Node, key: &str) -> usize {
    usize::from(leading_mode(n))
        + select_block::drivers(n)
            .take_while(|k| k.as_str() != key)
            .map(|k| driver_rows(n, k))
            .sum::<usize>()
}
pub fn has_range(n: &Node) -> bool {
    select_block::drivers(n).any(|k| driver_rows(n, k) == 2)
}
pub fn row_count(n: &Node, width: f32) -> usize {
    let props = select_block::parameters(n);
    let keys = props
        .iter()
        .map(|(k, _)| k)
        .filter(|k| !n.drivers.contains_key(*k) && !(k.as_str() == "Mode" && leading_mode(n)));
    let cols = columns(width, keys.clone());
    usize::from(leading_mode(n))
        + select_block::drivers(n)
            .map(|k| driver_rows(n, k))
            .sum::<usize>()
        + keys.count().div_ceil(cols)
}
fn capacity(n: &Node, r: Box2) -> usize {
    if !room(r) {
        return 0;
    }
    if has_range(n) || r.h >= 136. {
        ((r.h - 76.) / 30.) as usize
    } else {
        1 + ((r.h - MIN_H) / 35.) as usize
    }
}
pub fn fits_first(n: &Node, r: Box2) -> bool {
    capacity(n, r)
        >= if leading_mode(n) {
            1
        } else {
            select_block::drivers(n)
                .next()
                .map_or(1, |k| driver_rows(n, k))
        }
}
pub fn needs_float(n: &Node, r: Box2, enabled: bool) -> bool {
    row_count(n, r.w) > if enabled { capacity(n, r) } else { 0 }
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
        self.parameter_rows(c, r, n, tint, capacity(n, r), 0, false)
    }
    pub fn parameter_rows(
        &self,
        c: &mut Canvas,
        r: Box2,
        n: &Node,
        tint: u32,
        rows: usize,
        offset: usize,
        floating: bool,
    ) {
        let mut props = select_block::parameters(n);
        let spec = scenic::catalog().iter().find(|b| b.key == n.behavior);
        let (start, step, h) = if !floating && (has_range(n) || r.h >= 136.) {
            (45., 30., 26.)
        } else {
            (51., 35., 29.)
        };
        let row = |i: usize| r.part(12., start + (i as f32 - offset as f32) * step, r.w - 24., h);
        let mut used = 0;
        let end = offset + rows;
        if leading_mode(n) && props.first().is_some_and(|(k, _)| k == "Mode") {
            let (_, v) = props.remove(0);
            if offset == 0 && end > 0 {
                let label = select_block::modes(&n.behavior)
                    .and_then(|m| m.get(v.as_u64()? as usize))
                    .unwrap_or(&v);
                self.cell(c, row(0), n, "Mode", "enum:Mode", label, tint);
            }
            used = 1;
        }
        for k in select_block::drivers(n) {
            let first = used;
            used += driver_rows(n, k);
            if first >= end || (!floating && used > end) {
                return;
            }
            if used <= offset {
                continue;
            }
            let b = row(first);
            if drivers::grouped(n, k) {
                c.action(
                    b,
                    format!("owner:{}:{k}", n.id),
                    "cable",
                    &format!("{k} · {}", self.driven_label(n, k)),
                    LILAC,
                );
            } else {
                self.mapping_header(c, b, n, k, true);
                self.mapping_strip(c, row(first + 1), n, k, true);
            }
        }
        if used >= end {
            return;
        }
        let mut fields: Vec<_> = props
            .iter()
            .map(|(k, v)| (k, v))
            .filter(|(k, _)| !n.drivers.contains_key(*k))
            .collect();
        fields.sort_by_key(|(k, _)| match k.as_str() {
            "Mode" | "Motion" => 0,
            "Type" | "Minimum" | "Axis" => 1,
            "Period" | "Maximum" => 2,
            _ => 3,
        });
        let columns = columns(r.w, fields.iter().map(|(k, _)| *k));
        let skip = offset.saturating_sub(used) * columns;
        let first = used.max(offset);
        for (i, (k, v)) in fields
            .into_iter()
            .skip(skip)
            .take(columns * (end - first))
            .enumerate()
        {
            let b = row(first + i / columns);
            let w = (b.w + 6.) / columns as f32;
            let mut q = b.part((i % columns) as f32 * w, 0., w - 6., b.h);
            if let Some(index) = select_block::slot(n, k, v) {
                self.cell(
                    c,
                    q,
                    n,
                    k,
                    &format!("caseat:{index}"),
                    &json!(select_block::label(&self.doc.project, n, index)),
                    tint,
                );
                continue;
            }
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
                    let action = if drivers::grouped(n, k) {
                        "driversfor"
                    } else {
                        "drive"
                    };
                    format!("inline:{}:{action}:{k}", n.id)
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
        if numeric && b.w <= 110. {
            width = width.min(40.);
        }
        if numeric && name == "Period" {
            // Reserve a fixed label column, even when the value changes sign.
            width = width.min((b.w - right - 51.).max(42.));
        }
        let x = b.w - right - width;
        if field.is_none() {
            let label = if numeric && x - 10. < panel_kit::width(name, 11.7) + 1. {
                match name {
                    "Minimum" => "Min",
                    "Maximum" => "Max",
                    "Source Min" => "In min",
                    "Source Max" => "In max",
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
        if let (Some(key), Some(x)) = (action.strip_prefix("slider:"), val) {
            let [lo, hi] = active
                .map(|d| d.bounds)
                .or_else(|| select_block::bounds(n, key.strip_prefix("prop:")?, x))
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
        c.hit(b, full, format!("{} {name} {txt}", title(&n.behavior)));
    }
}
