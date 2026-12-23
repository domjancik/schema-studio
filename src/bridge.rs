use crate::*;
impl Studio {
    pub fn controls(&self) -> Vec<Hit> {
        self.canvas
            .hits
            .iter()
            .filter(|h| {
                !matches!(
                    h.key.as_str(),
                    "body" | "pan" | "orbit" | "map" | "mapsweep" | "cmd:body"
                ) && !(h.key == "cmd:close" && h.r.w > 100.)
                    && !h.key.starts_with("bar:")
                    && if self.selector.is_some() {
                        h.key.starts_with("ref:") && h.key != "ref:body"
                    } else if self.popup.is_some() {
                        h.key.starts_with("menu:")
                    } else if self.picker.is_some() {
                        h.key.starts_with("pick:")
                    } else if self.field.is_some() {
                        matches!(h.key.as_str(), "done" | "cancel" | "fielddrive")
                            || (h.key.starts_with("color:") && !color_picker::is_drag(&h.key))
                    } else {
                        true
                    }
            })
            .cloned()
            .map(|mut h| {
                if h.scope != self.active
                    && !self.layout.views.is_empty()
                    && !h.key.starts_with("pane:")
                    && !h.key.starts_with("solo:")
                {
                    h.key = format!("scope:{}:{}", h.scope, h.key);
                }
                h
            })
            .collect()
    }
    pub fn invoke(&mut self, k: &str) {
        if let Some((id, key)) = k.strip_prefix("scope:").and_then(|v| v.split_once(':')) {
            self.activate_view(id.parse().unwrap_or_default());
            self.invoke(key);
            return;
        }
        if k.starts_with("color:") && self.field.is_some() {
            if let Some(h) = self.canvas.hits.iter().find(|h| h.key == k).cloned() {
                self.color_press(&h, h.r.center());
                self.stop_color_drag();
            }
        } else if k == "done" {
            self.key("enter", false)
        } else if k == "cancel" {
            self.cancel()
        } else {
            self.popup = None;
            // Keyboard and accessibility activations may be far from the pointer.
            let source = self
                .canvas
                .hits
                .iter()
                .find(|h| h.key == k && h.pane == self.nav.focus)
                .or_else(|| {
                    self.canvas
                        .hits
                        .iter()
                        .find(|h| h.key == k && h.scope == self.active)
                })
                .and_then(|h| Launch::new(h.pane, h.r, h.r.center()));
            self.action_from(k.strip_prefix("menu:").unwrap_or(k), source)
        }
    }
    pub fn bump(&mut self, k: &str, d: f64) {
        let sub;
        let k = if k.starts_with("inline:") && k.contains(":slider:") {
            let Ok(key) = self.inline_action(k) else {
                return;
            };
            sub = key;
            sub.as_str()
        } else {
            k
        };
        if let Some(key) = k.strip_prefix("slider:") {
            if let Some(v) = self.read(key).as_f64() {
                let step = match key {
                    "tx:fps" | "tx:universe" | "event:Index" | "op:Count" | "op:Universe"
                    | "op:Address" => 1.,
                    _ if key.starts_with("probe:") || key.starts_with("dmx:") => 1.,
                    _ => 0.01,
                };
                let [lo, hi] = self.range(key, v);
                if let Err(e) = self.write(
                    key,
                    json!(if step == 1. {
                        (v + d).clamp(lo, hi)
                    } else {
                        let next = v + d * step;
                        if operator::vertical_gain(k) {
                            next.clamp(lo, hi)
                        } else if self.range_endpoint(key) && block::snap_number(v) == v {
                            block::snap_number(next)
                        } else {
                            next
                        }
                    }),
                ) {
                    self.say(e)
                }
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn browser_bridge(&self) {
        let announcement = self
            .palette
            .as_ref()
            .map(|m| {
                let name = m.selected().map_or("", |e| e.name.as_str());
                if m.reset_all {
                    "Reset all shortcuts? Enter to confirm.".to_string()
                } else if m.editing {
                    if let (Some(candidate), Some(e)) = (&m.pending, m.selected()) {
                        let conflict = self.bindings.conflicts(e, candidate);
                        let names = conflict
                            .iter()
                            .map(|a| a.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        let key = candidate
                            .iter()
                            .map(commands::Trigger::label)
                            .collect::<Vec<_>>()
                            .join(", ");
                        if names.is_empty() {
                            format!("{key}. Enter to save")
                        } else {
                            format!("{key} in use by {names}. Enter to reassign")
                        }
                    } else {
                        format!("{name}. Press a shortcut. {}", m.notice)
                    }
                } else if m.rows.is_empty() {
                    "No matching commands".to_string()
                } else {
                    format!(
                        "{}. {name}. {} of {}. {}",
                        if m.settings { "Shortcuts" } else { "Commands" },
                        m.index + 1,
                        m.rows.len(),
                        m.notice
                    )
                }
            })
            .unwrap_or_default();
        let announcement = self
            .selector
            .as_ref()
            .map(references::Selector::announcement)
            .unwrap_or(announcement);
        announceCommand(&announcement);
        syncControls(
            &serde_json::to_string(
                &self
                    .controls()
                    .iter()
                    .map(|h| (&h.key, &h.label))
                    .collect::<Vec<_>>(),
            )
            .unwrap(),
        );
    }
    #[cfg(target_arch = "wasm32")]
    pub fn phone_input(&self) {
        let compact = crate::phone::compact(self.size) || self.display.touch && self.touch_input;
        let active = if let Some(m) = &self.selector {
            (!compact || self.focus == "ref:search").then_some((
                "ref:search",
                m.query.as_str(),
                "Find",
                false,
            ))
        } else if let Some(m) = &self.palette {
            ((!compact || m.typing) && !m.editing && !m.reset_all).then_some((
                "cmd:search",
                m.query.as_str(),
                "Search commands",
                false,
            ))
        } else if let Some(f) = &self.field {
            // Keep secrets out of phoneField's cached presentation JSON.
            if f.key=="nodeauth" {
                Some(("edit:secret","",f.name.as_str(),false))
            } else if let Some(color) = &f.color {
                Some((color.input_key(), f.text.as_str(), "Color name, hex, RGB or HSV", false))
            }else{
                Some(("edit:text", f.text.as_str(), f.name.as_str(), f.multiline()))
            }
        } else if let Some(m) = &self.picker {
            (!compact || matches!(self.focus.as_str(), "pick:search" | "pick:clear")).then_some((
                "pick:search",
                m.filter.query.as_str(),
                "Find a Block",
                false,
            ))
        } else {
            self.browser.editing.then_some((
                "field:query",
                self.browser.filter.query.as_str(),
                "Find a Block",
                false,
            ))
        };
        if self.popup.is_none()
            && let Some((key, value, name, multi)) = active
            && let Some(area) = &self.canvas.text_area
        {
            phoneField(
                &json!([
                    key, value, name, area.r, self.size, multi, area.size, compact
                ])
                .to_string(),
            );
        } else {
            phoneField("")
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn receive(&mut self) {
        let message = editorInput();
        if let Some(dir) = message.strip_prefix("text-key:") {
            let (flags, k) = dir.split_once(':').unwrap_or_default();
            self.key_event(k, flags.contains('c'), flags.contains('s'), false, false);
        } else if let Some(v) = message.strip_prefix("text:") {
            if let Some(m) = &mut self.selector {
                m.query = v.into();
                m.editor = crate::text_edit::Editor::new(v, false);
                m.filter()
            } else if self.palette.is_some() {
                self.filter_commands(v)
            } else if let Some(f) = self.field.as_mut() {
                f.text = v.into();
                f.editor = crate::text_edit::Editor::new(v, false)
            } else if let Some(m) = self.picker.as_mut() {
                m.filter.query = v.into();
                m.editor = crate::text_edit::Editor::new(v, false);
                m.filter()
            } else if self.browser.editing {
                self.browser.filter.query = v.into();
                self.browser.editor = crate::text_edit::Editor::new(v, false);
                self.refresh_library()
            }
        } else if self.palette.is_some() {
            if let Some(action) = message.strip_prefix("cmd:") {
                self.palette_action(action)
            }
        } else if !message.is_empty() {
            self.invoke(&message)
        }
    }
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    fn syncControls(a: &str);
    fn announceCommand(a: &str);
    fn phoneField(data: &str);
    pub fn editingPhone() -> bool;
    fn editorInput() -> String;
    fn downloadText(name: &str, text: &str);
}
pub fn bundled(mut project: Project, extra: Option<&str>) -> Result<EngineSession, String> {
    project.output.enabled = false;
    let Some(raw) = extra else {
        return EngineSession::new(project);
    };
    let mut b: schema_rs::bundle::Bundle = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    b.project = project;
    let mut session = EngineSession::new(seed())?;
    session.import_bundle(b, Some(0))?;
    Ok(session)
}
impl Doc {
    #[cfg(test)]
    pub fn bundle(&self) -> Result<Value, String> {
        Ok(json!(self.engine_bundle()?))
    }
    pub fn engine_bundle(&self) -> Result<schema_rs::bundle::Bundle, String> {
        let mut b = match self.extras.as_deref() {
            Some(raw) => serde_json::from_str(raw).map_err(|e| e.to_string())?,
            None => EngineSession::new(seed())?.bundle(),
        };
        b.project = self.authored()?;
        Ok(b)
    }
    pub fn navigate(&mut self, id: u64) {
        fn route(n: &Node, id: u64, v: &mut Vec<(u64, String)>) -> bool {
            if n.id == id {
                return true;
            }
            for c in &n.children {
                if route(c, id, v) {
                    return true;
                }
            }
            for (k, c) in &n.drivers {
                v.push((n.id, k.clone()));
                if route(c, id, v) {
                    return true;
                }
                v.pop();
            }
            false
        }
        let mut v = vec![];
        if self.stack().is_some_and(|s| route(&s.root, id, &mut v)) {
            self.route = v;
            self.selection = id
        }
    }
}
impl Layout {
    pub fn check(&self) -> Result<(), String> {
        fn visit(n: &Pane, ids: &mut BTreeSet<u32>, level: u32) -> bool {
            if level >= 24 {
                return false;
            }
            match n {
                Pane::Leaf(i) => ids.insert(*i),
                Pane::Pair(_, r, a, b) => {
                    (0.01..0.99).contains(r) && visit(a, ids, level + 1) && visit(b, ids, level + 1)
                }
            }
        }
        let mut ids = BTreeSet::new();
        if !visit(&self.root, &mut ids, 0)
            || !self.floats.iter().all(|(id, r)| {
                r.w > 40.
                    && r.h > 60.
                    && match self.float_trees.get(id) {
                        Some(t) => visit(t, &mut ids, 0) && t.first() == *id,
                        None => ids.insert(*id),
                    }
            })
            || self
                .float_trees
                .keys()
                .any(|id| !self.floats.iter().any(|f| f.0 == *id))
            || ids.len() > 24
            || !ids
                .iter()
                .all(|id| self.items.contains_key(id) && *id < self.next)
            || self.views.iter().any(|(id, v)| {
                !ids.contains(id)
                    || !self.kind(*id).is_some_and(crate::fixture_views::supported)
                    || !v.valid()
            })
            || self.next > 1_000_000
        {
            return Err("Invalid workspace split".into());
        }
        Ok(())
    }
}
impl Studio {
    pub fn signal(&mut self, v: Value) {
        self.link.send(Job {
            ack: self.synced,
            ops: vec![v],
            extras: self.doc.extras.clone(),
            watch: self.doc.watch(),
            views: self.view_sources(),
            paused: self.paused,
            black: self.black,
            debug: self.debug,
            serial: self.serial,
            ..Default::default()
        })
    }
    pub fn export(&mut self, k: &str) -> Result<(), String> {
        let v = if k == "bundle" {
            self.transfer_bundle()?
        } else {
            self.read(k)
        };
        let text = if k == "script" {
            v.as_str().unwrap_or_default().to_owned()
        } else {
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        };
        let name = if k == "script" {
            "stack.scenic".to_string()
        } else {
            format!("{k}.json")
        };
        #[cfg(target_arch = "wasm32")]
        downloadText(&name, &text);
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::fs::create_dir_all("saves").map_err(|e| e.to_string())?;
            std::fs::write(format!("saves/{name}"), text).map_err(|e| e.to_string())?;
        }
        if k == "bundle" {
            self.revisions.last_bundle = self.revisions().0;
        }
        self.say(if cfg!(target_arch = "wasm32") {
            format!("Download requested    /    {name}")
        } else {
            format!("Exported    /    {name}")
        });
        Ok(())
    }
    pub fn import(&mut self, k: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            self.begin(k, "Paste document and apply", String::new());
            Ok(())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let name = if k == "script" {
                "stack.scenic".to_string()
            } else {
                format!("{k}.json")
            };
            let raw = std::fs::read_to_string(format!("saves/{name}"))
                .map_err(|e| format!("saves/{name}   {e}"))?;
            let v = if k == "script" {
                json!(raw)
            } else {
                serde_json::from_str(&raw).map_err(|e| e.to_string())?
            };
            self.write(k, v)
        }
    }
}
// Exercise the exact shortcut path without reading or replacing the user's clipboard.
#[cfg(all(test, target_os = "windows"))]
thread_local! {
    static TEST_CLIPBOARD:std::cell::RefCell<Option<String>>=const{std::cell::RefCell::new(None)};
}
#[cfg(all(test, target_os = "windows"))]
pub fn copy_text(text: &str) -> bool {
    TEST_CLIPBOARD.with(|c| *c.borrow_mut() = Some(text.into()));
    true
}
#[cfg(all(test, target_os = "windows"))]
pub fn paste() -> Option<String> {
    TEST_CLIPBOARD.with(|c| c.borrow().clone())
}
#[cfg(all(not(test), target_os = "windows"))]
pub fn copy_text(text: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{DataExchange::*, Memory::*},
    };
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> isize;
    }
    let data: Vec<u16> = text
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .collect();
    // Allocate before opening the clipboard. CF_UNICODETEXT transfers
    // ownership of the movable handle only on successful SetClipboardData.
    unsafe {
        let owner = GetActiveWindow();
        if owner == 0 {
            return false;
        }
        let handle = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if handle.is_null() {
            return false;
        }
        let dest = GlobalLock(handle) as *mut u16;
        if dest.is_null() {
            GlobalFree(handle);
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), dest, data.len());
        GlobalUnlock(handle);
        if OpenClipboard(owner) == 0 {
            GlobalFree(handle);
            return false;
        }
        let ok = EmptyClipboard() != 0 && SetClipboardData(13, handle as isize) != 0;
        CloseClipboard();
        if !ok {
            GlobalFree(handle);
        }
        ok
    }
}
#[cfg(all(not(test), target_os = "windows"))]
pub fn paste() -> Option<String> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd: usize) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> usize;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(handle: usize) -> *const u16;
        fn GlobalSize(handle: usize) -> usize;
        fn GlobalUnlock(handle: usize) -> i32;
    }
    // Read only on an explicit paste in a text editor.
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let handle = GetClipboardData(13);
        let mut out = None;
        if handle != 0 {
            let n = (GlobalSize(handle) / 2).min(8_388_608);
            let data = GlobalLock(handle);
            if !data.is_null() {
                let s = std::slice::from_raw_parts(data, n);
                let end = s.iter().position(|v| *v == 0).unwrap_or(s.len());
                out = Some(String::from_utf16_lossy(&s[..end]));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        out
    }
}
