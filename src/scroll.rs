//! Pixel-based scroll math for clipped rows, independent of the input device.
use crate::*;

pub fn advance(offset: &mut f32, delta: f32, limit: f32) -> bool {
    if !delta.is_finite() {
        return false;
    }
    *offset = (*offset + delta).clamp(0., limit.max(0.));
    *offset > 0. && *offset < limit
}

#[derive(Default, Clone, Copy)]
pub struct Rows {
    pub offset: f32,
    pub capacity: usize,
    pub step: f32,
    pub count: usize,
}
impl Rows {
    pub fn layout(&mut self, count: usize, capacity: usize, step: f32) {
        self.capacity = capacity.max(1);
        self.step = step;
        self.count = count;
        self.offset = self.offset.clamp(0., self.limit());
    }
    pub fn limit(self) -> f32 {
        self.count.saturating_sub(self.capacity) as f32 * self.step
    }
    pub fn first(self) -> usize {
        (self.offset / self.step) as usize
    }
    pub fn inset(self) -> f32 {
        self.offset - self.first() as f32 * self.step
    }
    pub fn range(self) -> std::ops::Range<usize> {
        let start = self.first();
        start..(start + self.capacity + usize::from(self.inset() > 0.)).min(self.count)
    }
    pub fn scroll(&mut self, delta: f32, cursor: Option<&mut usize>) -> bool {
        let limit = self.limit();
        let moving = advance(&mut self.offset, delta, limit);
        if let Some(i) = cursor {
            // Keep the keyboard target inside the visible region, without
            // snapping a moving viewport to the nearest whole row.
            let top = (self.offset / self.step).round() as usize;
            *i = (*i)
                .clamp(top, top + self.capacity.saturating_sub(1))
                .min(self.count.saturating_sub(1));
        }
        moving
    }
    pub fn reveal(&mut self, index: usize) {
        let start = index as f32 * self.step;
        let min = (index + 1).saturating_sub(self.capacity) as f32 * self.step;
        self.offset = self.offset.clamp(min, start).min(self.limit());
    }
    pub fn page(&mut self, forward: bool) {
        let dy = self.capacity as f32 * self.step;
        self.scroll(if forward { dy } else { -dy }, None);
    }
    pub fn thumb(self, c: &mut Canvas, area: Box2) {
        if self.limit() <= 0. {
            return;
        }
        let h = (area.h * self.capacity as f32 / self.count as f32)
            .max(16.)
            .min(area.h);
        c.fill(
            area.part(
                area.w - 5.,
                (area.h - h) * self.offset / self.limit(),
                2.5,
                h,
            ),
            1.,
            0x526d86,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_rows_follow_subpixel_deltas_and_reflow_at_the_limit() {
        let mut rows = Rows::default();
        for step in [35., 40., 43.] {
            rows.layout(193, 6, step);
            rows.offset = 0.;
            let mut cursor = 0;
            assert!(rows.scroll(9.25, Some(&mut cursor)));
            assert_eq!(rows.inset(), 9.25);
            assert_eq!(rows.range(), 0..7);
            assert!(!rows.scroll(10000., Some(&mut cursor)));
            assert_eq!(rows.range(), 187..193);
            assert!(rows.range().contains(&cursor));
            rows.layout(2, 6, step);
            assert_eq!(rows.range(), 0..2);
            assert_eq!(rows.offset, 0.);
        }
    }
}
