//! UI policy with no renderer, engine, platform or project dependencies.
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default)]
pub struct Reference {
    pub key: String,
    pub title: String,
    pub summary: String,
    pub description: String,
    pub example: String,
    pub input: String,
    pub output: String,
    pub fields: Vec<Parameter>,
}
#[derive(Clone, Debug, Default)]
pub struct Parameter {
    pub key: String,
    pub kind: String,
    pub default: String,
    pub hint: String,
    pub choices: Vec<String>,
}
impl Reference {
    pub fn rank(&self, query: &str) -> Option<usize> {
        let q = query.trim().to_lowercase();
        let title = self.title.to_lowercase();
        if title == q || self.key.to_lowercase() == q {
            return Some(0);
        }
        if title.starts_with(&q) {
            return Some(1);
        }
        let mut data = format!(
            "{} {} {} {} {} {} {}",
            self.key, title, self.summary, self.description, self.input, self.output, self.example
        );
        for f in &self.fields {
            data.push_str(&format!(" {} {} {}", f.key, f.hint, f.choices.join(" ")))
        }
        let data = data.to_lowercase();
        q.split_whitespace()
            .all(|s| data.contains(s))
            .then_some(if title.contains(&q) { 2 } else { 3 })
    }
    pub fn field(&self, key: &str) -> Option<&Parameter> {
        self.fields.iter().find(|f| f.key == key)
    }
}

/// Measure with the host font. Preserve explicit paragraph breaks.
pub fn wrap(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && measure(&format!("{line} {word}")) > width {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ')
            }
            if measure(word) > width {
                for ch in word.chars() {
                    if !line.is_empty() && measure(&format!("{line}{ch}")) > width {
                        out.push(std::mem::take(&mut line))
                    }
                    line.push(ch)
                }
            } else {
                line.push_str(word)
            }
        }
        out.push(line)
    }
    out
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Placement {
    Inline,
    Reuse,
    Split(u8),
    Float,
    Compact,
}
pub struct Space {
    pub inline: bool,
    pub reuse: bool,
    pub compact: bool,
    pub allow_split: bool,
    pub available: [f32; 2],
    pub minimum: [f32; 2],
    pub origin: [f32; 2],
}
impl Space {
    pub fn immediate(inline: bool, compact: bool) -> Option<Placement> {
        if inline {
            Some(Placement::Inline)
        } else if compact {
            Some(Placement::Compact)
        } else {
            None
        }
    }
    /// The opener stays on the near side. Splits never squeeze a pane below minimum.
    pub fn choose(&self) -> Placement {
        if let Some(mode) = Self::immediate(self.inline, self.compact) {
            return mode;
        }
        if self.reuse {
            return Placement::Reuse;
        }
        let [w, h] = self.available;
        let [x, y] = self.minimum;
        if self.allow_split && w >= 2. * x + 8. && h >= y && (w / x >= h / y || h < 2. * y + 8.) {
            return Placement::Split(if self.origin[0] < w / 2. { 1 } else { 0 });
        }
        if self.allow_split && h >= 2. * y + 8. && w >= x {
            return Placement::Split(if self.origin[1] < h / 2. { 3 } else { 2 });
        }
        Placement::Float
    }
}
/// Keep section order and move each entry point ahead of its controls,
/// even when a renderer paints headers last to mask scrolling content.
pub fn focus_order<K: Ord + Copy, T>(entries: impl Iterator<Item = (K, bool, T)>) -> Vec<T> {
    let mut sections = std::collections::BTreeMap::new();
    let mut ordered = Vec::new();
    for (key, entry, item) in entries {
        let n = sections.len();
        let section = *sections.entry(key).or_insert(n);
        ordered.push((section, !entry, item));
    }
    ordered.sort_by_key(|&(section, secondary, _)| (section, secondary));
    ordered.into_iter().map(|(_, _, item)| item).collect()
}

/// A control is addressed by the host's full identity, including its pane and scope.
pub fn cycle<K: Ord + Clone>(
    keys: impl Iterator<Item = K>,
    current: &K,
    reverse: bool,
) -> Option<K> {
    let mut seen = BTreeSet::new();
    let items: Vec<_> = keys.filter(|k| seen.insert(k.clone())).collect();
    let i = next(
        items.len(),
        items.iter().position(|k| k == current),
        reverse,
    )?;
    Some(items[i].clone())
}
pub fn next(len: usize, current: Option<usize>, reverse: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let start = current.filter(|i| *i < len);
    Some(if reverse {
        (start.unwrap_or(0) + len - 1) % len
    } else {
        start.map_or(0, |i| (i + 1) % len)
    })
}
/// Left and right follow the visible row in preorder. Parent and child cross levels.
#[derive(Clone, Copy)]
pub enum Step {
    Parent,
    Child,
    Previous,
    Next,
}
pub fn tree_step<K: Copy + Eq>(nodes: &[(K, Option<K>)], at: K, step: Step) -> Option<K> {
    tree_step_from(nodes, at, step, None)
}
/// Restore the last visited input only when it still belongs to this owner.
pub fn tree_step_from<K: Copy + Eq>(nodes:&[(K,Option<K>)],at:K,step:Step,last:Option<K>)->Option<K>{
    let parent = nodes.iter().find(|n| n.0 == at)?.1;
    match step {
        Step::Parent => parent,
        Step::Child => last.filter(|id| nodes.contains(&(*id,Some(at)))).or_else(||nodes.iter().find(|n| n.1 == Some(at)).map(|n| n.0)),
        Step::Previous | Step::Next => {
            // Parents precede their subtrees in visible Stack order. Popping
            // the path as each subtree ends keeps this linear, even for a
            // deep tree. Keep the previous Block at each depth across gaps.
            let mut path = Vec::new();
            let mut previous = Vec::new();
            let mut target = None;
            for &(id, owner) in nodes {
                while !path.is_empty() && path.last().copied() != owner {
                    path.pop();
                }
                let depth = path.len();
                if target == Some(depth) {
                    return Some(id);
                }
                if id == at {
                    if matches!(step, Step::Previous) {
                        return previous.get(depth).copied();
                    }
                    target = Some(depth);
                }
                if depth == previous.len() {
                    previous.push(id);
                } else {
                    previous[depth] = id;
                }
                path.push(id);
            }
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reusable_reference() {
        let item = Reference {
            title: "Mix".into(),
            fields: vec![Parameter {
                key: "Balance".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(item.rank("mix"), Some(0));
        assert!(item.rank("BALANCE").is_some());
        assert!(item.rank("missing").is_none());
        assert_eq!(
            wrap("one two 123456", 4., |s| s.len() as f32),
            ["one", "two", "1234", "56"]
        );
    }
    #[test]
    fn layout_policy() {
        let mut a = Space {
            available: [960., 500.],
            minimum: [350., 320.],
            origin: [230., 20.],
            inline: false,
            reuse: false,
            compact: false,
            allow_split: true,
        };
        assert_eq!(a.choose(), Placement::Split(1));
        a.available = [420., 880.];
        assert_eq!(a.choose(), Placement::Split(3));
        a.available = [420., 420.];
        assert_eq!(a.choose(), Placement::Float);
        a.reuse = true;
        assert_eq!(a.choose(), Placement::Reuse);
        a.compact = true;
        assert_eq!(a.choose(), Placement::Compact);
        a.inline = true;
        assert_eq!(a.choose(), Placement::Inline);
    }
    #[test]
    fn header_precedes_body_independent_of_paint_order() {
        let items = [
            (8, false, "search"),
            (3, true, "other"),
            (8, true, "guide"),
            (8, false, "clear"),
        ];
        assert_eq!(
            focus_order(items.into_iter()),
            ["guide", "search", "clear", "other"]
        );
    }
    #[test]
    fn row_steps_cross_branches_and_skip_missing_depths() {
        let t = [(0, None), (1, Some(0)), (2, Some(1)), (3, Some(2)),
                 (4, Some(0)), (5, Some(0)), (6, Some(5)), (7, Some(5)), (8, Some(7))];
        for (left, right) in [(1,4), (4,5), (2,6), (6,7), (3,8)] {
            assert_eq!(tree_step(&t, left, Step::Next), Some(right));
            assert_eq!(tree_step(&t, right, Step::Previous), Some(left));
        }
        assert_eq!(tree_step(&t, 3, Step::Previous), None);
        assert_eq!(tree_step(&t, 8, Step::Next), None);
        assert_eq!(tree_step_from(&t, 5, Step::Child, Some(7)), Some(7));
    }
    #[test]
    fn repeated_keys_and_nested_targets() {
        let a = [(1, "x"), (1, "x"), (2, "x")];
        assert_eq!(cycle(a.into_iter(), &a[0], false), Some(a[2]));
        assert_eq!(cycle(a.into_iter(), &a[0], true), Some(a[2]));
        let t = [(0, None), (1, Some(0)), (2, Some(1)), (3, Some(0))];
        assert_eq!(tree_step(&t, 1, Step::Next), Some(3));
        assert_eq!(tree_step(&t, 3, Step::Parent), Some(0));
        assert_eq!(tree_step(&t, 1, Step::Child), Some(2));
        assert_eq!(tree_step(&t, 1, Step::Previous), None);
    }
}
