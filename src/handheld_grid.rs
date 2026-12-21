//! Geometry shared by Handheld's navigation, parameter, and editing surfaces.
use super::*;

pub(super) fn content(sheet: Box2) -> Box2 {
    sheet.inset(if sheet.h < 240. {
        8.
    } else if sheet.w < 336. {
        10.
    } else {
        12.
    })
}

pub(super) fn gap(q: Box2) -> f32 {
    if q.h < 224. {
        4.
    } else if q.h < 305. {
        8.
    } else {
        10.
    }
}

// Round shared boundaries, instead of rounding each button's size independently.
pub(super) fn column(r: Box2, i: usize, count: usize, g: f32) -> Box2 {
    let step = (r.w + g) / count as f32;
    let start = (i as f32 * step).round();
    let end = ((i + 1) as f32 * step).round() - g;
    r.part(start, 0., end - start, r.h)
}
pub(super) fn cell(q: Box2, row: usize, col: usize, count: usize) -> Box2 {
    let g = gap(q);
    // A compact title and an extra half-gutter distinguish the footer.
    let extra = (g * 0.5).round();
    let title = (q.h * 0.16).clamp(30., 46.);
    let pitch = (q.h - title - extra) / 4.;
    let edge = |i: usize| title + (pitch * i as f32).round();
    let r = if row == 0 {
        q.part(0., 0., q.w, title)
    } else {
        let start = edge(row - 1);
        q.part(
            0.,
            start + g + if row == 4 { extra } else { 0. },
            q.w,
            edge(row) - start - g,
        )
    };
    column(r, col, count, g)
}

pub(super) struct Grid {
    pub fixture: Box2,
    pub layer: Box2,
    pub close: Box2,
    pub parameter: Box2,
    pub pad: Box2,
    pub wheel: Box2,
    pub edit: Box2,
    pub adjust: Box2,
}
impl Grid {
    pub fn new(q: Box2) -> Self {
        let g = gap(q);
        let short = q.h < 224.;
        let bar = (q.h * 0.145).round().clamp(28., 44.);
        let context = (q.h * 0.17).round().clamp(36., 54.);
        let footer = (q.h * 0.145).round().clamp(30., 46.);
        let w = ((q.w - g) * 0.47).round();
        let x = w + g;
        let right = q.w - x;
        let close = bar.min((right - 102. - g).max(if short { 28. } else { 34. }));
        let top = bar + context + g * 2.;
        let bottom = q.h - footer;
        let h = bottom - top - g;
        Self {
            fixture: q.part(0., 0., w, bar),
            layer: q.part(x, 0., right - close - g, bar),
            close: q.part(q.w - close, 0., close, bar),
            parameter: q.part(0., bar + g, q.w, context),
            pad: q.part(0., top, w, h),
            wheel: q.part(x, top, right, h),
            edit: q.part(0., bottom, w, footer),
            adjust: q.part(x, bottom, right, footer),
        }
    }
}
