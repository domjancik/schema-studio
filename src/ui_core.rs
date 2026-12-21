//! Host- and engine-independent primitives. Can be built directly with rustc.
#[path = "precision.rs"]
pub mod precision;
#[path = "interaction.rs"]
pub mod interaction;
#[path = "workspace.rs"]
pub mod workspace;
use std::collections::BTreeMap;
/// A result is only valid for the document revision and target it sampled.
pub struct Preview<K, V> {
    pub revision: u64,
    pub target: K,
    pub value: V,
}
impl<K: PartialEq, V> Preview<K, V> {
    pub fn get(&self, revision: u64, target: &K) -> Option<&V> {
        (self.revision == revision && &self.target == target).then_some(&self.value)
    }
}
pub struct Trail<T> {
    back: Vec<T>,
    forward: Vec<T>,
}
impl<T> Default for Trail<T> {
    fn default() -> Self {
        Self {
            back: vec![],
            forward: vec![],
        }
    }
}
impl<T> Trail<T> {
    pub fn visit(&mut self, previous: T) {
        if self.back.len() >= 64 {
            self.back.remove(0);
        }
        self.back.push(previous);
        self.forward.clear()
    }
    pub fn go(&mut self, current: T, forward: bool) -> Option<T> {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        let target = from.pop()?;
        to.push(current);
        Some(target)
    }
}
#[derive(Default)]
pub struct Windows<K: Ord> {
    pub transient: BTreeMap<K, (K, String)>,
}
impl<K: Copy + Ord> Windows<K> {
    pub fn remember(&mut self, child: K, parent: K, control: String) {
        self.transient.insert(child, (parent, control));
    }
    pub fn keep(&mut self, id: K) {
        self.transient.remove(&id);
    }
    pub fn reuse(&self, source: K, candidates: impl Iterator<Item = (K, bool)>) -> Option<K> {
        candidates
            .filter(|&(id, available)| id != source && available)
            .map(|v| v.0)
            .next()
    }
}
/// Returns the closest centre in a directional cone, preferring aligned rows.
pub fn spatial(
    origin: [f32; 2],
    direction: [f32; 2],
    items: impl Iterator<Item = (usize, [f32; 2])>,
) -> Option<usize> {
    items
        .filter_map(|(i, [x, y])| {
            let (x, y) = (x - origin[0], y - origin[1]);
            let forward = x * direction[0] + y * direction[1];
            let off = (x * direction[1] - y * direction[0]).abs();
            (forward > 0.5).then_some((i, forward + off * 2.5 + off * off / forward.max(1.)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|s| s.0)
}
/// Half-open resources on one output. The host supplies capacity and identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub len: usize,
}
impl Span {
    pub fn end(self) -> usize {
        self.start.saturating_add(self.len)
    }
    pub fn overlap(self, b: Self) -> Option<Self> {
        let start = self.start.max(b.start);
        let len = self.end().min(b.end()).saturating_sub(start);
        (len > 0).then_some(Self { start, len })
    }
    pub fn available(
        mut self,
        occupied: &[Self],
        limit: usize,
        align: Option<usize>,
    ) -> Option<Self> {
        let align_up = |a: usize| match align {
            Some(cap) if cap > 0 && a % cap + self.len > cap => a.next_multiple_of(cap),
            _ => a,
        };
        if align.is_some_and(|cap| cap < self.len) {
            return None;
        }
        self.start = align_up(self.start);
        for b in occupied {
            if self.end() <= b.start {
                break;
            }
            if self.overlap(*b).is_some() {
                self.start = align_up(b.end());
            }
        }
        (self.end() <= limit).then_some(self)
    }
}
/// Keep fixed spans first, then keep valid requests in document order. Move
/// only conflicting requests, reserving every unaffected span before search.
pub fn distribute(requests: &[(Span, bool)], limit: usize) -> Option<Vec<Span>> {
    let mut out: Vec<_> = requests.iter().map(|r| r.0).collect();
    let mut occupied = vec![];
    let mut displaced = vec![];
    for fixed in [true, false] {
        for (i, &(s, locked)) in requests.iter().enumerate().filter(|(_, r)| r.1 == fixed) {
            if s.end() <= limit && occupied.iter().all(|b| s.overlap(*b).is_none()) {
                occupied.push(s)
            } else if locked {
                return None;
            } else {
                displaced.push(i)
            }
        }
    }
    for i in displaced {
        occupied.sort_by_key(|s| s.start);
        let s = out[i];
        out[i] = s
            .available(&occupied, limit, None)
            .or_else(|| Span { start: 0, ..s }.available(&occupied, limit, None))?;
        occupied.push(out[i]);
    }
    Some(out)
}
