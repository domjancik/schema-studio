//! Adapt the engine's authoring contract to the reusable reference model.
use crate::*;
use ui_core::interaction::{Parameter, Reference, wrap};
#[derive(Default)]
pub(crate) struct Guide {
    pub host: embedded::Host,
    pub query: String,
    pub key: String,
    field: String,
    results: Vec<&'static str>,
    hover: Option<(String, f32)>,
    pub peek: bool,
}
fn lesson(k: &str) -> (&'static str, &'static str) {
    match k {
        "Modify.Value.Map" => (
            "Map Source Min and Source Max to the output interval between Minimum and Maximum.",
            "Feed an Oscillator into Map range. Set Minimum to 0.2 and Maximum to 0.8 to keep the result between those values.",
        ),
        "Create.Value.LFO" => (
            "Generate a repeating value over time. Period sets the duration of one cycle.",
            "Choose Sine and a two-second period. Use the result to drive Value on Dim color.",
        ),
        "Create.Color" => (
            "Generate a color for the current fixture or pixel bank.",
            "Choose a hue and place Dim color below it to animate brightness separately.",
        ),
        "Modify.Color.Dim" => (
            "Value sets brightness. At 0 the result is black. At 1 the input RGB stays unchanged.",
            "Add Solid color above this Block. Attach an Oscillator driver to Value to pulse the light.",
        ),
        "Convert.Value.ToColor" => (
            "",
            "Feed an Oscillator into the conversion and watch the output swatch.",
        ),
        "Combine.Multiply" => (
            "Multiply the input values together.",
            "Multiply a changing value by 0.5 to halve its amplitude.",
        ),
        "Modify.Value.Invert" => (
            "Reverse a normalized value.",
            "An input of 0.25 produces 0.75.",
        ),
        "Create.Value" => (
            "Supply a constant numeric value.",
            "Set Value to 0.5 and use it as an input to Multiply.",
        ),
        "Spatial.Axis" => (
            "Read a coordinate on a chosen spatial axis.",
            "Place two fixtures at different X coordinates and compare their values on the X axis.",
        ),
        LOOK_MODIFIER => (
            "Adjust the incoming look without editing the source Stack.",
            "Raise Tint Mix to introduce Tint. Expose Gain to control brightness from Perform.",
        ),
        crate::layers::ABOVE => (
            "Read the result of a higher layer on this fixture.",
            "Choose a populated layer above this one, then add a modifier below this Block.",
        ),
        _ if k.starts_with("Transition.") => (
            "Blend running inputs across a transition.",
            "Try it with two distinct colors and watch the intermediate values.",
        ),
        _ => ("", ""),
    }
}
fn field_hint(k: &str, name: &str) -> &'static str {
    match (k, name) {
        ("Modify.Value.Map", "Minimum") => "Result at Source Min (zero by default).",
        ("Modify.Value.Map", "Maximum") => "Result at Source Max (one by default).",
        ("Create.Value.LFO", "Period") => "Seconds per cycle. Smaller values run faster.",
        ("Create.Value.LFO", "Type") => "Wave shape of each cycle.",
        ("Modify.Color.Dim", "Value") => "Zero gives black. One preserves incoming brightness.",
        (LOOK_MODIFIER, "Gain") => "Multiplier applied to the incoming value.",
        (LOOK_MODIFIER, "Tint Mix") => "How much of Tint is mixed into the input colors.",
        _ => "",
    }
}
fn display(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return if s.is_empty() {
            "Unset".into()
        } else {
            s.into()
        };
    }
    if let Some(x) = v.as_f64() {
        return x.to_string();
    }
    short(&v.to_string(), 80)
}
fn catalog() -> &'static [Reference] {
    static ENTRIES: std::sync::OnceLock<Vec<Reference>> = std::sync::OnceLock::new();
    ENTRIES.get_or_init(|| {
        scenic::catalog()
            .iter()
            .map(|b| {
                let get = |key: &str| b.info.get(key).unwrap_or(&Value::Null);
                let info = |key: &str| get(key).as_str().unwrap_or("Unspecified").to_owned();
                let (lesson_summary, example) = lesson(b.key);
                let metadata = |key: &str| get(key).as_str().unwrap_or_default().trim();
                let summary = if lesson_summary.is_empty() {
                    metadata("summary")
                } else {
                    lesson_summary
                };
                let description = metadata("description");
                let (input, output) = (info("inputs"), info("output"));
                let fields = b
                    .defaults
                    .iter()
                    .map(|(name, v)| {
                        let choices: Vec<_> = get("options")[name]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(display)
                            .collect();
                        let default = v
                            .as_u64()
                            .and_then(|n| choices.get(n as usize))
                            .cloned()
                            .unwrap_or_else(|| display(v));
                        let mut hint = field_hint(b.key, name).to_owned();
                        if let Some(modes) = get("mode_properties").as_array() {
                            let labels = modes
                                .iter()
                                .enumerate()
                                .filter_map(|(i, row)| {
                                    row.as_array()?
                                        .iter()
                                        .any(|k| k == name)
                                        .then(|| get("options")["Mode"][i].as_str())
                                        .flatten()
                                })
                                .collect::<Vec<_>>();
                            if !labels.is_empty() && labels.len() < modes.len() {
                                hint.push_str(&format!(
                                    " Available in {} mode.",
                                    labels.join(" or ")
                                ));
                            }
                        }
                        let range = &get("property_ranges")[name];
                        if !range.is_null() {
                            hint.push_str(&format!(" Range {}.", display(range)))
                        }
                        if let Some(t) = get("driver_types")[name].as_str() {
                            hint.push_str(&format!(" Driver input · {t}."))
                        }
                        if get("driver_exclusions")
                            .as_array()
                            .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(name)))
                        {
                            hint.push_str(" Cannot be driven.")
                        }
                        Parameter {
                            key: name.clone(),
                            kind: get("parameter_types")[name]
                                .as_str()
                                .unwrap_or("Parameter")
                                .into(),
                            default,
                            hint: hint.trim().into(),
                            choices,
                        }
                    })
                    .collect();
                Reference {
                    key: b.key.into(),
                    title: title(b.key),
                    summary: summary.into(),
                    description: description.into(),
                    example: example.into(),
                    input,
                    output,
                    fields,
                }
            })
            .collect()
    })
}
#[test]
fn engine_help_exposes_searchable_details_without_expanding_hover_text() {
    let map = reference("Modify.Value.RunningMap").unwrap();
    assert!(map.summary.contains("recent lows"));
    assert!(map.description.contains("Filter Time"));
    assert!(map.rank("flat signal").is_some());
    assert!(!map.summary.contains("flat signal"));
    let gray = reference("Convert.Value.ToColor").unwrap();
    assert!(gray.description.contains("incoming pixel map"));
    assert!(!gray.example.is_empty());
}

fn reference(k: &str) -> Option<&'static Reference> {
    catalog().iter().find(|a| a.key == k)
}

impl Studio {
    fn guide_context(&self, control: &str) -> Option<(&'static Reference, String)> {
        let key = control
            .strip_prefix("guide:")
            .or_else(|| control.strip_prefix("add:"))
            .or_else(|| control.strip_prefix("pick:"));
        if let Some(article) = key.and_then(reference) {
            return Some((article, String::new()));
        }
        let mut parts = control.split(':');
        let n = match parts.next()? {
            "block" | "inline" | "fold" | "exchange" => {
                self.visible_root()?.find(parts.next()?.parse().ok()?)?
            }
            "slider" | "field" | "drive" | "enum" | "switch" | "swatch" | "prop" | "min"
            | "max" => self.doc.node()?,
            _ => return None,
        };
        let field = control
            .split_once("prop:")
            .map(|(_, s)| s)
            .or_else(|| control.strip_prefix("drive:"))
            .unwrap_or_default();
        Some((reference(&n.behavior)?, field.into()))
    }
    pub(crate) fn guide_search(&mut self, text: &str) -> Result<(), String> {
        let mut results: Vec<_> = catalog()
            .iter()
            .filter_map(|a| Some((a.rank(text)?, a.title.as_str(), a.key.as_str())))
            .collect();
        results.sort_unstable();
        let g = &mut self.nav.guide;
        g.query = text.trim().into();
        g.results = results.into_iter().map(|x| x.2).collect();
        self.reset_guide_scroll();
        Ok(())
    }
    fn reset_guide_scroll(&mut self) {
        for (i, _) in self.layout.tiles(self.size).panes {
            if self.layout.kind(i) == Some("Block guide") {
                self.scroll.insert(i, 0.);
            }
        }
    }
    pub(crate) fn open_guide(&mut self, topic: &str, source: Option<Launch>) -> Result<(), String> {
        if self.picker.is_some() {
            self.nav.guide.peek = !self.nav.guide.peek;
            return Ok(());
        }
        if topic == "clear" {
            return self.guide_search("");
        }
        let h = if self.nav.keyboard {
            self.canvas
                .hits
                .iter()
                .find(|h| h.key == self.focus && h.pane == self.nav.focus)
        } else {
            self.canvas.find(self.at)
        };
        let context = h.and_then(|h| self.guide_context(&h.key));
        let source = source.or_else(|| h.and_then(|h| Launch::new(h.pane, h.r, h.r.center())));
        let (key, field) = if let Some(a) = reference(topic) {
            (a.key.clone(), String::new())
        } else if topic == "selection" {
            (String::new(), String::new())
        } else if let Some((a, prop)) = context {
            (a.key.clone(), prop)
        } else {
            (String::new(), String::new())
        };
        if self.nav.guide.key != key {
            self.nav.guide.host.close();
        }
        self.nav.guide.key = key;
        self.nav.guide.field = field;
        self.nav.guide.query.clear();
        self.browser.editing = false;
        if self.layout.kind(self.nav.focus) != Some("Block guide")
            && (phone::compact(self.size) || !self.reuse_widget("Block guide", 0))
        {
            self.show_from("Block guide", source);
        }
        self.reset_guide_scroll();
        Ok(())
    }
    pub(crate) fn guide_panel(&mut self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let g = &mut self.nav.guide;
        let mut y = 10. - offset;
        let w = r.w - 24.;
        let mut row = |h: f32| {
            let q = r.part(12., y, w, h);
            y += h;
            q
        };
        let q = row(40.);
        let search = q.part(0., 0., w - 39., 34.);
        c.outline(search, 6., BG, EDGE);
        c.icon(search.at() + p(8., 9.), "search", 15., DIM);
        c.caption(
            search.part(30., 0., search.w - 36., 34.),
            if g.query.is_empty() {
                "Search Blocks and parameters"
            } else {
                &g.query
            },
            12.,
            WHITE,
        );
        c.hit(search, "field:guidequery", "Search Block guide");
        let searching = !g.query.is_empty();
        c.action(
            q.part(w - 33., 0., 33., 34.),
            if searching {
                "guide:clear"
            } else {
                "guide:selection"
            },
            if searching { "x" } else { "locate" },
            if searching {
                "Clear search"
            } else {
                "Follow selection"
            },
            if g.key.is_empty() { MINT } else { WHITE },
        );
        if searching {
            c.section(row(28.), "search", "Results", &g.results.len().to_string());
            if g.results.is_empty() {
                c.caption(row(28.), "No matches · try a parameter name", 12., DIM)
            }
            for key in &g.results {
                let q = row(40.);
                if !q.intersects(r) {
                    continue;
                }
                c.row(q, format!("guide:{key}"), false, &title(key));
                block::chip(c, q.at() + p(5., 6.), key, 27.);
                c.caption(q.part(42., 0., w - 44., 21.), &title(key), 13., WHITE);
                c.caption(q.part(42., 19., w - 44., 18.), key, 11., DIM);
            }
            return y;
        }
        let article = if g.key.is_empty() {
            self.doc.node().and_then(|n| reference(&n.behavior))
        } else {
            reference(&g.key)
        };
        let Some(a) = article else {
            c.caption(row(34.), "Select a Block or search the guide.", 13., DIM);
            return y;
        };
        let q = row(51.);
        block::chip(c, q.at() + p(0., 5.), &a.key, 35.);
        c.caption(q.part(45., 1., w - 46., 22.), &a.title, 16., WHITE);
        c.caption(q.part(45., 23., w - 46., 19.), &a.key, 11., DIM);
        if embedded::supported(&a.key) {
            let area = row(0.);
            g.host
                .present(c.pane, area, r, &a.key, self.tick, self.last);
            let h = self.nav.guide.host.panel(c, area, &a.key, self);
            row(h + 8.);
        }
        let g = &self.nav.guide;
        macro_rules! paragraph {
            ($text:expr,$color:expr) => {{
                for line in wrap($text, w - 3., |t| panel_kit::width(t, 12.5)) {
                    c.caption(row(18.), &line, 12.5, $color)
                }
            }};
        }
        // Keep the tooltip short. The full description often repeats the summary.
        if a.description.is_empty() {
            paragraph!(&a.summary, WHITE);
        } else {
            paragraph!(&a.description, WHITE);
        }
        row(5.);
        c.section(row(26.), "workflow", "Signal", "");
        paragraph!(&format!("Input   ·   {}", a.input), DIM);
        paragraph!(&format!("Output   ·   {}", a.output), MINT);
        if !a.example.is_empty() {
            row(7.);
            c.section(row(25.), "spark", "Try it", "");
            paragraph!(&a.example, WHITE);
        }
        row(8.);
        c.section(row(27.), "sliders-horizontal", "Parameters", "Defaults");
        if a.fields.is_empty() {
            paragraph!("No editable parameters", DIM)
        }
        for f in a
            .fields
            .iter()
            .filter(|f| f.key == g.field)
            .chain(a.fields.iter().filter(|f| f.key != g.field))
        {
            let q = row(26.);
            c.fill(q, 5., if f.key == g.field { 0x1c3b3b } else { 0x1b2535 });
            c.caption(
                q.part(7., 0., w * 0.63, 26.),
                &f.key,
                13.,
                if f.key == g.field { MINT } else { WHITE },
            );
            c.right(q.part(w * 0.64, 0., w * 0.36 - 7., 26.), &f.kind, 11., DIM);
            paragraph!(&format!("Default · {}", f.default), MINT);
            paragraph!(&f.hint, DIM);
            if !f.choices.is_empty() {
                paragraph!(&f.choices.join("  /  "), DIM)
            }
            row(7.);
        }
        y
    }
    pub(crate) fn paint_guide_hint(&mut self, c: &mut Canvas) {
        if self.drag.is_some()
            || self.field.is_some()
            || self.popup.is_some()
            || self.palette.is_some()
            || self.selector.is_some()
            || self.nav.carry.is_some()
            || self.nav.arrange.is_some()
        {
            self.nav.guide.hover = None;
            return;
        }
        let forced = self.nav.guide.peek && self.picker.is_some();
        let (a, field, anchor) = if forced {
            let m = self.picker.as_ref().unwrap();
            let Some(a) = m.current_key().and_then(reference) else {
                return;
            };
            (a, String::new(), m.bounds)
        } else {
            if self.touch_input || self.nav.keyboard {
                return;
            }
            let Some(h) = c.find(self.at) else {
                self.nav.guide.hover = None;
                return;
            };
            let Some((a, f)) = self.guide_context(&h.key) else {
                self.nav.guide.hover = None;
                return;
            };
            if !self
                .nav
                .guide
                .hover
                .as_ref()
                .is_some_and(|(k, _)| k == &h.key)
            {
                self.nav.guide.hover = Some((h.key.clone(), self.time));
                return;
            }
            if self.time - self.nav.guide.hover.as_ref().unwrap().1 < 0.62 {
                return;
            }
            (a, f, h.r)
        };
        let w = 320f32.min(self.size.x - 16.);
        let prop = a.field(&field);
        let detail = if let Some(f) = prop {
            format!("{} · default {}  {}", f.kind, f.default, f.hint)
        } else {
            a.summary.clone()
        };
        let lines = wrap(&detail, w - 27., |t| panel_kit::width(t, 12.));
        let height = 73. + 17. * lines.len() as f32;
        let x = if anchor.end().x + 10. + w <= self.size.x - 8. {
            anchor.end().x + 10.
        } else {
            anchor.x - w - 10.
        };
        let y = if x < 8. {
            if anchor.y > height + 12. {
                anchor.y - height - 9.
            } else {
                anchor.end().y + 8.
            }
        } else {
            anchor.y
        };
        let q = rect(
            x.max(8.),
            y.min(self.size.y - height - 8.).max(8.),
            w,
            height,
        );
        c.outline(q, 8., BASE, 0x407a72);
        c.caption(
            q.part(12., 6., w - 78., 22.),
            if prop.is_some() { &field } else { &a.title },
            13.5,
            MINT,
        );
        c.right(
            q.part(w - 72., 6., 60., 22.),
            &self.bindings.hint("guide"),
            11.,
            DIM,
        );
        for (i, line) in lines.iter().enumerate() {
            c.caption(
                q.part(12., 29. + 17. * i as f32, w - 24., 17.),
                line,
                12.,
                WHITE,
            )
        }
        c.caption(
            q.part(12., height - 42., w - 24., 18.),
            &format!("Input · {}", a.input),
            11.5,
            DIM,
        );
        c.caption(
            q.part(12., height - 24., w - 24., 18.),
            &format!("Output · {}", a.output),
            11.5,
            DIM,
        );
    }
}
