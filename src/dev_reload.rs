//! Opt-in development host. Only the editor is disposable. The engine and
//! supervisor have independent lifetimes and never write handoffs to disk.
use crate::*;
use std::cell::RefCell;
use winit::window::Window;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    fn devInit() -> String;
    fn devPoll() -> String;
    fn devNote(line: &str);
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn client() -> bool {
    true
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::io::BufRead;
    use std::sync::{Mutex, mpsc::Receiver};

    static MESSAGES: Mutex<Vec<String>> = Mutex::new(Vec::new());
    pub(crate) fn client() -> bool {
        std::env::var_os("ATELIER_DEV_UI").is_some()
    }
    pub fn engine_main() -> bool {
        if std::env::args().nth(1).as_deref() != Some("--dev-engine") {
            return false;
        }
        let link = Arc::new(Link::new());
        let sender = link.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                sender.send(serde_json::from_str(&line).expect("invalid development job"));
            }
            std::process::exit(0)
        });
        loop {
            if let Some(mut r) = link.poll() {
                let points = std::mem::take(&mut r.trail);
                println!("{}", serde_json::to_string(&(r, points)).unwrap());
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }

    pub(crate) fn connect(rx: Receiver<Job>, latest: Arc<Mutex<Option<Readout>>>) {
        std::thread::spawn(move || {
            for job in rx {
                println!("J{}", serde_json::to_string(&job).unwrap());
            }
        });
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if let Some(frame) = line.strip_prefix('F') {
                    let (mut r, mut points): (Readout, std::collections::VecDeque<Reading>) =
                        serde_json::from_str(frame).expect("invalid development frame");
                    let mut slot = latest.lock().unwrap();
                    if let Some(old) = slot.take() {
                        r.trail = old.trail
                    }
                    r.trail.append(&mut points);
                    while r.trail.len() > 96 {
                        r.trail.pop_front();
                    }
                    *slot = Some(r);
                } else {
                    MESSAGES.lock().unwrap().push(line)
                }
            }
            std::process::exit(0)
        });
    }
    #[allow(non_snake_case)]
    pub(super) fn devInit() -> String {
        let mut data = String::new();
        std::io::stdin().read_line(&mut data).unwrap();
        data.trim_end().into()
    }
    #[allow(non_snake_case)]
    pub(super) fn devNote(line: &str) {
        println!("{line}")
    }
    #[allow(non_snake_case)]
    pub(super) fn devPoll() -> String {
        let mut msgs = MESSAGES.lock().unwrap();
        if msgs.is_empty() {
            String::new()
        } else {
            msgs.remove(0)
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub use native::engine_main;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::{client, connect};
#[cfg(not(target_arch = "wasm32"))]
use native::{devInit, devNote, devPoll};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Style {
    colors: BTreeMap<String, String>,
    wide: P,
    square: f32,
    gap: f32,
}
thread_local! {static STYLE:RefCell<Option<Style>>=const {RefCell::new(None)};}
pub(crate) fn size(square: bool) -> Option<P> {
    STYLE.with_borrow(|s| {
        s.as_ref()
            .map(|s| if square { P::splat(s.square) } else { s.wide })
    })
}
pub(crate) fn gap() -> Option<f32> {
    STYLE.with_borrow(|s| s.as_ref().map(|s| s.gap))
}
fn load_style(data: &str) -> Result<BTreeMap<u32, u32>, String> {
    let style: Style = serde_json::from_str(data).map_err(|e| e.to_string())?;
    if !(160.0..=500.).contains(&style.wide.x)
        || !(64.0..=220.).contains(&style.wide.y)
        || !(84.0..=240.).contains(&style.square)
        || !(2.0..=9.).contains(&style.gap)
    {
        return Err("Expected wide [160–500,64–220], square 84–240 and gap 2–9".into());
    }
    let mut colors = BTreeMap::new();
    for (name, value) in &style.colors {
        let from = match name.as_str() {
            "mint" => MINT,
            "white" => WHITE,
            "dim" => DIM,
            "muted" => MUTED,
            "edge" => EDGE,
            "bg" => BG,
            "base" => BASE,
            "hover" => HOVER,
            "lilac" => LILAC,
            "blue" => BLUE,
            "rose" => ROSE,
            "gold" => GOLD,
            _ => return Err(format!("Unknown color {name}")),
        };
        let to = value
            .strip_prefix('#')
            .filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|v| u32::from_str_radix(v, 16).ok())
            .ok_or_else(|| format!("Expected #RRGGBB for {name}"))?;
        if from != to {
            colors.insert(from, to);
        }
    }
    STYLE.with_borrow_mut(|s| *s = Some(style));
    Ok(colors)
}

// Keep both sides of the handoff on the same field list. Exclude transient
// GPU resources, input captures and wall-clock deadlines.
macro_rules! settings {
    ($name:ident, $source:ty, $($field:ident: $ty:ty),* $(,)?) => {
        #[derive(Serialize, Deserialize)]
        struct $name { $( $field: $ty, )* }
        impl $name {
            fn capture(src: &$source) -> Self {
                Self { $( $field: src.$field.clone(), )* }
            }
            fn apply(self, dst: &mut $source) {
                $( dst.$field = self.$field; )*
            }
        }
    };
}
settings!(DeskState, crate::operator::Desk,
    open: bool, tab: usize, page: usize, locked: bool, plane: usize, settings: Value,
    mix: bool, spatial: bool, mask: u8, multi: bool, compact_list: bool, preview_cue: Option<usize>,
    transform: bool, rotate: bool,
);
settings!(Search, crate::browser::Filter, query: String, category: String, tag: String);

macro_rules! fields {
    ($($field:ident: $ty:ty),* $(,)?)=>{
        #[derive(Serialize,Deserialize)]
        struct Snapshot {
            history:authoring::Marks,undo:authoring::Steps,redo:authoring::Steps,
            $($field:$ty,)*
            phone:crate::phone::Phone,
            maximized:Option<u32>,
            desk:DeskState,
            search:Search,
            follow_group:BTreeSet<String>,
            pinned_groups:BTreeMap<u32,BTreeSet<String>>,
            window:Option<([u32;2],[i32;2],bool)>,
            revisions:([String;3],String),
        }
        impl Snapshot {
            fn capture(s:&Studio)->Self {
                Self{history:s.marks(),undo:s.steps(false,128),redo:s.steps(true,128),$($field:s.$field.clone(),)*
                    phone:s.layout.phone.clone(),
                    maximized:s.layout.maximized,
                    desk:DeskState::capture(&s.desk),
                    search:Search::capture(&s.browser.filter),
                    follow_group:s.follow.as_ref().map(|v|v.group.clone()).unwrap_or_default(),
                    pinned_groups:s.layout.views.iter().map(|(&id,v)|(id,v.group.clone())).collect(),
                    window:None,
                    revisions:(s.revisions.slots.clone(),s.revisions.last_bundle.clone()),
                }
            }
            fn apply(mut self,s:&mut Studio)->Result<(),String>{
                self.layout.upgrade_bindings(&self.doc.project);
                if let Some(view) = &mut self.follow {
                    view.upgrade_route(&self.doc.project);
                }
                self.doc.upgrade_route();
                for (d, _) in self.undo.iter_mut().chain(&mut self.redo) {
                    d.upgrade_route();
                }
                for (_, d) in &mut self.history {
                    d.upgrade_route();
                }
                self.doc.validate()?;
                self.layout.check()?;
                s.rehydrate(&self.doc,self.undo,self.redo,self.history)?;
                $(s.$field=self.$field;)*
                s.layout.phone=self.phone;
                s.layout.maximized=self.maximized;
                self.desk.apply(&mut s.desk);
                self.search.apply(&mut s.browser.filter);
                s.browser.editor = crate::text_edit::Editor::new(&s.browser.filter.query,false);
                s.refresh_library();
                if let Some(v)=s.follow.as_mut(){ v.group=self.follow_group; }
                for (id,group) in self.pinned_groups {
                    if let Some(v)=s.layout.views.get_mut(&id){v.group=group;}
                }
                (s.revisions.slots,s.revisions.last_bundle)=self.revisions;
                Ok(())
            }
        }
    }
}
fields! {
    doc:Doc,layout:Layout, group:BTreeSet<String>,active:u32,follow:Option<crate::fixture_views::FixtureView>,
    library:Vec<Stack>,
    clipboard:Option<Node>,serial:u64,synced:u64,folded:BTreeSet<u64>,zoom:f32,pan:P,other_view:(P,f32),
    inline:bool,inline_drivers:bool,black:bool,paused:bool,debug:bool,reduced:bool,
    scroll:BTreeMap<u32,f32>,layer_pages:BTreeMap<u32,usize>,channel_banks:BTreeMap<u32,usize>,
    map_selection:crate::map_selection::Selection,map_scale:f32,map_pan:P,camera:Camera,slot_name:usize,layout_slot:usize,names:[String;3],last_stack:u32,
    recent:Vec<String>,trace_mode:bool,fit_scale:f32,
}

#[derive(Default)]
pub(crate) struct Runtime {
    enabled: bool,
    initial: String,
    pending: bool,
    report: bool,
    colors: BTreeMap<u32, u32>,
}
impl Runtime {
    pub fn new() -> Self {
        let enabled = client();
        Self {
            enabled,
            initial: if enabled { devInit() } else { String::new() },
            report: enabled,
            ..Self::default()
        }
    }
    pub fn restore(&mut self, s: &mut Studio, _win: &Window) {
        if !self.enabled {
            return;
        }
        if !self.initial.is_empty() {
            let snapshot: Snapshot =
                serde_json::from_str(&self.initial).expect("Incompatible UI state");
            self.initial = String::new();
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(([w, h], [x, y], max)) = snapshot.window {
                let _ = _win.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
                _win.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
                _win.set_maximized(max);
            }
            snapshot.apply(s).expect("Invalid UI state");
        }
        s.publish(false);
    }
    pub fn before(&mut self, s: &mut Studio, _win: &Window, touch: bool) -> bool {
        if !self.enabled {
            return false;
        }
        loop {
            let msg = devPoll();
            if msg.is_empty() {
                break;
            }
            if msg == "R" {
                self.pending = true
            }
            if let Some(data) = msg.strip_prefix('T') {
                match load_style(data) {
                    Ok(colors) => {
                        self.colors = colors;
                        self.report = true;
                    }
                    Err(e) => devNote(&format!("E{e}")),
                }
            }
        }
        if !self.pending
            || touch
            || s.drag.is_some()
            || s.text_drag.is_some()
            || s.field.is_some()
            || s.browser.editing
            || s.palette.is_some()
            || s.picker.is_some()
            || s.popup.is_some()
            || s.selector.is_some()
            || s.rig.revision != s.serial
            || s.rig.tick == 0
        {
            return false;
        }
        self.pending = false;
        s.sync_view();
        #[allow(unused_mut)]
        let mut snapshot = Snapshot::capture(s);
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(pos) = _win.outer_position() {
            let size = _win.inner_size();
            snapshot.window = Some((
                [size.width, size.height],
                [pos.x, pos.y],
                _win.is_maximized(),
            ));
        }
        match serde_json::to_string(&snapshot) {
            Ok(data) => {
                devNote(&format!("S{data}"));
                true
            }
            Err(e) => {
                devNote(&format!("E{e}"));
                false
            }
        }
    }
    pub fn after(&mut self, s: &mut Studio) {
        if !self.enabled {
            return;
        }
        if !self.colors.is_empty() {
            for op in &mut s.canvas.ops {
                let color = match op {
                    Shape::Fill(_, _, c)
                    | Shape::Line(_, _, _, c)
                    | Shape::Text(_, _, _, c, _)
                    | Shape::Readout(_, _, _, c, _)
                    | Shape::Icon(_, _, _, c)
                    | Shape::Curve(_, c, _) => c,
                    _ => continue,
                };
                if let Some(new) = self.colors.get(color) {
                    *color = *new;
                }
            }
        }
        if self.report && s.rig.tick != 0 {
            self.report = false;
            devNote(&format!(
                "A{}",
                json!({"tick":s.rig.tick,"serial":s.serial,"undo":s.undo.len(),
                "size":s.block_size(),"mint":self.colors.get(&MINT).unwrap_or(&MINT),"selection":s.doc.selection})
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn style_update_is_atomic() {
        let style = r##"{"wide":[228,90],"square":120,"gap":6,"colors":{"mint":"#72dec2"}}"##;
        let valid = style.replace("228", "279");
        load_style(&valid).unwrap();
        assert!(load_style(&style.replace("#72dec2", "#bad")).is_err());
        assert!(load_style(&style.replace("228", "-1")).is_err());
        assert_eq!(size(false), Some(p(279., 90.)));
        STYLE.with_borrow_mut(|s| *s = None);
    }
    #[test]
    fn restores_unsaved_history_and_navigation() {
        let mut s = Studio::new();
        s.action("addlayer");
        assert!(!s.undo.is_empty());
        s.pan = p(17., 42.);
        s.zoom = 1.5;
        s.desk.open = true;
        s.browser.filter.query = "osc".into();
        let json = serde_json::to_string(&Snapshot::capture(&s)).unwrap();
        let mut t = Studio::new();
        serde_json::from_str::<Snapshot>(&json)
            .unwrap()
            .apply(&mut t)
            .unwrap();
        assert_eq!(t.pan, s.pan);
        assert_eq!(t.zoom, s.zoom);
        assert_eq!(t.serial, s.serial);
        assert_eq!(t.doc.layer, s.doc.layer);
        assert!(t.desk.open);
        assert_eq!(t.browser.filter.query, "osc");
        assert_eq!(t.undo.len(), s.undo.len());
        t.action("undo");
        assert!(!t.redo.is_empty());
    }
}
