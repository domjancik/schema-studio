//! Shared Block catalog search. Only rescore when text, category or target changes.
use crate::{ports::Ports, *};
use std::sync::OnceLock;
mod personal;
mod shelf;
#[cfg(test)]
#[path = "browser/tests.rs"]
mod shelf_tests;
pub use shelf::Source;

#[derive(Clone, Default)]
pub struct Filter {
    pub source: Source,
    order: Vec<String>,
    pub query: String,
    pub category: String,
    pub tag: String,
}

struct Entry {
    key: &'static str,
    group: &'static str,
    tags: BTreeSet<&'static str>,
    aliases: Vec<String>,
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
                let string = |k: &str| b.info.get(k).and_then(Value::as_str);
                let terms = |k: &str| {
                    b.info
                        .get(k)
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .filter(|s| !s.is_empty())
                };
                let group = string("category").unwrap_or_default();
                let tags = terms("tags").filter(|&tag| tag != group).collect();
                let mut aliases = terms("keywords").map(str::to_lowercase).collect::<Vec<_>>();
                // These single-mode replacements have no mode keywords in the catalog.
                for old in [
                    "Create.Value.Controller.Value",
                    "Create.Value.Distance",
                    "Global.Set.Color",
                    "Create.Value.Expression",
                ] {
                    if select_block::canonical(old) == key {
                        aliases.push(old.to_lowercase());
                    }
                }
                let words = name
                    .split_whitespace()
                    .chain(path.split('.'))
                    .chain(aliases.iter().flat_map(|s| s.split_whitespace()))
                    .map(str::to_string)
                    .collect();
                Entry {
                    key,
                    group,
                    tags,
                    aliases,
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
        if select_block::preset(self.key, q).is_some() {
            return Some(0);
        }
        if self.aliases.iter().any(|alias| alias == q) {
            return Some(1);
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
            if (!self.category.is_empty() && item.group != self.category)
                || (!self.tag.is_empty() && !item.tags.contains(self.tag.as_str()))
            {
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
                    "Create.Value.LFO" | "Modify.Value.Map" => 0,
                    "Create.Value" | "Combine.Multiply" => 1,
                    "Create.Color" | "Modify.Color.Dim" => 2,
                    "Spatial.Axis" | "Convert.Value.ToColor" => 3,
                    _ => 4,
                }
            }
            if self.source != Source::All {
                let Some(pos) = self.order.iter().position(|key| key == k) else {
                    continue;
                };
                if self.source == Source::Suggested
                    && target.is_some_and(|t| t.warning(Ports::get(k)).is_some())
                {
                    continue;
                }
                results.push(((rank, 0, pos), k))
            } else {
                results.push(((rank, group, common), k))
            }
        }
        results.sort_by_key(|r| r.0);
        results.into_iter().map(|r| r.1).collect()
    }
}

pub struct Browser {
    personal: personal::Personal,
    ranked_for: Option<(String, usize, u64)>,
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
            personal: personal::Personal::load(),
            ranked_for: None,
            choices: filter.matches(None),
            filter,
            editing: false,
        }
    }
}

pub fn category_button(c: &mut Canvas, b: Box2, filter: &Filter, key: &str) {
    let split = (b.w * 0.54).floor();
    let left = b.part(0., 0., split - 3., b.h);
    let (name, icon) = filter.source.label();
    let active = filter.source != Source::All;
    let tone = if active { MINT } else { DIM };
    c.outline(
        left,
        6.,
        if active { 0x203d3d } else { 0x182333 },
        if left.has(c.at) { MINT } else { EDGE },
    );
    c.icon(left.at() + p(8., 7.), icon, 15., tone);
    c.label(
        left.part(26., 0., left.w - 44., left.h),
        name,
        if left.w < 125. { 11.7 } else { 12.8 },
        tone,
    );
    c.icon(left.at() + p(left.w - 20., 7.), "chevron-down", 15., tone);
    c.hit(
        left,
        if key.starts_with("pick:") {
            "pick:sources"
        } else {
            "shelf:list"
        },
        "Favorites, recent, suggestions and project palettes",
    );
    let b = b.part(split + 3., 0., b.w - split - 3., b.h);
    let all = filter.category.is_empty() && filter.tag.is_empty();
    let label = match (filter.category.as_str(), filter.tag.as_str()) {
        ("", "") => "Filters".to_owned(),
        (verb, "") => verb.into(),
        ("", tag) => tag.into(),
        (verb, tag) => format!("{verb} · {tag}"),
    };
    let col = if all { DIM } else { MINT };
    c.outline(
        b,
        6.,
        if all { 0x182333 } else { 0x203d3d },
        if b.has(c.at) { MINT } else { EDGE },
    );
    let combined = !filter.category.is_empty() && !filter.tag.is_empty();
    if combined && b.w < 185. {
        c.caption(b.part(8., 0., b.w - 25., 14.), &filter.category, 10.5, col);
        c.caption(b.part(8., 13., b.w - 25., 15.), &filter.tag, 11.2, WHITE);
    } else {
        let icon = b.w >= 126. || all;
        if icon {
            c.icon(
                b.at() + p(8., 7.),
                crate::menu::category(&filter.category),
                15.,
                col,
            );
        }
        let start = if icon { 26. } else { 8. };
        c.caption(b.part(start, 0., b.w - start - 19., b.h), &label, 12., col);
    }
    c.icon(b.at() + p(b.w - 19., 7.), "chevron-down", 14., col);
    c.hit(b, key, format!("Filter Blocks · {label}"));
}

impl Browser {
    pub fn bookmark_button(&self, c: &mut Canvas, r: Box2, k: &str, prefix: &str) {
        let on = self.personal.favorites.iter().any(|key| key == k);
        let tone = if on {
            GOLD
        } else if r.has(c.at) {
            MINT
        } else {
            MUTED
        };
        c.icon(r.at() + p(7., 11.), "bookmark", 15., tone);
        c.hit(
            r,
            format!("{prefix}:star:{k}"),
            format!(
                "{} · {}",
                if on {
                    "Remove favorite"
                } else {
                    "Add favorite"
                },
                title(k)
            ),
        )
    }
}
impl Studio {
    pub fn refresh_suggestions(&mut self) {
        if self.browser.filter.source == Source::Suggested
            && !self.browser.ranked_for.as_ref().is_some_and(|(f, l, n)| {
                f == &self.doc.fixture && *l == self.doc.layer && *n == self.doc.selection
            })
        {
            self.refresh_library()
        }
    }
    pub fn refresh_library(&mut self) {
        self.browser.ranked_for = (self.browser.filter.source == Source::Suggested)
            .then(|| (self.doc.fixture.clone(), self.doc.layer, self.doc.selection));
        self.browser
            .filter
            .sync(&self.doc, &self.browser.personal, None);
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
        self.filter_page(key, 0)
    }
    pub fn filter_page(&mut self, key: &str, page: usize) {
        let mut groups = BTreeMap::new();
        let mut tags = BTreeMap::new();
        let current = self
            .picker
            .as_ref()
            .map_or(&self.browser.filter, |m| &m.filter);
        for item in index() {
            let in_source =
                current.source == Source::All || current.order.iter().any(|id| id == item.key);
            if !in_source {
                continue;
            }
            if current.tag.is_empty() || item.tags.contains(current.tag.as_str()) {
                *groups.entry(item.group).or_insert(0usize) += 1;
            }
            for tag in &item.tags {
                let count = tags.entry(*tag).or_insert(0usize);
                if current.category.is_empty() || current.category == item.group {
                    *count += 1
                }
            }
        }
        let mut rows = vec![
            ("category:".into(), "All verbs".into()),
            ("tag:".into(), "All tags".into()),
        ];
        for name in ["Create", "Modify", "Combine", "Action"] {
            let count = groups.get(name).copied().unwrap_or(0);
            rows.push((format!("category:{name}"), format!("{name}   {count}")));
        }
        let limit = (((self.size.y - 40.) / 35.) as usize)
            .saturating_sub(4)
            .max(1)
            * 2;
        let pages = tags.len().div_ceil(limit).max(1);
        let page = page.min(pages - 1);
        rows.extend(
            tags.into_iter()
                .skip(page * limit)
                .take(limit)
                .map(|(name, count)| (format!("tag:{name}"), format!("{name}   {count}"))),
        );
        if pages > 1 {
            rows.push((
                format!("tagpage:{}", (page + pages - 1) % pages),
                "Previous".into(),
            ));
            rows.push((
                format!("tagpage:{}", (page + 1) % pages),
                format!("Next · {}/{}", page + 1, pages),
            ));
        }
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
        let size = p((self.size.x - 16.).min(406.), 22. + rows as f32 * 35.);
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
                7. + (i / 2) as f32 * 35. + if i >= 6 { 8. } else { 0. },
                stride - 2.,
                30.,
            );
            let selected = k.strip_prefix("category:") == Some(current.category.as_str())
                || k.strip_prefix("tag:") == Some(current.tag.as_str());
            if i == 6 {
                c.fill(b.part(12., 115., b.w - 24., 1.), 0., EDGE);
            }
            if selected || a.has(self.at) {
                c.fill(a, 5., if selected { 0x203d3d } else { HOVER })
            }
            let (label, count) = name.split_once("   ").unwrap_or((name, ""));
            let symbol = if k.starts_with("tag:") {
                if selected { "check" } else { "filter" }
            } else if k.starts_with("tagpage:") {
                "chevron-right"
            } else {
                crate::menu::category(k.strip_prefix("category:").unwrap_or(""))
            };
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
            ..Default::default()
        }
        .matches(None)
    }
    #[test]
    fn catalog_rank_handles_aliases_missing_letters_and_typos() {
        for (q, k) in [
            ("Create.Value", "Create.Value"),
            ("oscIlator", "Create.Value.LFO"),
            ("oscltr", "Create.Value.LFO"),
            ("mp rng", "Modify.Value.Map"),
            ("map rnage", "Modify.Value.Map"),
            ("Modify.Value.MapTo", "Modify.Value.Map"),
            ("Create.Value.Expression", "Script.Value"),
            ("Create.Color.Flash.BPM", "Create.Color.Flash"),
            ("Create.Rotation.XYZ", "Create.Rotation"),
            ("solid color", "Create.Color"),
            ("mltply", "Combine.Multiply"),
        ] {
            assert_eq!(find(q, "").first(), Some(&k), "{q}");
        }
        assert!(find("oscilator", "Modify").is_empty());
        assert_eq!(find("oscilator", "Create")[0], "Create.Value.LFO");
    }
    #[test]
    fn tags_intersect_verbs_and_presets_are_searchable() {
        let mut s = Studio::new();
        s.action("category:Modify");
        s.action("tag:Value");
        assert!(!s.browser.choices.is_empty());
        for k in &s.browser.choices {
            let entry = index().iter().find(|e| e.key == *k).unwrap();
            assert!(entry.tags.contains("Value") && entry.group == "Modify");
        }
        s.action("category:");
        assert_eq!(s.browser.filter.tag, "Value");
        s.action("tag:");
        assert_eq!(s.browser.choices.len(), index().len());
        assert_eq!(find("crossfade", "Combine")[0], select_block::SELECT);
        assert_eq!(find("Pick.Group", "Combine")[0], select_block::SWITCH);
        for key in [
            "Create.Value.Counter",
            "Create.Value.FixtureIndex",
            "Create.Value.Clock",
            "Create.Value.Audio.BPM",
            "Create.Value.Controller.Index",
        ] {
            assert!(s.browser.choices.contains(&key), "{key}");
        }
    }
    #[test]
    fn every_block_belongs_to_one_category() {
        let groups = index().iter().map(|e| e.group).collect::<BTreeSet<_>>();
        assert_eq!(
            groups,
            BTreeSet::from(["Create", "Modify", "Combine", "Action"])
        );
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
