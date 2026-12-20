use crate::{
    commands::{Bindings, Trigger, catalog},
    *,
};
#[derive(Default)]
pub struct Palette {
    pub query: String,
    pub editor: crate::text_edit::Editor,
    pub settings: bool,
    pub rows: Vec<usize>,
    pub index: usize,
    pub window: crate::scroll::Rows,
    pub editing: bool,
    pub pending: Option<Vec<Trigger>>,
    pub reset_all: bool,
    pub alternate: bool,
    pub notice: String,
    pub typing: bool,
    previous: String,
    panel: Option<u32>,
}
impl Palette {
    pub fn capacity(size: P) -> usize {
        (((size.y - 174.) / 43.).floor() as usize).clamp(1, 9)
    }
    pub fn layout(&mut self, size: P) {
        let cap = Self::capacity(size);
        let resized = cap != self.window.capacity;
        self.window.layout(self.rows.len(), cap, 43.);
        if resized {
            self.window.reveal(self.index)
        }
    }
    pub fn step(&mut self, d: isize) {
        if self.editing || self.reset_all {
            return;
        }
        self.index = self
            .index
            .saturating_add_signed(d)
            .min(self.rows.len().saturating_sub(1));
        self.window.reveal(self.index);
        self.notice.clear();
    }
    pub fn selected(&self) -> Option<&'static commands::Entry> {
        self.rows.get(self.index).map(|&i| &catalog()[i])
    }
    fn list(&mut self) {
        self.editing = false;
        self.alternate = false;
        self.reset_all = false;
        self.pending = None;
        self.notice.clear();
    }
}
impl Studio {
    pub fn open_palette(&mut self, settings: bool) {
        if self.drag.is_some() || self.field.is_some() {
            return;
        }
        self.popup = None;
        self.dismiss_picker();
        self.browser.editing = false;
        let panel = self.panel_target();
        let previous = std::mem::take(&mut self.focus);
        self.palette = Some(Palette {
            settings,
            previous,
            panel,
            ..Default::default()
        });
        self.filter_commands("");
    }
    pub fn close_palette(&mut self) {
        if let Some(m) = self.palette.take() {
            self.focus = m.previous
        }
    }
    pub fn filter_commands(&mut self, text: &str) {
        let Some(m) = &mut self.palette else { return };
        m.query = text.chars().filter(|x| !x.is_control()).take(88).collect();
        m.editor = crate::text_edit::Editor::new(&m.query, false);
        self.rank_commands()
    }
    fn rank_commands(&mut self) {
        let context = self.context();
        let Some(m) = &mut self.palette else { return };
        m.index = 0;
        m.notice.clear();
        let q = m.query.trim().to_lowercase();
        let mut ranks = vec![];
        for (i, e) in catalog().iter().enumerate() {
            if !m.settings && (e.scope & context == 0 || e.id == "palette") {
                continue;
            }
            let rank = if q.is_empty() {
                0
            } else {
                // Search both the displayed Mac names and portable saved chords.
                let keys = self
                    .bindings
                    .triggers(e)
                    .iter()
                    .map(|t| match t {
                        Trigger::Key(k) if crate::host::apple_keyboard() => format!("{} {k}", t.label()),
                        _ => t.label(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                let name = e.name.to_lowercase();
                let custom = if self.bindings.triggers(e) != e.defaults {
                    "modified"
                } else {
                    ""
                };
                let assigned = if keys.is_empty() { "unbound" } else { "" };
                let search = format!(
                    "{} {} {keys} {custom} {assigned}",
                    e.keywords,
                    e.context().to_lowercase()
                );
                if name == q || keys == q {
                    0
                } else if name.starts_with(&q) {
                    1
                } else {
                    let Some(score) = q
                        .split_whitespace()
                        .map(|t| {
                            if name.split_whitespace().any(|w| w == t) {
                                Some(2)
                            } else if name.contains(t) {
                                Some(3)
                            } else if search.contains(t) {
                                Some(4)
                            } else if t.len() > 3
                                && search.split_whitespace().any(|s| browser::edits(t, s, 1))
                            {
                                Some(6)
                            } else if t.len() >= 2 {
                                browser::subsequence(t, &search).map(|g| 10 + g)
                            } else {
                                None
                            }
                        })
                        .sum::<Option<usize>>()
                    else {
                        continue;
                    };
                    score
                }
            };
            let recent = if m.settings {
                None
            } else {
                self.recent.iter().position(|id| id == &e.id)
            };
            ranks.push((rank, recent.unwrap_or(10), i));
        }
        ranks.sort_unstable();
        m.rows = ranks.into_iter().map(|a| a.2).collect();
        m.window.offset = 0.;
        m.layout(self.size);
    }
    fn persist_bindings(&mut self, b: Bindings, notice: String) {
        let saved = b.save();
        self.bindings = b;
        if let Some(m) = &mut self.palette {
            let query = m.query.clone();
            let keep = m.selected().map(|e| &e.id);
            let old_index = m.index;
            m.list();
            self.filter_commands(&query);
            let m = self.palette.as_mut().unwrap();
            m.index = m
                .rows
                .iter()
                .position(|&i| Some(&catalog()[i].id) == keep)
                .unwrap_or(old_index.min(m.rows.len().saturating_sub(1)));
            m.window.reveal(m.index);
            m.notice = if saved {
                notice
            } else {
                "Storage unavailable · session only".into()
            };
        }
    }
    pub fn palette_action(&mut self, action: &str) {
        let Some(m) = &mut self.palette else { return };
        match action {
            "close" => self.close_palette(),
            "back" => m.list(),
            "search" => m.typing = true,
            "clear" => {
                m.typing = false;
                self.filter_commands("")
            }
            "tab" | "commands" | "settings" => {
                let keep = m.selected().map(|e| &e.id);
                let query = m.query.clone();
                m.list();
                m.typing = false;
                m.settings = match action {
                    "settings" => true,
                    "commands" => false,
                    _ => !m.settings,
                };
                self.filter_commands(&query);
                if let Some(m) = &mut self.palette
                    && !query.is_empty()
                {
                    m.index = m
                        .rows
                        .iter()
                        .position(|&i| Some(&catalog()[i].id) == keep)
                        .unwrap_or(0);
                    m.window.reveal(m.index);
                }
            }
            "resetall" => {
                m.list();
                m.reset_all = true;
            }
            "confirm" if m.reset_all => {
                self.persist_bindings(Bindings::default(), "Default shortcuts restored".into())
            }
            "alternate" => {
                m.alternate = !m.alternate;
                m.pending = None;
                m.notice.clear();
            }
            "unbind" | "restore" | "confirm" if m.editing => {
                let Some(e) = m.selected() else { return };
                let next = match action {
                    "unbind" => self
                        .bindings
                        .triggers(e)
                        .iter()
                        .filter(|t| !matches!(t, Trigger::Key(_)))
                        .cloned()
                        .collect(),
                    "restore" => e.defaults.clone(),
                    _ => {
                        let Some(v) = m.pending.clone() else { return };
                        v
                    }
                };
                if let Some(b) = self.bindings.changed(e, next.clone(), action == "confirm") {
                    self.persist_bindings(b, format!("Saved · {}", e.name));
                } else {
                    m.pending = Some(next);
                }
            }
            _ if !m.editing && !m.reset_all => {
                if let Some(id) = action.strip_prefix("run:") {
                    let Some(index) = m.rows.iter().position(|&i| catalog()[i].id == id) else {
                        return;
                    };
                    m.index = index;
                } else if action != "run" {
                    return;
                }
                let Some(e) = m.selected() else { return };
                m.typing = false;
                if m.settings {
                    m.editing = true;
                    m.notice.clear();
                    return;
                }
                let id = e.id.as_str();
                let panel = m.panel;
                self.close_palette();
                if id != "bindings" {
                    self.recent.retain(|a| a != id);
                    self.recent.insert(0, id.into());
                    self.recent.truncate(5);
                }
                if id == "maximize"
                    && let Some(target) = panel
                {
                    self.action(&format!("solo:{target}"));
                } else {
                    self.action(id);
                }
            }
            _ => (),
        }
    }
    pub fn palette_insert(&mut self, s: &str) {
        let Some(m) = &mut self.palette else { return };
        if m.editor.replace(&mut m.query, s, 88, false, false) {
            self.rank_commands()
        }
    }
    pub fn palette_key(&mut self, k: &str, primary: bool, shift: bool, alt: bool, repeat: bool) {
        let Some(m) = &mut self.palette else { return };
        if repeat && (m.editing || m.reset_all || matches!(k, "enter" | "escape" | "tab")) {
            return;
        }
        if k == "escape" {
            if m.editing || m.reset_all {
                m.list()
            } else {
                self.close_palette()
            }
            return;
        }
        if m.reset_all || m.editing {
            if k == "enter" {
                self.palette_action("confirm");
                return;
            }
            if m.reset_all {
                return;
            }
            if k == "tab" {
                self.palette_action("alternate");
                return;
            }
            let Some(t) = Trigger::chord(k, primary, shift, alt) else {
                return;
            };
            m.notice.clear();
            m.pending = None;
            if !t.valid() {
                m.notice = "Reserved shortcut · try another".into();
                return;
            }
            let Some(e) = m.selected() else { return };
            let mut next = self
                .bindings
                .triggers(e)
                .iter()
                .filter(|v| m.alternate || !matches!(v, Trigger::Key(_)))
                .cloned()
                .collect::<Vec<_>>();
            if !next.contains(&t) {
                next.push(t);
            }
            m.pending = Some(next);
            return;
        }
        match k {
            "enter" => self.palette_action("run"),
            "tab" => self.palette_action("tab"),
            "arrowup" | "arrowdown" => {
                let n = m.rows.len().max(1);
                m.index = (m.index + if k == "arrowdown" { 1 } else { n - 1 }) % n;
                m.notice.clear();
                m.window.reveal(m.index);
            }
            "home" if m.query.is_empty() => m.step(-(m.index as isize)),
            "end" if m.query.is_empty() => m.step(m.rows.len() as isize),
            "pageup" | "pagedown" => {
                m.step(Palette::capacity(self.size) as isize * if k == "pageup" { -1 } else { 1 })
            }
            _ => {
                if !alt && m.editor.key(&mut m.query, k, primary, shift, 88, false) {
                    self.rank_commands()
                }
            }
        }
    }
}
