//! Bounded live previews from the engine's outgoing bank. Keep the common
//! scalar-only case allocation-free, even for large trees.
use crate::panel_kit::width;
use crate::ports::Channel;
use crate::*;
use schema_rs::model::Bank;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Output {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub driven: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Signal>,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Signal {
    Colors(usize, Vec<u32>),
    Position([f64; 3]),
    Rotation([f64; 3]),
    Speed(f64),
    Duration(f64),
    Progress(f64),
    Pick(usize),
    Fixture(String),
    Pixels(usize, Option<[f64; 3]>),
    Texture(usize, usize, Vec<u32>),
    Audio(f64, f64, Vec<f32>),
    Lights(usize, Vec<u32>),
    Spatial(usize, String),
    Named(String, String),
    Actions(usize, String),
}
use Signal::*;

pub(crate) fn rgb(c: &[f64; 4]) -> u32 {
    let byte = |i: usize| (c[i].clamp(0., 1.) * 255.).round() as u32;
    byte(0) << 16 | byte(1) << 8 | byte(2)
}
fn sample<T, U>(items: &[T], f: impl Fn(&T) -> U) -> Vec<U> {
    let n = items.len().min(12);
    (0..n)
        .map(|i| f(&items[i * (items.len() - 1) / (n - 1).max(1)]))
        .collect()
}
fn names<'a>(items: impl Iterator<Item = &'a String>) -> String {
    items
        .take(3)
        .map(|k| short(k, 24))
        .collect::<Vec<_>>()
        .join(" · ")
}
fn channel_text(v: &Value, depth: u8) -> String {
    match v {
        Value::Number(x) => x.as_f64().map(number).unwrap_or_else(|| x.to_string()),
        Value::String(s) => short(s, 36),
        Value::Object(map) if depth > 0 => map
            .iter()
            .take(3)
            .map(|(k, v)| format!("{} {}", short(k, 12), channel_text(v, depth - 1)))
            .collect::<Vec<_>>()
            .join(" · "),
        Value::Array(a) if depth > 0 => a
            .iter()
            .take(4)
            .map(|v| channel_text(v, depth - 1))
            .collect::<Vec<_>>()
            .join(" "),
        Value::Object(map) => format!("{} fields", map.len()),
        Value::Array(a) => format!("{} items", a.len()),
        _ => v.to_string(),
    }
}
impl Output {
    pub fn capture(b: &Bank) -> Self {
        let mut extra = Vec::new();
        if let Some(v) = &b.colors {
            extra.push(Colors(v.len(), sample(v, rgb)))
        }
        if let Some(v) = b.position {
            extra.push(Position(v))
        }
        if let Some(v) = b.rotation {
            extra.push(Rotation(v))
        }
        if let Some(v) = b.progress {
            extra.push(Progress(v))
        }
        if let Some(v) = b.speed {
            extra.push(Speed(v))
        }
        if let Some(v) = b.duration {
            extra.push(Duration(v))
        }
        if let Some(v) = b.pick {
            extra.push(Pick(v))
        }
        if let Some(v) = &b.fixture_reference {
            extra.push(Fixture(short(v, 64)))
        }
        if let Some(v) = &b.pixel_positions {
            extra.push(Pixels(v.len(), v.first().copied()))
        }
        if let Some(v) = &b.audio {
            extra.push(Audio(
                v.level,
                v.peak,
                sample(&v.bands, |x| x.clamp(0., 1.) as f32),
            ))
        }
        if let Some(v) = &b.texture {
            extra.push(Texture(v.width, v.height, sample(&v.pixels, rgb)))
        }
        if !b.emitters.is_empty() {
            extra.push(Lights(
                b.emitters.len(),
                sample(&b.emitters, |e| rgb(&e.color)),
            ))
        }
        if let Some(v) = b.spatial_emitters.first() {
            extra.push(Spatial(b.spatial_emitters.len(), short(&v.system, 48)))
        }
        for (name, v) in b.channels.iter().take(8) {
            extra.push(Named(short(name, 32), channel_text(v, 1)));
        }
        if b.channels.len() > 8 {
            extra.push(Named(
                "More channels".into(),
                format!("+{}", b.channels.len() - 8),
            ))
        }
        if !b.actions.is_empty() {
            extra.push(Actions(b.actions.len(), names(b.actions.keys())))
        }
        Self {
            driven: Default::default(),
            value: b.value,
            extra,
        }
    }
    fn count(&self) -> usize {
        self.extra.len() + usize::from(self.value.is_some())
    }
}
fn number(v: f64) -> String {
    if v.abs() >= 10000. || (v != 0. && v.abs() < 0.0005) {
        format!("{v:.1e}")
    } else {
        block::compact_number(v)
    }
}
fn xyz(v: &[f64; 3]) -> String {
    format!(
        "X {}   Y {}   Z {}",
        number(v[0]),
        number(v[1]),
        number(v[2])
    )
}
impl Signal {
    fn style(&self) -> (&str, &'static str, u32) {
        match self {
            Colors(..) => ("Colors", "palette", Channel::Colors.color()),
            Position(_) => ("Position", "axis-3d", Channel::Position.color()),
            Rotation(_) => ("Rotation", "rotate-ccw", Channel::Rotation.color()),
            Progress(_) => ("Progress", "circle-dot", MINT),
            Speed(_) => ("Speed", "activity", BLUE),
            Duration(_) => ("Duration", "pause", GOLD),
            Pick(_) => ("Pick", "diamond", LILAC),
            Fixture(_) => ("Reference", "lamp-ceiling", GOLD),
            Pixels(..) => ("Pixel positions", "locate", Channel::Position.color()),
            Audio(..) => ("Audio", "audio-waveform", LILAC),
            Texture(..) => ("Texture", "grid-3x3", Channel::Colors.color()),
            Lights(..) => ("Lights", "sun", GOLD),
            Spatial(..) => ("Emitters", "spark", LILAC),
            Named(k, _) => (k, "sliders-horizontal", BLUE),
            Actions(..) => ("Actions", "play", MINT),
        }
    }
    fn text(&self, full: bool) -> String {
        match self {
            Colors(1, v) => v.first().map_or_else(String::new, |x| format!("#{x:06X}")),
            Colors(n, _) => format!("{n} px"),
            Position(v) | Rotation(v) => xyz(v),
            Progress(x) => format!("{:.1}%", 100. * x),
            Speed(x) => number(*x),
            Duration(x) => format!("{} s", number(*x)),
            Pick(i) => format!("#{i}"),
            Fixture(s) => s.clone(),
            Pixels(n, Some(v)) if full => format!("{n} · {}", xyz(v)),
            Pixels(n, _) | Lights(n, _) => n.to_string(),
            Audio(level, peak, _) if full => format!("{} · peak {}", number(*level), number(*peak)),
            Audio(level, ..) => number(*level),
            Texture(w, h, _) => format!("{w} × {h}"),
            Named(_, s) => s.clone(),
            Spatial(n, s) | Actions(n, s) => {
                if full {
                    format!("{n} · {s}")
                } else {
                    n.to_string()
                }
            }
        }
    }
    fn swatches(&self) -> &[u32] {
        match self {
            Colors(_, v) | Lights(_, v) | Texture(_, _, v) => v,
            _ => &[],
        }
    }
    fn graphic(&self, c: &mut Canvas, r: Box2) {
        if !self.swatches().is_empty() {
            let v = self.swatches();
            let n = v.len().min((r.w / 3.).max(1.) as usize);
            let stride = r.w / n as f32;
            c.fill(r.inset(-1.), 3., 0x465469);
            for i in 0..n {
                let col = v[i * (v.len() - 1) / (n - 1).max(1)];
                c.fill(
                    r.part(i as f32 * stride, 0., stride, r.h),
                    if n == 1 { 2. } else { 0. },
                    col,
                );
            }
        } else if let Audio(level, _, v) = self {
            if v.is_empty() {
                meter(c, r, *level, LILAC);
                return;
            }
            let step = r.w / v.len() as f32;
            for (i, a) in v.iter().enumerate() {
                let h = (r.h * a).max(1.);
                c.fill(
                    r.part(i as f32 * step, r.h - h, (step - 1.).max(1.), h),
                    1.,
                    LILAC,
                )
            }
        } else if let Progress(x) = self {
            meter(c, r, *x, MINT)
        }
    }
    fn graphic_width(&self) -> f32 {
        if !self.swatches().is_empty() {
            if self.swatches().len() == 1 { 17. } else { 57. }
        } else if matches!(self, Audio(..) | Progress(_)) {
            48.
        } else {
            0.
        }
    }
}
fn meter(c: &mut Canvas, r: Box2, value: f64, tone: u32) {
    let w = (value.abs().min(1.) as f32) * r.w;
    let h = r.h.min(4.);
    let y = r.center().y - h * 0.5;
    c.fill(rect(r.x, y, r.w, h), h * 0.5, 0x111927);
    let x = if value < 0. { r.end().x - w } else { r.x };
    c.fill(rect(x, y, w, h), h * 0.5, tone);
    // A measured zero has a playhead at the start. A missing output has none.
    c.dot(
        p(if value < 0. { x } else { x + w }, r.center().y),
        0.65 * h,
        tone,
    )
}

// Use fixed budgets for live quantities. A changing digit must never move
// the neighboring fields or make the overflow indicator flash.
impl Signal {
    fn budget(&self) -> f32 {
        match self {
            Position(_) | Rotation(_) => 153.,
            // Leave space for the icon, swatch and all six hex digits.
            Colors(1, _) => 115.,
            Colors(..) | Audio(..) | Texture(..) | Progress(_) => 112.,
            Named(..) | Fixture(_) => 100.,
            _ => 74.,
        }
    }
    fn live_text(&self, c: &mut Canvas, r: Box2, fs: f32, tone: u32, full: bool) {
        match self {
            Position(v) | Rotation(v) => {
                // Each component has its own right edge. A negative Z must
                // never shift X or Y. Keep axes when the columns allow it.
                let stride = r.w / 3.;
                let label = if stride >= fs * 4.95 { fs * 1.05 } else { 0. };
                let field = stride - label - 5.;
                let precision = if field >= fs * 3.8 + 1. {
                    3
                } else if field >= fs * 3.0 + 1. {
                    2
                } else {
                    1
                };
                for (i, x) in v.iter().enumerate() {
                    let col = r.part(i as f32 * stride, 0., stride, r.h);
                    if label > 0. {
                        c.caption(col, ["X", "Y", "Z"][i], fs, DIM);
                    }
                    c.scalar(
                        col.part(label, 0., field, r.h),
                        *x,
                        fs,
                        tone,
                        precision,
                        false,
                    );
                }
            }
            Speed(v) => c.scalar(r, *v, fs, tone, 3, false),
            Duration(v) => {
                c.scalar(r.part(0., 0., r.w - fs, r.h), *v, fs, tone, 3, false);
                c.right(r, "s", fs, tone);
            }
            Audio(v, peak, _) if full && r.w >= fs * 11. => {
                let w = (r.w - fs * 3.) * 0.5;
                c.scalar(r.part(0., 0., w, r.h), *v, fs, tone, 3, false);
                c.caption(r.part(w + 3., 0., fs * 3., r.h), "peak", fs - 1., DIM);
                c.scalar(r.part(r.w - w, 0., w, r.h), *peak, fs, tone, 3, false)
            }
            Audio(v, _, _) if !full => c.scalar(r, *v, fs, tone, 3, false),
            Named(_, s) if !s.starts_with('+') && s.parse::<f64>().is_ok() && !s.contains('e') => {
                c.parameter(r, s, fs, tone, false)
            }
            _ => {
                let text = self.text(full);
                if !matches!(self, Colors(1, _)) || readout::width(&text, fs, false) + 1. <= r.w {
                    c.readout(r, &text, fs, tone, false)
                }
            }
        }
    }
    fn inline(&self, c: &mut Canvas, r: Box2, dense: bool) {
        let (name, icon, tone) = self.style();
        let fs = if dense { 10. } else { 12. };
        let size = if dense { 12. } else { 15. };
        let y = r.center().y;
        let mut left = r.x;
        if r.w >= size {
            c.icon(p(left, y - size * 0.5), icon, size, tone);
            left += size + 5.;
        }
        if r.w > self.budget() + width(name, 11.) + 8.
            || (matches!(self, Named(..) | Speed(_) | Duration(_)) && r.w > width(name, 11.) + 70.)
        {
            let w = width(name, 11.) + 6.;
            c.caption(rect(left, r.y, w, r.h), name, 11., DIM);
            left += w + 4.;
        }
        let end = r.end().x;
        let available = end - left;
        let graphic = self.graphic_width();
        if graphic > 0. && available >= 10. {
            let w = graphic.min(if available > 68. {
                available - 46.
            } else {
                available
            });
            self.graphic(c, rect(left, y - size * 0.38, w, size * 0.76));
            left += w + 6.;
        }
        if end - left > 10. {
            self.live_text(c, rect(left, r.y, end - left, r.h), fs, tone, false);
        }
    }
    pub fn row(&self, c: &mut Canvas, r: Box2) {
        let (name, icon, tone) = self.style();
        let y = r.center().y;
        c.icon(p(r.x, y - 7.), icon, 14., tone);
        let label = (r.w * 0.36).min(width(name, 12.) + 26.);
        c.caption(r.part(20., 0., label - 18., r.h), name, 12., DIM);
        let mut left = r.x + label + 6.;
        let text = self.text(true);
        let reserve = match self {
            Progress(_) => readout::width("100.0%", 12., false),
            Audio(..) => 141.,
            _ => readout::width(&text, 12., false),
        };
        let w = self.graphic_width().min(r.end().x - left - reserve - 10.);
        if w > 9. {
            self.graphic(c, rect(left, y - 6., w, 12.));
            left += w + 6.;
        }
        self.live_text(c, rect(left, r.y, r.end().x - left, r.h), 12., tone, true);
        if r.has(c.at) {
            c.port_hint = Some(format!("{name}    /    {text}"))
        }
    }
}
impl Output {
    // The overview is read-only. Use the same signed scale and sampled RGB
    // data as the footer, without text measurement or extra pointer targets.
    pub fn compact(&self, c: &mut Canvas, r: Box2, tint: u32) {
        if r.w < 3. || r.h < 0.5 || self.count() == 0 {
            return;
        }
        let visual = self.extra.iter().find(|s| s.graphic_width() > 0.);
        let mut right = r.end().x;
        if let Some(s) = visual.filter(|_| self.value.is_none() || r.w >= 10.) {
            let w = if self.value.is_some() {
                (r.w * 0.36).min(36.)
            } else {
                r.w
            };
            let slot = rect(right - w, r.y, w, r.h);
            match s {
                Audio(v, ..) | Progress(v) => meter(c, slot, *v, s.style().2),
                _ => s.graphic(c, slot),
            }
            right = slot.x - (r.h + 1.).min(4.);
        }
        if let Some(v) = self.value {
            meter(c, rect(r.x, r.y, right - r.x, r.h), v, tint);
        } else if visual.is_none() {
            // Position, references and named fields have no common unit.
            // Indicate their presence without implying a normalized level.
            let d = r.h.min(4.);
            let n = self
                .extra
                .len()
                .min(4)
                .min(((r.w + 2.) / (d + 2.)) as usize);
            for (i, s) in self.extra.iter().take(n).enumerate() {
                let dx = (i as f32 - (n - 1) as f32 * 0.5) * (d + 2.);
                c.dot(r.center() + p(dx, 0.), d * 0.5, s.style().2);
            }
        }
    }

    pub fn footer(
        &self,
        c: &mut Canvas,
        r: Box2,
        n: &Node,
        tint: u32,
        dense: bool,
        label: &str,
        trace: Option<&History>,
    ) {
        if r.w < 18. {
            return;
        }
        let fs = if dense {
            10.
        } else {
            (r.h * 0.76).clamp(11.5, 15.)
        };
        let mut end = r.end().x;
        if let Some(x) = self.value {
            // Stable budget keeps the plot, label and secondary channels still.
            let slot = (fs * 5.35 + 5.).min(r.w);
            c.scalar(rect(end - slot, r.y, slot - 3., r.h), x, fs, tint, 3, true);
            end -= slot + 5.;
        }
        let mut left = r.x;
        if self.extra.is_empty() {
            if !dense && n.behavior.ends_with("LFO") && end - left > 56. {
                if let Some(samples) = trace.filter(|v| v.len() >= 2) {
                    let mut prev = None;
                    let w = (end - left - 6.).min(214.);
                    let end = samples.back().unwrap().0;
                    for &(t, v) in samples {
                        let pt = p(
                            left + w * (95 - (end - t)) as f32 / 95.,
                            r.y + 1. + (1. - v.clamp(0., 1.)) * (r.h - 2.),
                        );
                        if let Some(a) = prev {
                            c.line(a, pt, 1.6, tint)
                        }
                        prev = Some(pt)
                    }
                    return;
                }
            }
            let size = if dense {
                9.
            } else {
                (fs * 0.8).clamp(10., 12.)
            };
            let w = width(label, size) + 5.;
            if end - left >= w {
                c.bold(p(left, r.center().y - size * 0.57), label, size, DIM);
                left += w + 7.;
            }
            if let Some(x) = self.value.filter(|_| !dense && end - left >= 32.) {
                let w = (end - left - 5.).min(138.);
                meter(c, rect(end - 4. - w, r.y, w, r.h), x, tint);
            }
            return;
        }
        let len = self.extra.len();
        if let Some(x) = self.value.filter(|_| end - left > len as f32 * 132. + 125.) {
            let meter_w = if end - left > len as f32 * 180. + 108. {
                74.
            } else {
                38.
            };
            meter(c, rect(end - meter_w, r.y, meter_w, r.h), x, tint);
            end -= meter_w + 45.;
            c.caption(rect(end, r.y, 40., r.h), "Value", 11., DIM);
            end -= 12.;
        } else if self.value.is_some() && end - left > len as f32 * 75. + 24. {
            end -= 16.;
            c.icon(p(end, r.center().y - 7.), "activity", 14., tint);
            end -= 8.;
        }
        let available = end - left;
        let full = self.extra.iter().map(Signal::budget).sum::<f32>() + 6. * (len - 1) as f32;
        // When exact values no longer fit, keep an icon or swatch for each
        // channel before resorting to overflow. Hover still lists the values.
        if available < len as f32 * 52. {
            let slots = (available / 20.).max(0.) as usize;
            let show = if slots >= len {
                len
            } else {
                ((available - 32.) / 20.).max(0.) as usize
            };
            for (i, v) in self.extra.iter().take(show).enumerate() {
                let (_, icon, tone) = v.style();
                let at = p(left + i as f32 * 20., r.center().y - 7.);
                if !v.swatches().is_empty() {
                    v.graphic(c, rect(at.x, at.y + 2., 15., 10.))
                } else {
                    c.icon(at, icon, 14., tone)
                }
            }
            if show < len && available >= 20. {
                let w = (available - 20. * show as f32).min(34.);
                c.pill(
                    rect(left + 20. * show as f32, r.center().y - 8., w, 16.),
                    &format!("+{}", len - show),
                    MINT,
                );
            }
            return;
        }
        for (i, v) in self.extra.iter().enumerate() {
            let w = if full <= available {
                v.budget() + (available - full) / len as f32
            } else {
                (end - left + 6.) / (len - i) as f32 - 6.
            };
            if i > 0 {
                c.line(
                    p(left - 4., r.center().y - 6.),
                    p(left - 4., r.center().y + 6.),
                    1.,
                    0x46576b,
                );
            }
            v.inline(c, rect(left, r.y, w - 6., r.h), dense);
            left += w + 6.;
        }
    }
}

impl Studio {
    pub fn output(&self, id: u64) -> Option<&Output> {
        if self.rig.source != self.doc.fixture {
            return self
                .rig
                .extra_outputs
                .get(&self.doc.fixture)?
                .get(&format!("{}/{}", self.doc.layer, id));
        }
        self.rig.outputs.get(&format!("{}/{}", self.doc.layer, id))
    }
    // Non-interactive hover detail. The same rows live in the scrollable
    // Inspector for touch and keyboard users. No new hit targets on Blocks.
    pub fn output_hint(&self, c: &mut Canvas) {
        let Some((id, anchor)) = c.output_hover else {
            return;
        };
        if self.touch_input
            || self.drag.is_some()
            || self.selector.is_some()
            || self.picker.is_some()
            || self.popup.is_some()
            || self.field.is_some()
            || !c
                .find(self.at)
                .is_some_and(|h| h.key == format!("block:{id}"))
        {
            return;
        }
        let Some(out) = self.output(id) else { return };
        if out.extra.is_empty() {
            return;
        }
        let w = 297.;
        let stride = ((self.size.y - 64.) / out.count() as f32).min(26.);
        let h = 40. + out.count() as f32 * stride;
        let x = if anchor.end().x + w + 18. <= self.size.x {
            anchor.end().x + 9.
        } else if anchor.x > w + 18. {
            anchor.x - w - 9.
        } else {
            (self.at.x - w * 0.5).clamp(10., self.size.x - w - 10.)
        };
        let y = if x < anchor.end().x && x + w > anchor.x {
            if anchor.y > h + 16. {
                anchor.y - h - 9.
            } else {
                anchor.end().y + 9.
            }
        } else {
            anchor.end().y - h
        }
        .clamp(10., self.size.y - h - 10.);
        let r = rect(x, y, w, h);
        c.fill(r.inset(-3.), 11., BG);
        c.outline(r, 9., 0x131e2d, 0x45586b);
        c.section(
            r.part(12., 4., w - 24., 27.),
            "activity",
            "Live output",
            &format!("{} active", out.count()),
        );
        let mut row = r.part(12., 32., w - 24., stride);
        if let Some(v) = out.value {
            c.icon(row.at() + p(0., 6.), "activity", 14., BLUE);
            c.caption(row.part(20., 0., 68., 26.), "Value", 12., DIM);
            meter(c, row.part(92., 0., 85., 26.), v, BLUE);
            c.scalar(row, v, 12., BLUE, 3, false);
            row.y += stride;
        }
        for v in &out.extra {
            v.row(c, row);
            row.y += stride;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_distinguishes_zero_from_absence_and_keeps_negative_direction() {
        let mut c = Canvas::default();
        let r = rect(2., 1., 16., 2.);
        let mut out = Output::default();
        out.compact(&mut c, r, BLUE);
        assert!(c.ops.is_empty());
        for (v, x) in [(0., 2.), (-0.25, 14.), (0.25, 6.), (1.2, 18.)] {
            c.ops.clear();
            out.value = Some(v);
            out.compact(&mut c, r, BLUE);
            assert!(matches!(c.ops.last(), Some(Shape::Fill(dot, _, col))
                if *col == BLUE && (dot.center().x - x).abs() < 0.001));
        }
        out.extra.push(Colors(1, vec![0x884422]));
        c.ops.clear();
        out.compact(&mut c, r, BLUE);
        assert!(
            c.ops
                .iter()
                .any(|s| matches!(s, Shape::Fill(_, _, 0x884422)))
        );
        assert!(
            c.ops
                .iter()
                .any(|s| matches!(s, Shape::Fill(_, _, col) if *col == BLUE))
        );
        assert!(c.hits.is_empty());
    }
    #[test]
    fn all_bank_fields_survive_the_worker_boundary() {
        let bank:Bank=serde_json::from_value(json!({
      "value":0.0,"position":[1,2,3],"rotation":[0,0.2,0.5],"progress":0.25,"pick":0,
      "duration":2.25,"speed":-0.5,"fixture_reference":"fixture-2",
      "colors":[[1,0,0,1],[0,1,0,1]],"pixel_positions":[[0,2,0]],
      "channels":{"Focus":0.42},"texture":{"width":1,"height":1,"pixels":[[0,0,1,1]]},
      "audio":{"level":0.3,"peak":0.7,"bands":[0.1,0.2,0.6]},
      "actions":{"test":{"kind":"pixels","fixture":"fixture-1","positions":[]}},
      "emitters":[{"fixture":"fixture-1","node":1,"layer":0,"position":[0,0,0],"direction":[0,1,0],"kind":0,
         "color":[1,0,0,1],"intensity":0.5,"range":2,"falloff":1,"angle":1,"softness":0,"width":1,
         "height":1,"two_sided":false,"channel":"front"}],
      "spatial_emitters":[{"key":"one","system":"test","fixture":"fixture-1","position":[1,1,1],
         "follows_fixture":false,"payload":{"kind":"fuel","rate":1,"radius":1}}]
    })).unwrap();
        let encoded = serde_json::to_string(&Output::capture(&bank)).unwrap();
        let out: Output = serde_json::from_str(&encoded).unwrap();
        assert_eq!(out.count(), 16);
        assert_eq!(out.value, Some(0.));
        assert_eq!(out.extra[0].swatches(), [0xff0000, 0x00ff00]);
        assert!(
            out.extra
                .iter()
                .any(|s| s.style().0 == "Focus" && s.text(true) == "0.42")
        );
        let mut c = Canvas::default();
        let node = scenic::new_node("Combine.Multiply", 1).unwrap();
        for w in [75., 130., 214., 800., 2200.] {
            out.footer(
                &mut c,
                rect(0., 0., w, 18.),
                &node,
                BLUE,
                w < 150.,
                "VALUE",
                None,
            );
        }
        for v in out.extra {
            v.row(&mut c, rect(0., 0., 268., 28.))
        }
        assert!(c.hits.is_empty());
    }
    #[test]
    fn samples_bound_large_buffers_and_include_the_last_pixel() {
        let mut pixels = vec![[0., 0., 0., 1.]; 8192];
        pixels[8191] = [1., 1., 1., 1.];
        let out = Output::capture(&Bank {
            colors: Some(pixels),
            ..Default::default()
        });
        let Colors(8192, v) = &out.extra[0] else {
            panic!()
        };
        assert_eq!(v.len(), 12);
        assert_eq!(v.last(), Some(&0xffffff));
        assert_eq!(Output::capture(&Bank::default()).count(), 0);
    }
    #[test]
    fn custom_channel_summary_is_bounded() {
        let mut b = Bank::default();
        for i in 0..20 {
            b.channels.insert(format!("channel{i}"), json!(i));
        }
        let out = Output::capture(&b);
        assert_eq!(out.extra.len(), 9);
        assert_eq!(out.extra[8].text(true), "+12");
    }
}
