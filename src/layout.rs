use crate::*;
mod placement;
pub(crate) use placement::Launch;
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Box2 {
    Box2 {
        x,
        y,
        w: w.max(0.),
        h: h.max(0.),
    }
}
impl Box2 {
    pub fn at(self) -> P {
        p(self.x, self.y)
    }
    pub fn size(self) -> P {
        p(self.w, self.h)
    }
    pub fn end(self) -> P {
        self.at() + self.size()
    }
    pub fn center(self) -> P {
        self.at() + self.size() * 0.5
    }
    pub fn inset(self, d: f32) -> Self {
        rect(self.x + d, self.y + d, self.w - d * 2., self.h - d * 2.)
    }
    pub fn shift(self, d: P) -> Self {
        rect(self.x + d.x, self.y + d.y, self.w, self.h)
    }
    pub fn part(self, x: f32, y: f32, w: f32, h: f32) -> Self {
        rect(self.x + x, self.y + y, w, h)
    }
    pub fn has(self, q: P) -> bool {
        q.cmpge(self.at()).all() && q.cmplt(self.end()).all()
    }
    pub fn intersects(self, other: Self) -> bool {
        self.at()
            .max(other.at())
            .cmplt(self.end().min(other.end()))
            .all()
    }
    pub fn crop(self, r: Self) -> Self {
        let a = self.at().max(r.at());
        let b = self.end().min(r.end());
        rect(a.x, a.y, b.x - a.x, b.y - a.y)
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub enum Pane {
    Leaf(u32),
    Pair(bool, f32, Box<Pane>, Box<Pane>),
}
use Pane::*;
fn pair(x: bool, r: f32, a: Pane, b: Pane) -> Pane {
    Pair(x, r, Box::new(a), Box::new(b))
}
impl Pane {
    pub fn first(&self) -> u32 {
        match self {
            Leaf(id) => *id,
            Pair(_, _, a, _) => a.first(),
        }
    }
    fn contains(&self, id: u32) -> bool {
        match self {
            Leaf(i) => id == *i,
            Pair(_, _, a, b) => a.contains(id) || b.contains(id),
        }
    }
    fn minimum(&self, horizontal: bool) -> f32 {
        match self {
            Leaf(_) => {
                if horizontal {
                    168.
                } else {
                    116.
                }
            }
            Pair(x, _, a, b) => {
                let (l, r) = (a.minimum(horizontal), b.minimum(horizontal));
                if *x == horizontal {
                    l + r + 8.
                } else {
                    l.max(r)
                }
            }
        }
    }
    fn visit(&self, q: Box2, id: u64, out: &mut Tiles) {
        match self {
            Leaf(i) => out.panes.push((*i, q)),
            Pair(x, r, a, b) => {
                let length = if *x { q.w } else { q.h };
                let (left_min, right_min) = (a.minimum(*x) + 4., b.minimum(*x) + 4.);
                let k = if left_min + right_min <= length {
                    (length * r).clamp(left_min, length - right_min)
                } else {
                    length * left_min / (left_min + right_min)
                }
                .round();
                let (left, bar, right) = if *x {
                    (
                        q.part(0., 0., k - 4., q.h),
                        q.part(k - 4., 0., 8., q.h),
                        q.part(k + 4., 0., q.w - k - 4., q.h),
                    )
                } else {
                    (
                        q.part(0., 0., q.w, k - 4.),
                        q.part(0., k - 4., q.w, 8.),
                        q.part(0., k + 4., q.w, q.h - k - 4.),
                    )
                };
                out.bars.push((id, *x, q, bar));
                a.visit(left, 2 * id, out);
                b.visit(right, 2 * id + 1, out)
            }
        }
    }
    pub fn adjust(&mut self, n: u64, index: u64, r: f32) {
        if let Pair(_, ratio, a, b) = self {
            if index == n {
                *ratio = r.clamp(0.05, 0.95)
            } else {
                a.adjust(n, index * 2, r);
                b.adjust(n, index * 2 + 1, r)
            }
        }
    }
    fn prune(self, id: u32) -> Option<Self> {
        match self {
            Leaf(j) if id == j => None,
            Leaf(_) => Some(self),
            Pair(x, r, a, b) => match (a.prune(id), b.prune(id)) {
                (Some(a), Some(b)) => Some(pair(x, r, a, b)),
                (a, b) => a.or(b),
            },
        }
    }
    fn insert(&mut self, id: u32, target: u32, side: u8) -> bool {
        match self {
            Leaf(j) if *j == target => {
                let mut a = Leaf(id);
                let mut b = Leaf(target);
                if side % 2 == 1 {
                    std::mem::swap(&mut a, &mut b)
                }
                *self = pair(side < 2, 0.5, a, b);
                true
            }
            Pair(_, _, a, b) => a.insert(id, target, side) || b.insert(id, target, side),
            _ => false,
        }
    }
}
#[derive(Default)]
pub struct Tiles {
    pub float_bounds: BTreeMap<u32, Box2>,
    pub panes: Vec<(u32, Box2)>,
    pub bars: Vec<(u64, bool, Box2, Box2)>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Layout {
    // A presentation override. Saved workspaces always contain the intact tree.
    #[serde(skip)]
    pub maximized: Option<u32>,
    #[serde(default)]
    pub square_blocks: bool,
    #[serde(skip)]
    pub phone: crate::phone::Phone,
    #[serde(default)]
    pub pins: BTreeMap<u32, Pin>,
    #[serde(default)]
    pub views: BTreeMap<u32, crate::fixture_views::FixtureView>,
    pub root: Pane,
    pub items: BTreeMap<u32, String>,
    pub floats: Vec<(u32, Box2)>,
    // The first leaf identifies each split float in the z-order.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub float_trees: BTreeMap<u32, Pane>,
    pub next: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pin {
    pub fixture: String,
    pub layer: usize,
    pub id: u64,
    pub key: String,
    pub behavior: String,
}
impl Pin {
    pub fn target<'a>(&self, d: &'a Doc) -> Option<&'a Node> {
        let l = if self.fixture == DIR {
            &d.project.director
        } else {
            d.project.content.get(&self.fixture)?
        };
        l.get(self.layer)?
            .as_ref()?
            .root
            .find(self.id)
            .filter(|n| n.behavior == self.behavior && select_block::active(n, &self.key))
    }
    pub fn write(&self, d: &mut Doc, v: Value) -> Result<(), String> {
        let l = if self.fixture == DIR {
            &mut d.project.director
        } else {
            d.project
                .content
                .get_mut(&self.fixture)
                .ok_or("Fixture missing")?
        };
        let n = l
            .get_mut(self.layer)
            .and_then(Option::as_mut)
            .and_then(|s| s.root.find_mut(self.id))
            .filter(|n| n.behavior == self.behavior && select_block::active(n, &self.key))
            .ok_or("Binding unavailable")?;
        let (key,value)=drivers::property_write(n,&self.key,v);
        n.properties.insert(key, value);
        Ok(())
    }
}
pub const KINDS: [&str; 22] = [
    "Fixtures",
    "Block library",
    "Stage",
    "Stack",
    "Inspector",
    "Output",
    "Fixture setup",
    "Layers",
    "Map",
    "Projects",
    "History",
    "Signals",
    "Diagnostics",
    "Overview",
    "Transport",
    "Schedule",
    "DMX models",
    "Channel test",
    "Event input",
    "Pixel map",
    "Node",
    "Block guide",
];
impl Default for Layout {
    fn default() -> Self {
        Self {
            maximized: None,
            square_blocks: false,
            pins: Default::default(),
            views: Default::default(),
            root: pair(
                true,
                0.195,
                pair(false, 0.453, Leaf(1), Leaf(2)),
                pair(
                    true,
                    0.702,
                    pair(false, 0.345, Leaf(3), Leaf(4)),
                    pair(false, 0.665, Leaf(5), Leaf(6)),
                ),
            ),
            items: KINDS
                .iter()
                .take(6)
                .enumerate()
                .map(|(i, t)| (i as u32 + 1, t.to_string()))
                .collect(),
            floats: vec![],
            float_trees: Default::default(),
            next: 7,
            phone: Default::default(),
        }
    }
}
impl Layout {
    pub fn tiles(&self, size: P) -> Tiles {
        if crate::phone::compact(size) {
            return self.phone_tiles(size);
        }
        let mut out = Tiles::default();
        let workspace = rect(10., 68., size.x - 20., size.y - 101.);
        if let Some(id) = self.maximized.filter(|id| self.items.contains_key(id)) {
            out.panes.push((id, workspace));
            return out;
        }
        self.root.visit(workspace, 1, &mut out);
        for (i, q) in &self.floats {
            let tree = self.float_trees.get(i);
            let min = tree.map_or(P::ZERO, |t| p(t.minimum(true), t.minimum(false)));
            let wh = q.size().max(min).min(size - p(20., 100.));
            let pos = q.at().min(size - wh - p(8., 28.)).max(p(6., 62.));
            let bounds = rect(pos.x, pos.y, wh.x, wh.y);
            out.float_bounds.insert(*i, bounds);
            if let Some(t) = tree {
                let first = out.bars.len();
                t.visit(bounds, 1, &mut out);
                for bar in &mut out.bars[first..] {
                    bar.0 |= (*i as u64) << 32;
                }
            } else {
                out.panes.push((*i, bounds))
            }
        }
        out
    }
    pub fn float_root(&self, id: u32) -> Option<u32> {
        self.floats
            .iter()
            .find(|(root, _)| {
                *root == id || self.float_trees.get(root).is_some_and(|t| t.contains(id))
            })
            .map(|f| f.0)
    }
    fn update_float(&mut self, root: u32, tree: Pane) {
        let first = tree.first();
        if let Some(f) = self.floats.iter_mut().find(|f| f.0 == root) {
            f.0 = first;
        }
        if matches!(tree, Pair(..)) {
            self.float_trees.insert(first, tree);
        }
    }
    pub fn split_widget(&mut self, target: u32, side: u8, kind: &str) -> Result<u32, String> {
        if self.items.len() >= 24 || self.next >= 1_000_000 {
            return Err("Workspace full · close a widget first".into());
        }
        if !KINDS.contains(&kind) || side > 3 || !self.items.contains_key(&target) {
            return Err("Unavailable widget".into());
        }
        let id = self.next;
        if let Some(root) = self.float_root(target) {
            let mut tree = self.float_trees.remove(&root).unwrap_or(Leaf(root));
            tree.insert(id, target, side);
            self.update_float(root, tree);
        } else if !self.root.insert(id, target, side) {
            return Err("Widget no longer open".into());
        }
        self.maximized = None;
        self.items.insert(id, kind.into());
        self.next += 1;
        Ok(id)
    }
    pub fn adjust_bar(&mut self, bar: u64, ratio: f32) {
        let key = (bar >> 32) as u32;
        let tree = if key == 0 {
            &mut self.root
        } else if let Some(t) = self.float_trees.get_mut(&key) {
            t
        } else {
            return;
        };
        tree.adjust(bar & 0xffff_ffff, 1, ratio);
    }
    pub fn remove(&mut self, id: u32) -> bool {
        if self.maximized == Some(id) {
            self.maximized = None;
        }
        if let Some(root) = self.float_root(id)
            && let Some(tree) = self.float_trees.remove(&root)
        {
            if let Some(tree) = tree.prune(id) {
                self.update_float(root, tree);
            }
            return true;
        }
        let Some(root) = self.root.clone().prune(id) else {
            return false;
        };
        self.root = root;
        self.floats.retain(|a| a.0 != id);
        true
    }
    pub fn add(&mut self, kind: &str, q: Box2) {
        if self.items.len() >= 24 {
            return;
        }
        let id = self.next;
        self.items.insert(id, kind.into());
        self.maximized = None;
        self.floats.push((id, q));
        self.next += 1
    }
    pub fn place(&mut self, id: u32, target: Option<(u32, u8)>, q: Box2) {
        if self.remove(id) {
            if let Some((t, side)) = target {
                if self.root.insert(id, t, side) {
                    return;
                }
            }
            self.floats.push((id, q))
        }
    }
    pub fn target(&self, id: u32, pt: P, size: P) -> Option<(u32, u8, Box2)> {
        for (j, q) in self.tiles(size).panes.into_iter().rev() {
            if j == id || !q.has(pt) || self.float_root(j).is_some() {
                continue;
            }
            let a = pt - q.at();
            let d = [a.x, q.w - a.x, a.y, q.h - a.y];
            let (k, w) = d
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            if *w > 58. {
                return None;
            }
            let mut r = q;
            if k < 2 {
                r.w /= 2.;
                if k == 1 {
                    r.x += r.w
                }
            } else {
                r.h /= 2.;
                if k == 3 {
                    r.y += r.h
                }
            }
            return Some((j, k as u8, r.inset(3.)));
        }
        None
    }
}
