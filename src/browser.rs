//! Shared Block catalog search. Only rescore when text, category or target changes.
use crate::{ports::Ports, *};
use std::sync::OnceLock;

#[derive(Clone, Default)]
pub struct Filter {
    pub query: String,
    pub category: String,
}

struct Entry {
    key: &'static str,
    group: &'static str,
    name: String,
    path: String,
    words: Vec<String>,
}

fn index() -> &'static [Entry] {
    static INDEX: OnceLock<Vec<Entry>> = OnceLock::new();
    INDEX.get_or_init(|| {
        scenic::catalog()
            .iter()
            .map(|b| {
                let key = b.key;
                let name = title(key).to_lowercase();
                let path = key.to_lowercase();
                let group = if key.starts_with("S.Pong.") {
                    "Pong"
                } else {
                    key.split('.').next().unwrap_or(key)
                };
                let words = name
                    .split_whitespace()
                    .chain(path.split('.'))
                    .map(str::to_string)
                    .collect();
                Entry {
                    key,
                    group,
                    name,
                    path,
                    words,
                }
            })
            .collect()
    })
}

// Restricted Damerau-Levenshtein, including adjacent transpositions.
pub(crate) fn edits(a: &str, b: &str, limit: usize) -> bool {
    if a.len().abs_diff(b.len()) > limit || !a.is_ascii() || !b.is_ascii() {
        return false;
    }
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut prev2 = vec![0; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut row = prev2.clone();
    for (i, &x) in a.iter().enumerate() {
        row[0] = i + 1;
        for (j, &y) in b.iter().enumerate() {
            let mut v = (prev[j] + usize::from(x != y)).min(1 + row[j].min(prev[j + 1]));
            if i > 0 && j > 0 && a[i - 1] == y && b[j - 1] == x {
                v = v.min(prev2[j - 1] + 1)
            }
            row[j + 1] = v;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut row);
    }
    prev[b.len()] <= limit
}
pub(crate) fn subsequence(q: &str, s: &str) -> Option<usize> {
    let mut rest = s;
    let mut gaps = 0;
    for (i, ch) in q.chars().enumerate() {
        let pos = rest.find(ch)?;
        if i > 0 {
            gaps += pos
        }
        rest = &rest[pos + ch.len_utf8()..];
    }
    (gaps <= q.len() * 3).then_some(gaps)
}
impl Entry {
    fn score(&self, q: &str) -> Option<usize> {
        if q.is_empty() || self.name == q || self.path == q {
            return Some(0);
        }
        let mut score = 0;
        for token in q.split_whitespace() {
            score += if self.name.starts_with(token) || self.path.starts_with(token) {
                1
            } else if self.words.iter().any(|s| s.starts_with(token)) {
                2
            } else if self.name.contains(token) || self.path.contains(token) {
                3
            } else if token.len() >= 4
                && self
                    .words
                    .iter()
                    .any(|s| edits(token, s, if token.len() >= 8 { 2 } else { 1 }))
            {
                5
            } else if token.len() >= 2 {
                8 + [&self.name, &self.path]
                    .into_iter()
                    .filter_map(|s| subsequence(token, s))
                    .min()?
            } else {
                return None;
            };
        }
        Some(score)
    }
}
impl Filter {
    pub fn matches(&self, target: Option<&Target>) -> Vec<&'static str> {
        let q = self.query.trim().to_lowercase();
        let mut results = Vec::new();
        for item in index() {
            if !self.category.is_empty() && item.group != self.category {
                continue;
            }
            let Some(rank) = item.score(&q) else { continue };
            let k = item.key;
            let mut group = 0;
            let mut common = 0;
            if let Some(t) = target {
                let ports = Ports::get(k);
                group = if t.replace {
                    let old = t.receiver.unwrap();
                    u8::from(old.input != ports.input) + 2 * u8::from(old.output != ports.output)
                } else if t.slot.wrap && ports.input.is_none() {
                    3
                } else if t.warning(ports).is_some() {
                    2
                } else if !t.slot.wrap && ports.input.is_some() {
                    1
                } else {
                    0
                };
                common = match k {
                    "Create.Value.LFO" | "Modify.Value.MapTo" => 0,
                    "Create.Value" | "Combine.Multiply" => 1,
                    "Create.Color" | "Modify.Color.Dim" => 2,
                    "Spatial.Axis" | "Convert.Value.ToColor" => 3,
                    _ => 4,
                }
            }
            results.push(((rank, group, common), k))
        }
        results.sort_by_key(|r| r.0);
        results.into_iter().map(|r| r.1).collect()
    }
}

pub struct Browser {
    pub editor: crate::text_edit::Editor,
    pub filter: Filter,
    pub choices: Vec<&'static str>,
    pub editing: bool,
}
impl Default for Browser {
    fn default() -> Self {
        let filter = Filter::default();
        Self {
            editor: Default::default(),
            choices: filter.matches(None),
            filter,
            editing: false,
        }
    }
}

pub fn category_button(c: &mut Canvas, b: Box2, filter: &Filter, key: &str) {
    let all = filter.category.is_empty();
    let label = if all {
        "All categories"
    } else {
        &filter.category
    };
    let col = if all { DIM } else { MINT };
    c.outline(
        b,
        6.,
        if all { 0x182333 } else { 0x203d3d },
        if b.has(c.at) { MINT } else { EDGE },
    );
    c.icon(
        b.at() + p(9., 7.),
        crate::menu::category(&filter.category),
        15.,
        col,
    );
    c.label(b.part(32., 0., b.w - 60., b.h), label, 12.8, col);
    c.icon(b.at() + p(b.w - 24., 7.), "chevron-down", 15., col);
    c.hit(b, key, format!("Filter Blocks · {label}"));
}

impl Studio {
    pub fn refresh_library(&mut self) {
        self.browser.choices = self.browser.filter.matches(None);
        self.scroll
            .retain(|id, _| self.layout.kind(*id) != Some("Block library"));
    }
    pub fn library_key(&mut self, k: &str, ctrl: bool, shift: bool) -> bool {
        match k {
            "arrowdown" | "enter" if !self.browser.choices.is_empty() => {
                self.browser.editing = false;
                self.focus = format!("add:{}", self.browser.choices[0]);
                if let Some(h) = self.canvas.hits.iter().find(|h| h.key == "field:query") {
                    self.nav.focus = h.pane;
                    self.scroll.insert(h.pane, 0.);
                }
            }
            "escape" | "enter" | "tab" => {
                self.browser.editing = false;
                if k == "tab" {
                    return false;
                }
                self.focus.clear()
            }
            _ => {
                if self.browser.editor.key(
                    &mut self.browser.filter.query,
                    k,
                    ctrl,
                    shift,
                    96,
                    false,
                ) {
                    self.refresh_library()
                }
            }
        }
        true
    }
    pub fn categories(&mut self, key: &str) {
        let mut groups = BTreeMap::new();
        for item in index() {
            *groups.entry(item.group).or_insert(0usize) += 1
        }
        let mut rows = vec![("category:".into(), "All categories".into())];
        rows.extend(
            groups
                .into_iter()
                .map(|(name, count)| (format!("category:{name}"), format!("{name}   {count}"))),
        );
        let pos = self
            .canvas
            .hits
            .iter()
            .find(|h| h.key == key && h.r.has(self.at))
            .map_or(self.at, |h| p(h.r.x, h.r.end().y + 3.));
        self.popup = Some(Popup::new(pos, rows))
    }
    pub fn paint_categories(&self, c: &mut Canvas, menu: &Popup) {
        let rows = menu.rows.len().div_ceil(2);
        let size = p((self.size.x - 16.).min(348.), 14. + rows as f32 * 31.);
        let stride = (size.x - 14.) * 0.5;
        let pos = menu
            .pos
            .min(self.size - size - P::splat(8.))
            .max(P::splat(6.));
        let b = rect(pos.x, pos.y, size.x, size.y);
        let current = self
            .picker
            .as_ref()
            .map_or(&self.browser.filter, |m| &m.filter);
        c.fill(b.shift(p(0., 4.)).inset(-2.), 11., BG);
        c.outline(b, 10., BASE, 0x46627c);
        c.hit(b, "body", "Categories");
        for (i, (k, name)) in menu.rows.iter().enumerate() {
            let a = b.part(
                7. + (i % 2) as f32 * stride,
                7. + (i / 2) as f32 * 31.,
                stride - 2.,
                30.,
            );
            let selected = k.strip_prefix("category:") == Some(current.category.as_str());
            if selected || a.has(self.at) {
                c.fill(a, 5., if selected { 0x203d3d } else { HOVER })
            }
            let (label, count) = name.split_once("   ").unwrap_or((name, ""));
            let symbol = crate::menu::category(k.strip_prefix("category:").unwrap_or(""));
            c.icon(
                a.at() + p(8., 7.5),
                symbol,
                15.,
                if selected || a.has(self.at) {
                    MINT
                } else {
                    DIM
                },
            );
            c.right(
                a.part(a.w - 36., 0., 28., 30.),
                count,
                11.4,
                if selected { MINT } else { MUTED },
            );
            c.caption(
                a.part(30., 0., a.w - if count.is_empty() { 36. } else { 63. }, 30.),
                label,
                12.4,
                if selected { MINT } else { WHITE },
            );
            c.hit(a, format!("menu:{k}"), name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn find(q: &str, category: &str) -> Vec<&'static str> {
        Filter {
            query: q.into(),
            category: category.into(),
        }
        .matches(None)
    }
    #[test]
    fn catalog_rank_handles_aliases_missing_letters_and_typos() {
        for (q, k) in [
            ("Create.Value", "Create.Value"),
            ("oscIlator", "Create.Value.LFO"),
            ("oscltr", "Create.Value.LFO"),
            ("mp rng", "Modify.Value.MapTo"),
            ("map rnage", "Modify.Value.MapTo"),
            ("solid color", "Create.Color"),
            ("mltply", "Combine.Multiply"),
        ] {
            assert_eq!(find(q, "").first(), Some(&k), "{q}");
        }
        assert!(find("oscilator", "Modify").is_empty());
        assert_eq!(find("oscilator", "Create")[0], "Create.Value.LFO");
    }
    #[test]
    fn every_block_belongs_to_one_category() {
        let groups = index().iter().map(|e| e.group).collect::<BTreeSet<_>>();
        let keys = groups
            .into_iter()
            .flat_map(|g| find("", g))
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), scenic::catalog().len());
        assert_eq!(
            keys.into_iter().collect::<BTreeSet<_>>(),
            find("", "").into_iter().collect()
        );
    }
}
