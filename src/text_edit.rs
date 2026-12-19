//! Text navigation stays local to an edit until its owner applies it.
use crate::*;
use std::{cell::Cell, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub struct Editor {
    pub caret: usize,
    anchor: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    typing: bool,
    start: Cell<usize>,
    top: Cell<usize>,
    scrolled: Cell<bool>,
    shaped: std::cell::RefCell<BTreeMap<String, Vec<f32>>>,
    column: Option<usize>,
}
type Snapshot = (String, usize, usize);

fn word(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric() || c == '_')
}
fn adjacent(s: &str, i: usize, right: bool, by_word: bool) -> usize {
    if by_word {
        if right {
            return s[i..]
                .split_word_bound_indices()
                .find(|(a, w)| *a > 0 && word(w))
                .map_or(s.len(), |(a, _)| i + a);
        }
        return s[..i]
            .split_word_bound_indices()
            .rev()
            .find(|(_, w)| word(w))
            .map_or(0, |(a, _)| a);
    }
    if right {
        i + s[i..].graphemes(true).next().map_or(0, str::len)
    } else {
        s[..i]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(a, _)| a)
    }
}
fn line(s: &str, i: usize) -> Range<usize> {
    s[..i].rfind('\n').map_or(0, |x| x + 1)..s[i..].find('\n').map_or(s.len(), |x| x + i)
}
impl Editor {
    pub fn new(s: &str, select: bool) -> Self {
        Self {
            caret: s.len(),
            anchor: if select { 0 } else { s.len() },
            ..Default::default()
        }
    }
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn all(&mut self, s: &str) {
        self.place(0, false);
        self.place(s.len(), true);
    }
    fn place(&mut self, i: usize, extend: bool) {
        self.typing = false;
        self.column = None;
        self.scrolled.set(false);
        self.caret = i;
        if !extend {
            self.anchor = i
        }
    }
    fn push(history: &mut Vec<Snapshot>, snap: Snapshot) {
        // Bound local history even when pasting large project data.
        history.push(snap);
        let mut bytes = 0;
        let keep = history
            .iter()
            .rev()
            .take(100)
            .take_while(|(s, _, _)| {
                bytes += s.len();
                bytes <= 4_194_304
            })
            .count()
            .max(1);
        history.drain(..history.len() - keep);
    }
    fn rewind(&mut self, s: &mut String, redo: bool) -> bool {
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some((prev, anchor, caret)) = src.pop() else {
            return false;
        };
        Self::push(dst, (std::mem::replace(s, prev), self.anchor, self.caret));
        self.place(caret, false);
        self.anchor = anchor;
        true
    }
    pub fn replace(
        &mut self,
        s: &mut String,
        insert: &str,
        limit: usize,
        multiline: bool,
        typing: bool,
    ) -> bool {
        let r = self.range();
        let left = if limit == usize::MAX {
            limit
        } else {
            limit.saturating_sub(s[..r.start].chars().count() + s[r.end..].chars().count())
        };
        let clean = insert.replace("\r\n", "\n").replace('\r', "\n");
        let value = clean
            .chars()
            .filter(|c| !c.is_control() || multiline && matches!(c, '\n' | '\t'))
            .take(left)
            .collect::<String>();
        if value.is_empty() && (!insert.is_empty() || r.is_empty()) {
            return false;
        }
        if !(typing && self.typing && r.is_empty()) {
            Self::push(&mut self.undo, (s.clone(), self.anchor, self.caret));
        }
        self.redo.clear();
        let pos = r.start + value.len();
        s.replace_range(r, &value);
        self.place(pos, false);
        self.typing = typing;
        true
    }
    pub fn key(
        &mut self,
        s: &mut String,
        key: &str,
        ctrl: bool,
        shift: bool,
        limit: usize,
        multi: bool,
    ) -> bool {
        if !s.is_char_boundary(self.caret) || !s.is_char_boundary(self.anchor) {
            *self = Self::new(s, false)
        }
        let key = if ctrl {
            key.to_ascii_lowercase()
        } else {
            key.into()
        };
        let key = key.as_str();
        let r = self.range();
        if ctrl && key == "a" {
            self.all(s);
            return false;
        }
        if ctrl && matches!(key, "z" | "y") {
            return self.rewind(s, key == "y" || shift);
        }
        if ctrl && matches!(key, "x" | "c" | "insert") || shift && key == "delete" {
            #[cfg(target_os = "windows")]
            if !r.is_empty() && crate::bridge::copy_text(&s[r]) && matches!(key, "x" | "delete") {
                return self.replace(s, "", limit, multi, false);
            }
            return false;
        }
        if ctrl && key == "v" || shift && key == "insert" {
            #[cfg(target_os = "windows")]
            if let Some(v) = crate::bridge::paste() {
                return self.replace(s, &v, limit, multi, false);
            }
            return false;
        }
        let i = self.caret;
        match key {
            "arrowleft" | "arrowright" => {
                let right = key == "arrowright";
                let j = if !r.is_empty() && !shift && !ctrl {
                    if right { r.end } else { r.start }
                } else {
                    adjacent(s, i, right, ctrl)
                };
                self.place(j, shift)
            }
            "home" | "end" => {
                let bounds = if ctrl || !multi {
                    0..s.len()
                } else {
                    line(s, i)
                };
                self.place(
                    if key == "home" {
                        bounds.start
                    } else {
                        bounds.end
                    },
                    shift,
                )
            }
            "arrowup" | "arrowdown" if multi => {
                let l = line(s, i);
                let col = self
                    .column
                    .unwrap_or_else(|| s[l.start..i].graphemes(true).count());
                let target = if key == "arrowup" {
                    line(s, l.start.saturating_sub(1))
                } else {
                    line(s, (l.end + 1).min(s.len()))
                };
                let dest = if target == l {
                    if key == "arrowup" { 0 } else { s.len() }
                } else {
                    s[target.clone()]
                        .grapheme_indices(true)
                        .nth(col)
                        .map_or(target.end, |(a, _)| target.start + a)
                };
                self.place(dest, shift);
                self.column = Some(col);
            }
            "backspace" | "delete" => {
                if r.is_empty() {
                    self.anchor = adjacent(s, i, key == "delete", ctrl)
                }
                let result = self.replace(s, "", limit, multi, false);
                if r.is_empty() {
                    if result {
                        self.undo.last_mut().unwrap().1 = i
                    } else {
                        self.anchor = i
                    }
                }
                return result;
            }
            "enter" if multi && shift => return self.replace(s, "\n", limit, multi, false),
            "space" if !ctrl => return self.replace(s, " ", limit, multi, true),
            _ if !ctrl && key.chars().count() == 1 => {
                return self.replace(s, key, limit, multi, true);
            }
            _ => {}
        }
        false
    }
}

pub struct TextArea {
    pub r: Box2,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub size: f32,
    lines: Vec<(f32, Vec<(usize, f32)>)>,
}
impl TextArea {
    fn index(&self, q: P) -> usize {
        let (_, stops) = self
            .lines
            .iter()
            .min_by(|a, b| (a.0 - q.y).abs().total_cmp(&(b.0 - q.y).abs()))
            .unwrap();
        stops
            .iter()
            .min_by(|a, b| (a.1 - q.x).abs().total_cmp(&(b.1 - q.x).abs()))
            .unwrap()
            .0
    }
}

impl Editor {
    const INSET: f32 = 2.;

    // A resting value and an empty editor share the first glyph origin.
    pub fn preview(c: &mut Canvas, r: Box2, s: &str, h: f32, hint: &str) {
        let line = r.part(Self::INSET, 0., r.w - Self::INSET, r.h);
        if s.is_empty() {
            c.caption(line, hint, h, DIM)
        } else {
            c.caption(line, s, h, WHITE)
        }
    }

    pub fn draw(&self, c: &mut Canvas, r: Box2, s: &str, h: f32, hint: &str) {
        if r.w <= 4. || r.h < 5. {
            return;
        }
        let r = c.clips.last().map_or(r, |clip| clip.crop(r));
        if r.w < 5. || r.h < 5. {
            return;
        }
        let caret = if s.is_char_boundary(self.caret) {
            self.caret
        } else {
            s.len()
        };
        let step = (h * 1.5).round();
        let count = ((r.h / step).floor() as usize).max(1);
        let current = line(s, caret);
        let mut top = self.top.get();
        if !s.is_char_boundary(top) || top > 0 && s.as_bytes()[top - 1] != b'\n' {
            top = 0;
        }
        if !self.scrolled.get() {
            if current.start < top {
                top = current.start
            } else if s[top..current.start].matches('\n').take(count).count() >= count {
                top = s[..current.start]
                    .match_indices('\n')
                    .rev()
                    .nth(count - 1)
                    .map_or(0, |(i, _)| i + 1);
            }
        }
        self.top.set(top);
        let mut area = TextArea {
            r,
            size: h,
            lines: Vec::new(),
        };
        c.clip(r);
        let mut base = top;
        let range = self.range();
        for (row, content) in s[top..].split('\n').take(count).enumerate() {
            let end = base + content.len();
            let y = if count == 1 {
                r.y + r.h * 0.5
            } else {
                r.y + (row as f32 + 0.5) * step
            };
            let mut start = base;
            if current.start == base {
                let prev = self.start.get();
                if prev >= base && prev <= caret && s.is_char_boundary(prev) {
                    start = prev
                }
                let mut used = 0.;
                for (j, g) in s[start..caret].grapheme_indices(true).rev() {
                    used += crate::panel_kit::width(g, h);
                    if used > r.w - 6. {
                        start += j + g.len();
                        break;
                    }
                }
                if caret == end && start > base && used < r.w - 12. {
                    for (j, g) in s[base..start].grapheme_indices(true).rev() {
                        used += crate::panel_kit::width(g, h);
                        if used > r.w - 6. {
                            break;
                        }
                        start = base + j;
                    }
                }
                self.start.set(start);
            }
            let mut x = r.x + Self::INSET;
            let mut stops = vec![(start, x)];
            for (j, g) in s[start..end].grapheme_indices(true) {
                x += crate::panel_kit::width(g, h);
                stops.push((start + j + g.len(), x));
                if x > r.end().x + 2. {
                    break;
                }
            }
            let last = stops.last().unwrap().0;
            // Use the same shaped glyph advances as Ink for kerning and ligatures.
            if start < last {
                let slice = &s[start..last];
                let mut cache = self.shaped.borrow_mut();
                if !cache.contains_key(slice) {
                    if cache.len() >= 48 {
                        cache.clear()
                    }
                    let face = rustybuzz::Face::from_slice(FACE, 0).unwrap();
                    let mut buf = rustybuzz::UnicodeBuffer::new();
                    buf.push_str(slice);
                    buf.guess_segment_properties();
                    let run = rustybuzz::shape(&face, &[], buf);
                    let mut advances = vec![0.; stops.len()];
                    for (info, glyph) in run.glyph_infos().iter().zip(run.glyph_positions()) {
                        let j = stops
                            .partition_point(|(i, _)| *i <= start + info.cluster as usize)
                            .saturating_sub(1);
                        advances[j] += glyph.x_advance as f32 / face.units_per_em() as f32;
                    }
                    for j in (1..advances.len() - 1).rev() {
                        if advances[j] == 0. {
                            let k = (0..j).rev().find(|&k| advances[k] > 0.).unwrap_or(0);
                            let each = advances[k] / (j - k + 1) as f32;
                            advances[k..=j].fill(each)
                        }
                    }
                    cache.insert(slice.into(), advances);
                }
                x = r.x + Self::INSET;
                for ((_, at), advance) in stops.iter_mut().zip(&cache[slice]) {
                    *at = x;
                    x += advance * h;
                }
            }
            // Shaping can widen the run beyond the initial advance estimate.
            // Scroll the text and pointer stops together, keeping the caret inside.
            if current.start == base
                && let Some((_, cx)) = stops.iter().find(|(i, _)| *i >= caret)
            {
                let overflow = (*cx - r.end().x + 2.).max(0.);
                if overflow > 0. {
                    for (_, at) in &mut stops {
                        *at -= overflow;
                    }
                    x -= overflow;
                }
            }
            let pos = |i: usize| stops.iter().find(|(k, _)| *k >= i).map_or(x, |(_, x)| *x);
            let a = pos(range.start);
            let b = pos(range.end);
            if b > a {
                c.fill(rect(a, y - h * 0.69, b - a, h * 1.38), 2., 0x275953)
            }
            if s.is_empty() {
                let line = if count == 1 {
                    r
                } else {
                    r.part(0., 0., r.w, step)
                };
                Self::preview(c, line, s, h, hint)
            } else {
                c.text(p(stops[0].1, y - h * 0.575), &s[start..last], h, WHITE)
            }
            // Browser fields paint their own caret over the canvas.
            #[cfg(not(target_arch = "wasm32"))]
            if current.start == base {
                let at = pos(caret).min(r.end().x - 1.5);
                c.line(p(at, y - h * 0.6), p(at, y + h * 0.6), 1.5, MINT);
            }
            area.lines.push((y, stops));
            base = end + 1;
        }
        c.pop();
        c.text_area = Some(area);
    }
}
impl crate::input::Field {
    pub fn multiline(&self) -> bool {
        if self.key == "nodeauth" {
            return false;
        }
        matches!(
            self.key.as_str(),
            "project" | "script" | "models" | "output" | "schedule" | "input" | "lease" | "clock"
        ) || self.text.contains('\n')
    }
}
impl Studio {
    pub fn commit_text(&mut self, t: &str) {
        if let Some(m) = &mut self.selector {
            m.editor.replace(&mut m.query, t, 96, false, false);
            m.filter();
            return;
        }
        if let Some(m) = &self.palette {
            if !m.editing && !m.reset_all {
                self.palette_insert(t)
            }
        } else if let Some(f) = &mut self.field {
            let multi = f.multiline();
            f.editor.replace(&mut f.text, t, usize::MAX, multi, false);
        } else if let Some(m) = &mut self.picker {
            m.append(t)
        } else if self.browser.editing {
            self.browser
                .editor
                .replace(&mut self.browser.filter.query, t, 96, false, false);
            self.refresh_library();
        }
    }
    pub fn scroll_text(&self, q: P, dy: f32) -> bool {
        let Some(f) = &self.field else { return false };
        let Some(area) = &self.canvas.text_area else {
            return false;
        };
        if !area.r.has(q) || !f.multiline() {
            return false;
        }
        let mut pos = f.editor.top.get().min(f.text.len());
        if !f.text.is_char_boundary(pos) {
            return true;
        }
        for _ in 0..(dy.abs() / 22.).ceil().min(30.) as usize {
            if dy > 0. {
                pos = line(&f.text, pos.saturating_sub(1)).start
            } else if let Some(n) = f.text[pos..].find('\n') {
                pos += n + 1;
            }
        }
        f.editor.top.set(pos);
        f.editor.scrolled.set(true);
        true
    }
    pub fn active_text(&mut self) -> Option<(&mut Editor, &str)> {
        if let Some(m) = &mut self.selector {
            return Some((&mut m.editor, &m.query));
        }
        if let Some(m) = &mut self.palette {
            return (!m.editing && !m.reset_all).then_some((&mut m.editor, m.query.as_str()));
        }
        if let Some(f) = &mut self.field {
            return Some((&mut f.editor, &f.text));
        }
        if let Some(m) = &mut self.picker {
            return Some((&mut m.editor, &m.filter.query));
        }
        self.browser
            .editing
            .then_some((&mut self.browser.editor, self.browser.filter.query.as_str()))
    }
    pub fn text_pointer(&mut self, q: P, down: bool) -> bool {
        let Some(area) = &self.canvas.text_area else {
            return false;
        };
        if self.popup.is_some() || down && !area.r.has(q) {
            return false;
        }
        let i = area.index(q);
        if let Some(m) = &mut self.palette {
            m.typing = true;
        }
        if self.selector.is_some() {
            self.focus = "ref:search".into()
        }
        if self.picker.is_some() {
            self.focus = "pick:search".into();
        }
        let extend = !down || self.multi;
        let double =
            down && self.last_click.1 == "edit:text" && self.time - self.last_click.0 < 0.35;
        let Some((ed, s)) = self.active_text() else {
            return false;
        };
        if !s.is_char_boundary(i) {
            return false;
        }
        if double {
            if let Some((start, word)) = s
                .split_word_bound_indices()
                .find(|(a, w)| i >= *a && (i < *a + w.len() || i == s.len() && i == *a + w.len()))
            {
                ed.place(start, false);
                ed.place(start + word.len(), true);
            }
        } else {
            ed.place(i, extend)
        }
        if down {
            self.last_click = (
                self.time,
                if double {
                    String::new()
                } else {
                    "edit:text".into()
                },
            );
            self.text_drag = (!double).then_some(q);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(target_os = "windows")]
    fn clipboard_shortcuts_only_change_selected_text() {
        let mut s = Studio::new();
        s.begin("name", "Name", "Blue stage".into());
        s.key("end", false);
        s.key_event("arrowleft", true, true, false, false);
        s.key("c", true);
        assert_eq!(crate::bridge::paste().as_deref(), Some("stage"));
        assert_eq!(s.field.as_ref().unwrap().text, "Blue stage");
        s.key("x", true);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue ");
        s.key("v", true);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue stage");
        s.key("a", true);
        s.key_event("insert", false, true, false, false);
        assert_eq!(s.field.as_ref().unwrap().text, "stage");
        s.key("z", true);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue stage");
        assert!(s.undo.is_empty());
    }
    #[test]
    fn word_selection_unicode_deletion_and_local_history() {
        let mut s = Studio::new();
        let before = s.doc.project.clone();
        s.begin("name", "Name", "Blue stage".into());
        s.key("end", false);
        s.key_event("arrowleft", true, true, false, false);
        s.commit_text("cafe\u{301}👩‍💻");
        s.key("backspace", false);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue cafe\u{301}");
        s.key("backspace", false);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue caf");
        s.key("z", true);
        s.key("z", true);
        s.key("z", true);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue stage");
        s.key_event("z", true, true, false, false);
        s.key("y", true);
        assert_eq!(s.field.as_ref().unwrap().text, "Blue cafe\u{301}");
        s.key("home", false);
        s.key("delete", true);
        assert_eq!(s.field.as_ref().unwrap().text, "cafe\u{301}");
        s.key("escape", false);
        assert!(s.undo.is_empty());
        assert_eq!(s.doc.project, before);
    }
    #[test]
    fn drag_and_shift_click_use_visible_caret_positions() {
        let mut s = Studio::new();
        s.begin("name", "Name", "Alpha Beta".into());
        s.frame(p(1400., 900.));
        let (y, stops) = &s.canvas.text_area.as_ref().unwrap().lines[0];
        let (a, b) = (p(stops[0].1, *y), p(stops[5].1, *y));
        s.down(a, false);
        s.motion(b);
        s.up(b);
        assert_eq!(s.field.as_ref().unwrap().editor.range(), 0..5);
        s.key("x", false);
        assert_eq!(s.field.as_ref().unwrap().text, "x Beta");
        s.key("z", true);
        s.key("home", false);
        s.time += 0.6;
        s.multi = true;
        s.down(b, false);
        s.up(b);
        assert_eq!(s.field.as_ref().unwrap().editor.range(), 0..5);
        s.multi = false;
        s.time += 0.6;
        for _ in 0..2 {
            s.down(a, false);
            s.up(a)
        }
        assert_eq!(s.field.as_ref().unwrap().editor.range(), 0..5);
    }
    #[test]
    fn multiline_paste_navigation_and_long_line_scrolling() {
        let mut s = Studio::new();
        s.begin("script", "Script", "".into());
        s.commit_text("abc\r\ndef");
        s.key("arrowup", false);
        s.key_event("enter", false, true, false, false);
        assert_eq!(s.field.as_ref().unwrap().text, "abc\n\ndef");
        s.key("a", true);
        s.commit_text(&"W".repeat(300));
        s.frame(p(1400., 900.));
        let area = s.canvas.text_area.as_ref().unwrap();
        assert!(area.lines[0].1[0].0 > 0);
        assert!(area.lines[0].1.last().unwrap().1 <= area.r.end().x);
        s.key("home", true);
        s.frame(p(1400., 900.));
        assert_eq!(s.canvas.text_area.as_ref().unwrap().lines[0].1[0].0, 0);
    }
    #[test]
    fn library_hint_keeps_its_glyph_origin_and_style_on_focus() {
        let mut s = Studio::new();
        let size = p(1440., 900.);
        let hint = |s: &Studio| {
            s.canvas
                .ops
                .iter()
                .find_map(|op| match op {
                    Shape::Text(at, t, h, color, weight) if t == "Find a Block…" => {
                        Some((*at, *h, *color, *weight))
                    }
                    _ => None,
                })
                .unwrap()
        };
        s.frame(size);
        let idle = hint(&s);
        s.action("field:query");
        s.frame(size);
        assert_eq!(hint(&s), idle);
        let (y, stops) = &s.canvas.text_area.as_ref().unwrap().lines[0];
        assert_eq!(idle.0.x, stops[0].1);
        assert!((idle.0.y + idle.1 * 0.575 - y).abs() < 0.001);
        s.commit_text("x");
        s.key("backspace", false);
        s.frame(size);
        assert_eq!(hint(&s), idle);
    }

    #[test]
    fn library_and_palette_edit_the_middle_and_refresh_matches() {
        let mut s = Studio::new();
        s.action("field:query");
        s.commit_text("Dim clor");
        s.key("home", false);
        s.key("arrowright", true);
        s.key("arrowright", false);
        s.key("o", false);
        assert_eq!(s.browser.filter.query, "Dim color");
        s.key("escape", false);
        s.open_palette(false);
        s.commit_text("fit stage");
        s.key_event("arrowleft", true, true, false, false);
        s.commit_text("stack");
        assert_eq!(s.palette.as_ref().unwrap().query, "fit stack");
        s.key("z", true);
        assert_eq!(s.palette.as_ref().unwrap().query, "fit stage");
    }
}
