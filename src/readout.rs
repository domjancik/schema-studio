//! Fixed digit advances for live readouts. Layout and Vello share the same
//! glyph table. Changing a sample never inserts a new string in the text cache.
use crate::*;
use std::sync::OnceLock;
use vello::Glyph;

pub const SEMIBOLD: &[u8] = include_bytes!("../assets/Inter-Semibold.ttf");
#[derive(Clone, Copy, Default)]
struct Cell {
    id: u32,
    advance: f32,
    offset: f32,
}
type Table = [Cell; 128];

fn table(bold: bool) -> &'static Table {
    static TABLES: [OnceLock<Table>; 2] = [OnceLock::new(), OnceLock::new()];
    TABLES[bold as usize].get_or_init(|| {
        let face = rustybuzz::Face::from_slice(if bold { SEMIBOLD } else { FACE }, 0).unwrap();
        let em = face.units_per_em() as f32;
        let mut t: Table = std::array::from_fn(|i| {
            let g = face.glyph_index(i as u8 as char).unwrap_or_default();
            Cell {
                id: g.0 as u32,
                advance: face.glyph_hor_advance(g).unwrap_or_default() as f32 / em,
                offset: 0.,
            }
        });
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str("0123456789");
        buf.guess_segment_properties();
        let run = rustybuzz::shape(
            &face,
            &["tnum".parse().unwrap(), "-kern".parse().unwrap()],
            buf,
        );
        for ((info, pos), d) in run
            .glyph_infos()
            .iter()
            .zip(run.glyph_positions())
            .zip(b'0'..=b'9')
        {
            t[d as usize] = Cell {
                id: info.glyph_id,
                advance: pos.x_advance as f32 / em,
                offset: pos.x_offset as f32 / em,
            };
        }
        t
    })
}

fn cells(text: &str, bold: bool) -> impl Iterator<Item = Cell> + '_ {
    let t = table(bold);
    let hex = text.starts_with('#') && text.len() == 7;
    text.bytes().map(move |b| {
        let mut cell = t[b as usize];
        if hex && b != b'#' {
            // Fit A–F as well as decimal digits without shifting a color code.
            let w = t[b'A' as usize].advance.max(t[b'0' as usize].advance);
            cell.offset += (w - cell.advance) * 0.5;
            cell.advance = w;
        }
        cell
    })
}
pub fn glyphs(text: &str, h: f32, bold: bool) -> impl Iterator<Item = Glyph> + '_ {
    let mut x = 0.;
    cells(text, bold).map(move |cell| {
        let g = Glyph {
            id: cell.id,
            x: (x + cell.offset) * h,
            y: 0.92 * h,
        };
        x += cell.advance;
        g
    })
}
pub fn width(text: &str, h: f32, bold: bool) -> f32 {
    if !text.is_ascii() {
        return panel_kit::width(text, h);
    }
    cells(text, bold).map(|c| c.advance).sum::<f32>() * h
}

impl Canvas {
    // Keep complete numbers legible. Ordinary labels and editor/caret metrics
    // continue through the full text shaper.
    pub fn readout(&mut self, r: Box2, text: &str, h: f32, tone: u32, bold: bool) {
        if !text.is_ascii() || !text.bytes().any(|b| b.is_ascii_digit()) && !text.starts_with('#') {
            self.right(r, text, h, tone);
            return;
        }
        let w = width(text, h, bold);
        if w > r.w - 1. {
            self.right(r, text, h, tone);
            return;
        }
        self.ops.push(Shape::Readout(
            p(r.end().x - w - 1., r.center().y - h * 0.575),
            text.into(),
            h,
            tone,
            bold,
        ));
    }

    /// Compact parameter values omit trailing zeroes but retain their places.
    pub fn parameter(&mut self, r: Box2, text: &str, h: f32, tone: u32, bold: bool) {
        let frac = text.split_once('.').map_or("", |(_, s)| s);
        let pad = if frac.is_empty() {
            width(".", h, bold)
        } else {
            0.
        } + width("0", h, bold) * 3usize.saturating_sub(frac.len()) as f32;
        let spare = (r.w - width(text, h, bold) - 1.).max(0.);
        self.readout(
            r.part(0., 0., r.w - pad.min(spare), r.h),
            text,
            h,
            tone,
            bold,
        );
    }
    pub fn scalar(&mut self, r: Box2, x: f64, h: f32, tone: u32, places: usize, bold: bool) {
        if r.w <= 1. {
            return;
        }
        let mut text =
            if x.abs() >= 10000. || (x != 0. && x.abs() < 0.5 * 10f64.powi(-(places as i32))) {
                format!("{x:.1e}")
            } else {
                format!("{x:.places$}")
            };
        // Extremely narrow cells may only have room for a rounded value.
        if width(&text, h, bold) > r.w - 1. && !text.contains('e') {
            for n in (0..places).rev() {
                text = format!("{x:.n$}");
                if width(&text, h, bold) <= r.w - 1. {
                    break;
                }
            }
        }
        // Reserve the same fractional column for a small scientific value
        // and its fixed-point neighbours where the field has room.
        let mut right = r;
        if places == 3
            && r.w >= 5. * h
            && let Some(dot) = text.find('.')
        {
            let suffix = width(&text[dot..], h, bold);
            let extra = (width(".0e-0", h, bold) - suffix).max(0.);
            right.w -= extra.min((r.w - 1. - width(&text, h, bold)).max(0.));
        }
        self.readout(right, &text, h, tone, bold);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_and_scientific_columns() {
        for bold in [false, true] {
            let r = rect(0., 0., 75., 25.);
            let mut c = Canvas::default();
            for s in ["1", "0.5", "-8.12", "11.111"] {
                c.parameter(r, s, 12., BLUE, bold);
            }
            for v in [0.001, 0.00019, 0.00009, 0.] {
                c.scalar(r, v, 12., MINT, 3, bold);
            }
            for group in c.ops.chunks_exact(4) {
                let mut first = None;
                for op in group {
                    let Shape::Readout(p, t, h, _, b) = op else {
                        panic!()
                    };
                    let x = p.x + width(t.split('.').next().unwrap(), *h, *b);
                    assert!((x - *first.get_or_insert(x)).abs() < 0.001, "{t}");
                }
            }
        }
    }
    #[test]
    fn glyphs_pin_the_decimal_through_sign_and_magnitude_changes() {
        for bold in [false, true] {
            let mut c = Canvas::default();
            let mut reference = None;
            for x in [0.111, 0.888, -0.777, 9.999, 10., -112.7, 9999.999] {
                c.scalar(rect(10., 0., 110., 22.), x, 14., MINT, 3, bold);
                let Shape::Readout(p, t, h, _, b) = c.ops.last().unwrap() else {
                    panic!()
                };
                let glyphs: Vec<_> = glyphs(t, *h, *b).collect();
                let dot = t.find('.').unwrap();
                let positions =
                    [dot - 1, dot, dot + 1, dot + 2, dot + 3].map(|i| p.x + glyphs[i].x);
                let anchor = reference.get_or_insert(positions);
                for (a, b) in anchor.iter().zip(positions) {
                    assert!((a - b).abs() < 0.001, "{t} {a} {b}");
                }
            }
            assert_eq!(width("#11AA11", 12., bold), width("#FFFFFF", 12., bold));
        }
    }
}
