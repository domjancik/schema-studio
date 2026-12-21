//! Shared controls for the dockable panels. The live UI and its accessible
//! action map take their bounds from the same rectangles.
use crate::*;
use std::sync::OnceLock;

// Cache advance widths once. Numeric readouts and labels should stay aligned
// without requiring a shaping pass on each control in every frame.
fn advance(ch: char) -> f32 {
    static WIDTHS: OnceLock<[f32; 128]> = OnceLock::new();
    let t = WIDTHS.get_or_init(|| {
        let f = rustybuzz::Face::from_slice(FACE, 0).unwrap();
        std::array::from_fn(|i| {
            f.glyph_index(i as u8 as char)
                .and_then(|g| f.glyph_hor_advance(g))
                .unwrap_or(0) as f32
                / f.units_per_em() as f32
        })
    });
    t.get(ch as usize).copied().unwrap_or(match ch {
        '·' => 0.29,
        '…' => 0.95,
        _ => 0.7,
    })
}
pub fn width(s: &str, h: f32) -> f32 {
    s.chars().map(advance).sum::<f32>() * h
}
pub(crate) fn fit(s: &str, space: f32, h: f32) -> String {
    if space <= 0. {
        return String::new();
    }
    if width(s, h) <= space {
        return s.to_string();
    }
    let mut avail = space - h;
    if avail < 0. {
        return String::new();
    }
    let mut text = s
        .chars()
        .take_while(|&ch| {
            avail -= advance(ch) * h;
            avail >= 0.
        })
        .collect::<String>();
    text.push('…');
    text
}
pub(crate) fn blend(a: u32, b: u32, amount: u32) -> u32 {
    let channel = |i: u32| (((a >> i & 255) * (100 - amount) + (b >> i & 255) * amount) / 100) << i;
    channel(16) | channel(8) | channel(0)
}
impl Canvas {
    pub fn caption(&mut self, r: Box2, s: &str, h: f32, tone: u32) {
        self.text(
            r.at() + p(0., (r.h - h * 1.15) * 0.5),
            fit(s, r.w - 1., h),
            h,
            tone,
        )
    }
    pub fn right(&mut self, r: Box2, s: &str, h: f32, tone: u32) {
        let s = fit(s, r.w - 1., h);
        self.text(
            r.at() + p((r.w - width(&s, h) - 1.).max(0.), (r.h - h * 1.15) * 0.5),
            s,
            h,
            tone,
        )
    }
    pub fn section(&mut self, r: Box2, icon: &'static str, title: &str, detail: &str) {
        let mut start = 0.;
        if !icon.is_empty() {
            self.icon(r.at() + p(0., (r.h - 15.) * 0.5), icon, 15., MINT);
            start = 21.;
        }
        let text = title.to_uppercase();
        let used = width(&text, 11.) * 1.06 + start + 8.;
        self.bold(
            r.at() + p(start, (r.h - 13.) * 0.5),
            fit(&text, r.w - start, 11.6),
            11.,
            DIM,
        );
        if r.w - used > 23. {
            self.right(r.part(used, 0., r.w - used, r.h), detail, 11., MUTED)
        }
    }
    pub fn action(
        &mut self,
        r: Box2,
        key: impl Into<String>,
        icon: &'static str,
        label: &str,
        tone: u32,
    ) {
        if r.w <= 1. || r.h <= 1. {
            return;
        }
        let hot = r.has(self.at) && self.clips.last().is_none_or(|t| t.has(self.at));
        let neutral = tone == WHITE || tone == DIM;
        let fill = if neutral {
            if hot { 0x243348 } else { 0x1a2536 }
        } else {
            blend(BASE, tone, if hot { 22 } else { 11 })
        };
        let edge = if hot {
            blend(EDGE, tone, 52)
        } else if neutral {
            0x324055
        } else {
            blend(EDGE, tone, 27)
        };
        self.outline(r, 6., fill, edge);
        let h = if r.h >= 30. { 12.5 } else { 12. };
        let text_width = width(label, h);
        let text_only = r.w > 42. && text_width + 33. > r.w && text_width + 9. <= r.w;
        let icon_size = if icon.is_empty() || text_only {
            0.
        } else {
            15f32.min(r.h - 4.).min(r.w - 4.)
        };
        let has_icon = icon_size > 0.;
        let avail = r.w - 9. - if has_icon { icon_size + 6. } else { 0. };
        let hide = has_icon && width(label, h) > avail;
        let text = if hide {
            String::new()
        } else {
            fit(label, avail, h)
        };
        let gap = if has_icon && !text.is_empty() { 6. } else { 0. };
        let x = ((r.w - width(&text, h) - icon_size - gap) * 0.5).max(1.);
        if has_icon {
            self.icon(
                r.at() + p(x, (r.h - icon_size) * 0.5),
                icon,
                icon_size,
                if neutral && !hot { DIM } else { tone },
            )
        }
        if !has_icon
            && label
                .strip_suffix('%')
                .is_some_and(|v| v.parse::<u8>().is_ok())
            && avail >= readout::width("100%", h, false) + 1.
        {
            let slot = readout::width("100%", h, false) + 1.;
            self.readout(
                r.part((r.w - slot) * 0.5, 0., slot, r.h),
                label,
                h,
                tone,
                false,
            );
        } else if !text.is_empty() {
            self.text(
                r.at() + p(x + icon_size + gap, (r.h - h * 1.15) * 0.5),
                text,
                h,
                tone,
            )
        }
        if hot {
            self.port_hint = Some(label.into())
        }
        self.hit(r, key, label)
    }
    pub fn pill(&mut self, r: Box2, text: &str, tone: u32) {
        if r.w <= 2. {
            return;
        }
        self.fill(r, 5., blend(BASE, tone, 13));
        let s = fit(text, r.w - 8., 11.);
        self.text(
            r.at() + p((r.w - width(&s, 11.)) * 0.5, (r.h - 12.7) * 0.5),
            s,
            11.,
            tone,
        );
    }
    pub fn meter(&mut self, r: Box2, level: f32, tone: u32) {
        self.fill(r, r.h * 0.5, 0x304054);
        let w = r.w * level.clamp(0., 1.);
        if w > 0. {
            self.fill(r.part(0., 0., w, r.h), r.h.min(w) * 0.5, tone);
        }
    }
    pub fn row(&mut self, r: Box2, key: impl Into<String>, selected: bool, label: &str) {
        if selected || r.has(self.at) {
            self.fill(r, 6., if selected { 0x1a3539 } else { HOVER });
        }
        if selected {
            self.fill(r.part(0., 6., 3., r.h - 12.), 1.5, MINT)
        }
        self.hit(r, key, label)
    }
    pub fn stat(&mut self, r: Box2, label: &str, value: &str, tone: u32) {
        self.fill(r, 6., BG);
        self.caption(r.part(9., 5., r.w - 18., 17.), label, 11., DIM);
        let h = ((r.w - 16.) / readout::width("0000.00", 1., true)).clamp(12., 16.);
        self.readout(r.part(9., 21., r.w - 18., 24.), value, h, tone, true);
    }
}
impl Studio {
    pub fn fixture_row(&self, c: &mut Canvas, a: Box2, list: Box2, j: usize) {
        let f = &self.doc.project.fixtures[j];
        let w = a.w;
        let selected = self.doc.fixture == f.id;
        let grouped = self.group.contains(&f.id);
        let marker = self.marker(j);
        let patch = map_add::address(f);
        c.row(
            a,
            format!("fixturepick:{}", f.id),
            selected,
            &format!("{}  {patch}", f.name),
        );
        let dot = a.at() + p(15., 15.5);
        c.dot(dot, 7., if grouped { MINT } else { EDGE });
        c.dot(dot, 5.5, BG);
        c.dot(dot, 4.5, marker);
        let width = (w * 0.22).clamp(32., 80.);
        let x = w - width - 8.;
        let level = self.rgb(j).max_element().clamp(0., 1.);
        let color = if selected || grouped { MINT } else { WHITE };
        if w >= 230. {
            let space = 68.;
            c.right(a.part(x - space - 9., 0., space, a.h), &patch, 11., DIM);
            c.caption(a.part(28., 0., x - space - 42., a.h), &f.name, 13., color);
        } else {
            c.caption(a.part(28., 0., x - 34., 16.), &f.name, 12., color);
            c.caption(a.part(28., 16., x - 34., 14.), &patch, 11., DIM);
        }
        if a.has(c.at) && list.has(c.at) {
            c.port_hint = Some(format!(
                "{}   /   {patch}   /   {:.0}%   /   Shift to group",
                f.name,
                level * 100.
            ));
        }
        c.meter(a.part(x, 13., width, 5.), level, marker);
    }
    pub fn marker(&self, index: usize) -> u32 {
        if let Some(f)=self.field.as_ref().filter(|f|f.key=="fixture:marker_color")
            && self.doc.fixture_index()==Some(index)
            && let Ok(rgb)=color_input::parse(&f.text) {
                return rgb
            }
        let Some(f) = self.doc.project.fixtures.get(index) else {
            return BLUE;
        };
        f.marker_color
            .as_deref()
            .or_else(|| {
                self.doc
                    .project
                    .content
                    .get(&f.id)?
                    .iter()
                    .flatten()
                    .find_map(|stack| {
                        fn color(n: &Node) -> Option<&str> {
                            n.properties
                                .get("Color")
                                .and_then(Value::as_str)
                                .or_else(|| n.children.iter().find_map(color))
                        }
                        color(&stack.root)
                    })
            })
            .map(col)
            .unwrap_or(BLUE)
    }
}
