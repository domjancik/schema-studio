//! Shared menu and widget symbols. Each row is one action, including its icon.
use crate::*;

pub fn widget(name: &str) -> &'static str {
    match name {
        "Stack" => "blocks",
        "Stage" => "clapperboard",
        "Inspector" => "sliders-horizontal",
        "Block library" => "grid-3x3",
        "Output" => "activity",
        "Transport" => "cable",
        "Schedule" => "sun",
        "DMX models" => "box",
        "Channel test" => "scan",
        "Event input" => "paddles",
        "Pixel map" => "circle-dot",
        "Fixtures" => "lamp-ceiling",
        "Layers" => "layers",
        "Projects" => "folder",
        "History" => "rotate-ccw",
        "Overview" => "overview",
        "Map" => "axis-3d",
        "Signals" => "audio-waveform",
        "Diagnostics" => "terminal",
        "Node" => "workflow",
        "Block guide" => "help",
        "Control" => "bookmark",
        "Fixture setup" => "settings-2",
        "Widgets" => "panels-top-left",
        _ => "grip-vertical",
    }
}

pub fn category(name: &str) -> &'static str {
    match name {
        "Assign" => "workflow",
        "Action" => "activity",
        "Combine" => "combine",
        "Convert" => "convert",
        "Create" => "spark",
        "Filter" => "filter",
        "Global" => "locate",
        "Light" => "sun",
        "Modify" => "sliders-horizontal",
        "Pick" => "pointer",
        "Script" => "code-xml",
        "Setup" => "settings-2",
        "Spatial" => "axis-3d",
        "Test" => "activity",
        "Transition" => "audio-waveform",
        _ => "grid-3x3",
    }
}

// Keep the layout's virtual IDs stable while grouping the Widget menu by task.
const GROUPS: [(&str, &[&str]); 4] = [
    (
        "Rig",
        &["Fixtures", "Fixture setup", "Stage", "Map", "Pixel map"],
    ),
    (
        "Programming",
        &[
            "Stack",
            "Block library",
            "Inspector",
            "Layers",
            "Overview",
            "Block guide",
        ],
    ),
    (
        "Output",
        &[
            "Output",
            "Transport",
            "Schedule",
            "DMX models",
            "Channel test",
        ],
    ),
    (
        "Session & inputs",
        &[
            "Projects",
            "History",
            "Signals",
            "Event input",
            "Diagnostics",
            "Node",
        ],
    ),
];
pub fn widget_rows() -> Vec<(String, String)> {
    GROUPS
        .iter()
        .flat_map(|(_, group)| {
            group
                .iter()
                .map(|name| (format!("open:{name}"), name.to_string()))
        })
        .collect()
}
impl Studio {
    pub fn widget_menu(&self, c: &mut Canvas, m: &Popup) {
        let width = 424.;
        let r = rect(
            (m.pos.x - 18.).min(self.size.x - width - 10.).max(8.),
            59.,
            width,
            454.,
        );
        c.fill(r.shift(p(0., 4.)).inset(-2.), 12., BG);
        c.outline(r, 10., BASE, 0x46627c);
        c.hit(r, "body", "Widgets");
        self.widget_grid(c, r, &m.rows);
    }
    pub fn widget_grid(&self, c: &mut Canvas, r: Box2, rows: &[(String, String)]) {
        c.fill(r.part(211., 12., 1., r.h - 24.), 0., EDGE);
        c.fill(r.part(12., 226., r.w - 24., 1.), 0., EDGE);
        let mut start = 0;
        for (i, (name, group)) in GROUPS.iter().enumerate() {
            let q = r.part(
                10. + (i % 2) as f32 * 212.,
                9. + (i / 2) as f32 * 223.,
                192.,
                208.,
            );
            c.caption(q.part(10., 0., 170., 27.), &name.to_uppercase(), 11.5, MINT);
            let step = 180. / group.len() as f32;
            for (j, (k, title)) in rows.iter().skip(start).take(group.len()).enumerate() {
                self.menu_row(c, q.part(0., 28. + step * j as f32, q.w, step), k, title);
            }
            start += group.len();
        }
    }
    pub fn action_icon(&self, key: &str) -> &'static str {
        if key=="dial:wheel"{return "sliders-horizontal"}
        if key=="dial:hand"{return "locate"}
        if let Some(action) = key.strip_prefix("shelf:") {
            return match action.split(':').next().unwrap_or("") {
                "star" | "favorites" => "bookmark",
                "recent" => "rotate-ccw",
                "suggest" => "spark",
                "all" => "blocks",
                "delete" | "exclude" | "confirm" | "clear" | "forget" => "trash",
                "new" | "include" => "plus",
                "manage" | "rename" => "pencil",
                "favup" | "blockup" | "groupup" | "favdown" | "blockdown" | "groupdown" => "grip-vertical",
                _ => "layers",
            };
        }
        if let Some(name) = key
            .strip_prefix("open:")
            .or_else(|| key.strip_prefix("placewidget:")?.splitn(3, ':').nth(2))
        {
            return widget(name);
        }
        match key {
            "art:load" => "folder-open",
            "art:visibility" => "eye",
            "art:opacity" => "sun",
            "art:move" | "art:x" | "art:y" => "locate",
            "art:width" | "art:reset" => "scan",
            "art:clear" => "x",
            "scene:load" | "scene:menu" => "box",
            "scene:clear" => "x",
            "scene:fit" | "home" => "scan",
            "scene:handles" => "locate",
            _ if key.starts_with("scene:") || key.starts_with("cube:") => "axis-3d",
            "reference" => "eye",
            "dmx:source:lightness" => "sun",
            "dmx:source:value" => "activity",
            "dmx:source:red" | "dmx:source:green" | "dmx:source:blue" | "dmx:source:white" => {
                "circle-dot"
            }
            "dmx:source:pan" | "dmx:source:tilt" => "axis-3d",
            "dmx:source:speed" | "dmx:source:duration" => "motion",
            "dmx:source:channel" => "cable",
            "dmx:source:constant" => "diamond",
            "widgets" => widget("Widgets"),
            "op:open" => "clapperboard",
            "showtab:3" | "op:tab:3" | "op:capture" | "look:back" => "looks",
            _ if key.starts_with("expose:") => "looks",
            "pause" if self.paused => "play",
            "pause" => "pause",
            "black" if self.black => "eye",
            "black" => "eye-off",
            "help" | "guide" => "help",
            "keymove" => "git-branch",
            "contextedit" => "pencil",
            "help:stack" => "git-branch",
            "help:block" => "blocks",
            "help:show" => "clapperboard",
            "help:close" => "x",
            "led" => "grid-3x3",
            "save" => "save",
            "load" => "folder-open",
            "undo" => "undo-2",
            "redo" => "redo-2",
            "blockmenu" => "ellipsis",
            "exchange" => "convert",
            "fit" => "scan",
            "reset" => "rotate-ccw",
            "reduce" => "motion",
            "one" => "git-branch",
            "drivers" => "cable",
            _ if key.starts_with("driversfor:") || key.starts_with("drive:") => "cable",
            _ if key.starts_with("recipe:") => "git-branch",
            _ if key.starts_with("undrive:") => "unplug",
            _ if key.starts_with("removeparam:") || key.starts_with("deleteparam:") => "trash",
            "newparam" => "plus",
            "blockshape" => "blocks",
            "duplicate" => "copy-plus",
            "copy" => "copy",
            "copy:one" => "box",
            "cut" => "scissors",
            "paste" => "clipboard",
            "bypass" => "power",
            "remove:one" => "minus",
            "remove" => "trash",
            "install" => "download",
            "palette" => "commands",
            "bindings" => "settings-2",
            "display:scale" => "sliders-horizontal",
            "display:0" => "panels-top-left",
            "display:100" => "rotate-ccw",
            "display:q0" => "activity",
            "display:q1" => "scan",
            "display:q2" => "motion",
            "field:query" => "search",
            "quick" | "quick:toggle" => "pencil",
            _ => match key.split(':').next().unwrap_or("") {
                "display" => "settings-2",
                "phonepin" | "pin" => "bookmark",
                "block" | "select" | "add" => "blocks",
                "field" => "pencil",
                "drive" | "owner" => "cable",
                "fixture" => "lamp-ceiling",
                "applygroups" => "workflow",
                "layer" => "layers",
                "removelayer" | "droplayer" => "trash",
                "emptylayer" => "minus",
                "cancel" => "x",
                "slider" | "inline" => "sliders-horizontal",
                _ => "chevron-right",
            },
        }
    }

    pub fn menu_row(&self, c: &mut Canvas, q: Box2, key: &str, title: &str) {
        let mobile = crate::phone::compact(self.size);
        let hot = q.has(self.at);
        let name = key.strip_prefix("open:");
        let choice = key.strip_prefix("option:").and_then(|s| s.split_once(':'));
        let selected = if let Some(x) = key.strip_prefix("display:") {
            if let Some(q) = x.strip_prefix('q') {
                q.parse::<usize>().ok() == Some(self.display.quality)
            } else {
                x.parse::<u16>().ok() == Some(self.display.percent)
            }
        } else if let Some(x) = key.strip_prefix("placewidget:") {
            let mut parts = x.splitn(3, ':');
            let id = parts.next().and_then(|s| s.parse().ok());
            parts.next() == Some("4") && id.and_then(|i| self.layout.kind(i)) == Some(title)
        } else if let Some((index, prop)) = choice {
            self.read(prop)
                .as_u64()
                .is_some_and(|v| Some(v) == index.parse().ok())
        } else if let Some(view) = key.strip_prefix("scene:") {
            self.camera.matches_view(view)
        } else if let Some(source) = key.strip_prefix("dmx:source:") {
            self.models_read("source").as_str() == Some(source)
        } else if let Some(panel) = name {
            let current = self.layout.phone.panel.as_str();
            mobile && (panel == current || current.is_empty() && panel == "Stack")
        } else {
            matches!(key, "drivers" if self.inline_drivers) || key == "reduce" && self.reduced
        };
        if selected || hot {
            c.fill(q.inset(1.), 6., if hot { HOVER } else { 0x1a3539 });
        }
        let tone = if key.starts_with("droplayer:")
            || key.starts_with("emptylayer:")
            || matches!(key, "remove" | "remove:one" | "art:clear")
        {
            ROSE
        } else if hot || selected {
            MINT
        } else {
            DIM
        };
        let narrow = q.w < 174.;
        let gutter = if narrow { 7. } else { 10. };
        let side = if narrow { 15. } else { 17. };
        let start = gutter + side + if narrow { 7. } else { 10. };
        let icon = if choice.is_some() && key.ends_with(":prop:Layer") {
            Some("layers")
        } else if choice.is_some() {
            match title {
                "Sawtooth" => Some("sawtooth"),
                "Triangle" => Some("triangle-wave"),
                "Sine" => Some("sine"),
                _ => None,
            }
        } else {
            Some(self.action_icon(key))
        };
        if let Some(icon) = icon {
            let color = match key {
                "dmx:source:red" => 0xff7777,
                "dmx:source:green" => 0x78dfa9,
                "dmx:source:blue" => BLUE,
                "dmx:source:white" => WHITE,
                _ => tone,
            };
            c.icon(q.at() + p(gutter, (q.h - side) * 0.5), icon, side, color);
        }
        let start = if icon.is_some() { start } else { gutter };
        let label = title;
        let text_size = if narrow {
            12.5
        } else if mobile {
            13.
        } else {
            13.5
        };
        let binding = self.bindings.hint(key);
        let hint = if mobile && !title.contains("    ") {
            ""
        } else {
            binding.as_str()
        };
        let label = if !hint.is_empty() {
            label.split_once("    ").map_or(label, |(_, t)| t)
        } else {
            label
        };
        let available = q.w - start - gutter;
        let spare = available - crate::panel_kit::width(label, text_size) - 6.;
        let mut trail = 0.;
        if key == "display:scale" || key == "display" {
            trail = 18.;
            c.icon(
                q.at() + p(q.w - gutter - 15., (q.h - 15.) * 0.5),
                "chevron-right",
                15.,
                DIM,
            );
        } else if !hint.is_empty() && spare > crate::panel_kit::width(hint, 11.) {
            trail = crate::panel_kit::width(hint, 11.) + 8.;
            c.right(q.part(q.w - gutter - trail, 0., trail, q.h), hint, 11., DIM);
        } else if spare > 16. && (selected || !mobile && name.is_some() && hot) {
            trail = 18.;
            c.icon(
                q.at() + p(q.w - gutter - 15., (q.h - 15.) * 0.5),
                if selected { "check" } else { "plus" },
                15.,
                MINT,
            );
        }
        c.caption(
            q.part(start, 0., available - trail, q.h),
            label,
            text_size,
            if selected { MINT } else { WHITE },
        );
        c.hit(q, format!("menu:{key}"), title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_have_distinct_bundled_symbols() {
        let icons: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../assets/icons.json")).unwrap();
        let mut seen = BTreeSet::new();
        assert_eq!(
            widget_rows()
                .iter()
                .map(|r| r.1.as_str())
                .collect::<BTreeSet<_>>(),
            KINDS.into_iter().collect()
        );
        for kind in KINDS {
            let symbol = widget(kind);
            assert_ne!(symbol, "grip-vertical");
            assert!(seen.insert(symbol), "{kind}");
            assert!(!icons[symbol].is_empty());
        }
        for paths in icons.values() {
            for svg in paths {
                assert!(vello::kurbo::BezPath::from_svg(svg).is_ok());
            }
        }
    }

    #[test]
    fn look_actions_use_the_same_symbol_and_stay_distinct_from_layers() {
        let s = Studio::new();
        let icons: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../assets/icons.json")).unwrap();
        for key in ["showtab:3", "op:tab:3", "op:capture", "expose:min:Value"] {
            assert_eq!(s.action_icon(key), "looks");
        }
        assert_ne!(icons["looks"], icons[widget("Layers")]);
        assert_ne!(icons["looks"], icons["cues"]);
    }

    #[test]
    fn actions_and_categories_share_one_click_area_with_their_icons() {
        let mut s = Studio::new();
        let mut canvas = Canvas::default();
        for size in [p(320., 568.), p(844., 390.), p(850., 600.), p(1440., 900.)] {
            s.frame(size);
            for trigger in ["widgets", "blockmenu", "help", "phoneactions"] {
                s.action(trigger);
                let menu = s.popup.as_ref().unwrap();
                for (key, title) in &menu.rows {
                    assert_ne!(s.action_icon(key), "chevron-right", "{key}");
                    let row = rect(10., 10., 146., 36.);
                    canvas.ops.clear();
                    canvas.hits.clear();
                    s.menu_row(&mut canvas, row, key, title);
                    assert!(canvas.ops.iter().any(|op| matches!(op, Shape::Icon(..))));
                    assert_eq!(canvas.hits.len(), 1);
                    let target = format!("menu:{key}");
                    for x in [16., 80., 140.] {
                        assert_eq!(canvas.find(p(row.x + x, 28.)).unwrap().key, target);
                    }
                }
                s.popup = None;
            }
        }
        s.categories("categories");
        for (key, _) in &s.popup.as_ref().unwrap().rows {
            let Some(group) = key.strip_prefix("category:") else { continue };
            if !group.is_empty() {
                assert_ne!(category(group), "grid-3x3", "{group}");
            }
        }
    }
}
