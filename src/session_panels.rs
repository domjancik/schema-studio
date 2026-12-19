use crate::*;

// User-entered project, stack and checkpoint names can be arbitrarily long.
fn name(c: &mut Canvas, r: Box2, text: &str, tone: u32) {
    if r.w > 6. {
        c.caption(r, text, 13., tone);
    }
}

fn halves(r: Box2) -> [Box2; 2] {
    let w = (r.w - 6.) * 0.5;
    [r.part(0., 0., w, 30.), r.part(w + 6., 0., w, 30.)]
}

impl Studio {
    pub fn session_panel(&self, c: &mut Canvas, _id: u32, r: Box2, kind: &str, offset: f32) -> f32 {
        let mut y = 10. - offset;
        let w = r.w - 24.;
        macro_rules! next {
            ($h:expr) => {{
                let row = r.part(12., y, w, $h);
                y += $h;
                row
            }};
        }
        if kind == "Overview" {
            return self.block_overview(c, r, y);
        }
        if kind == "History" {
            c.section(next!(28.), "undo-2", "Local draft", "");
            if self.node.signed_in() {
                c.action(
                    next!(36.),
                    "node:snapshots",
                    "bookmark",
                    "Node snapshots & startup",
                    MINT,
                );
            }
            let [a, b] = halves(next!(36.));
            for (q, key, icon, label, count) in [
                (a, "undo", "undo-2", "Undo", self.undo.len()),
                (b, "redo", "redo-2", "Redo", self.redo.len()),
            ] {
                let text = if w >= 218. {
                    format!("{label}  {count}")
                } else {
                    label.into()
                };
                c.action(q, key, icon, &text, if count == 0 { MUTED } else { WHITE });
            }
            let q = next!(36.);
            let end = if w >= 228. { (w * 0.4).min(140.) } else { 32. };
            c.action(
                q.part(0., 0., w - end - 6., 30.),
                "checkpoint",
                "plus",
                "Checkpoint",
                MINT,
            );
            c.action(
                q.part(w - end, 0., end, 30.),
                "open:Projects",
                "folder",
                "Projects",
                WHITE,
            );

            c.section(
                next!(30.),
                "bookmark",
                "Draft checkpoints",
                &self.history.len().to_string(),
            );
            if self.history.is_empty() {
                c.label(next!(30.), "No checkpoints yet", 12., DIM);
            }
            for (j, (t, doc)) in self.history.iter().enumerate().rev() {
                let a = next!(34.);
                if a.y > r.end().y || a.end().y < r.y {
                    continue;
                }
                let hint = format!("Restore {t}  ·  {}", doc.project_name);
                c.row(a, format!("restore:{j}"), false, &hint);
                c.icon(a.at() + p(7., 10.), "bookmark", 14., LILAC);
                let action = if w >= 210. { 74. } else { 28. };
                name(c, a.part(29., 0., w - action - 29., a.h), t, WHITE);
                let hot = a.has(c.at);
                if action > 28. {
                    c.right(
                        a.part(w - action, 0., action - 28., a.h),
                        "Restore",
                        12.,
                        if hot { MINT } else { DIM },
                    );
                }
                c.icon(
                    a.at() + p(w - 21., 10.),
                    "rotate-ccw",
                    14.,
                    if hot { MINT } else { DIM },
                );
                if hot && r.has(c.at) {
                    c.port_hint = Some(hint);
                }
            }
            for (j, (label, _)) in self.legacy_marks.iter().enumerate() {
                c.action(
                    next!(34.),
                    &format!("recovermark:{j}"),
                    "rotate-ccw",
                    &format!("Recover · {label}"),
                    GOLD,
                );
            }
            y += 6.;
            c.section(
                next!(30.),
                "undo-2",
                "Undo to before",
                &self.undo.len().to_string(),
            );
            if self.undo.is_empty() {
                c.label(next!(30.), "No edits to undo", 12., DIM);
            }
            for (j, (doc, t)) in self.undo.iter().enumerate().rev() {
                let text_width = crate::panel_kit::width(t, 13.);
                let split = if text_width > w - 71. {
                    t.split_once('·')
                        .or_else(|| t.rsplit_once(' '))
                        .map(|(a, b)| (a.trim(), b.trim()))
                        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
                } else {
                    None
                };
                let a = next!(if split.is_some() { 42. } else { 32. });
                if a.y > r.end().y || a.end().y < r.y {
                    continue;
                }
                let depth = self.undo.len() - j;
                let hot = a.has(c.at);
                let fixture = &doc.subject;
                let context = format!("{fixture}  ·  L{}", doc.layer + 1);
                let hint = format!("Undo to before {t}  ·  {context}  ·  {}", doc.project_name);
                c.row(a, format!("jump:{j}"), false, &hint);
                let m = a.at() + p(14., a.h * 0.5);
                if depth > 1 {
                    c.line(m - p(0., a.h * 0.5), m, 2., EDGE);
                }
                if j > 0 {
                    c.line(m, m + p(0., a.h * 0.5), 2., EDGE);
                }
                let tone = if hot || depth == 1 { MINT } else { MUTED };
                c.dot(m, 4., tone);
                if depth > 1 && !hot {
                    c.dot(m, 2.5, BASE);
                }
                let reserve = if w > 314. && text_width < w - 184. {
                    114.
                } else {
                    0.
                };
                if let Some((subject, action)) = split {
                    c.caption(a.part(29., 3., w - 70., 18.), subject, 13., WHITE);
                    c.caption(a.part(29., 21., w - 70., 17.), action, 12., DIM);
                } else {
                    name(c, a.part(29., 0., w - 70. - reserve, a.h), t, WHITE);
                }
                if reserve > 0. {
                    c.right(
                        a.part(w - 40. - reserve, 0., reserve - 8., 32.),
                        &context,
                        11.,
                        DIM,
                    );
                }
                c.right(
                    a.part(w - 40., 0., 32., a.h),
                    &format!("−{depth}"),
                    12.,
                    tone,
                );
                if hot && r.has(c.at) {
                    c.port_hint = Some(hint);
                }
            }
            return y;
        }

        let q = next!(36.);
        let project = &self.doc.project;
        c.row(
            q,
            "field:name",
            false,
            &format!("Rename project  ·  {}", project.name),
        );
        c.icon(q.at() + p(6., 9.), "folder-open", 18., MINT);
        name(c, q.part(32., 0., w - 64., q.h), &project.name, WHITE);
        c.icon(
            q.at() + p(w - 22., 11.),
            "pencil",
            14.,
            if q.has(c.at) { MINT } else { DIM },
        );
        c.section(
            next!(30.),
            "save",
            "Save slots",
            &if w < 180. {
                format!("#{}", self.slot_name)
            } else {
                format!("Slot {} selected", self.slot_name)
            },
        );
        for (i, t) in self.names.iter().enumerate() {
            let j = i + 1;
            let on = j == self.slot_name;
            let q = next!(32.);
            let empty = t.is_empty() || t == "Empty";
            let label = if empty { "Empty" } else { t };
            c.row(q, format!("slot:{j}"), on, &format!("Slot {j}  ·  {label}"));
            c.bold(
                q.at() + p(10., 9.),
                format!("{j:02}"),
                12.,
                if on { MINT } else { MUTED },
            );
            name(
                c,
                q.part(39., 0., w - 66., q.h),
                label,
                if empty { DIM } else { WHITE },
            );
            if on {
                c.icon(q.at() + p(w - 23., 8.), "check", 16., MINT);
            }
        }
        y += 6.;
        let [a, b] = halves(next!(36.));
        c.action(a, "save", "save", "Save", MINT);
        c.action(b, "load", "folder-open", "Load", WHITE);
        c.action(
            next!(39.).part(0., 0., w, 33.),
            "saveexport",
            "save",
            "Save + export bundle",
            MINT,
        );
        self.revision_rows(c, next!(92.));
        if self.revisions.previous[self.slot_name - 1] {
            c.action(
                next!(39.).part(0., 0., w, 33.),
                "op:recover",
                "rotate-ccw",
                "Recover previous save",
                GOLD,
            );
        }
        c.caption(
            next!(22.),
            "Bundle carries the engine scene only",
            12.,
            BLUE,
        );
        c.caption(
            next!(24.),
            "Slot also keeps cues, backups and layout",
            12.,
            DIM,
        );
        let q = next!(36.);
        let history = if w >= 288. { (w * 0.30).floor() } else { 32. };
        let new = if w >= 226. { (w * 0.25).floor() } else { 32. };
        c.action(q.part(0., 0., new, 30.), "new", "plus", "New", WHITE);
        c.action(
            q.part(new + 6., 0., w - history - new - 12., 30.),
            "seed",
            "spark",
            "Afterglow",
            WHITE,
        );
        c.action(
            q.part(w - history, 0., history, 30.),
            "open:History",
            "rotate-ccw",
            "History",
            WHITE,
        );

        c.section(
            next!(30.),
            "panels-top-left",
            "Workspace",
            &format!("Layout {}", self.layout_slot),
        );
        let compact = w < 320.;
        let q = next!(36.);
        let segment = if compact {
            w
        } else {
            (w * 0.31).clamp(108., 144.)
        };
        let cell = (segment - 12.) / 3.;
        for i in 0..3 {
            let n = i + 1;
            let a = q.part(i as f32 * (cell + 6.), 0., cell, 30.);
            let action = format!("layoutslot:{n}");
            c.btn(a, &action, &n.to_string(), self.layout_slot == n);
            if let Some(hit) = c.hits.last_mut().filter(|h| h.key == action) {
                hit.label = format!("Select layout {n}");
            }
        }
        let q = if compact {
            next!(36.)
        } else {
            q.part(segment + 6., 0., w - segment - 6., 36.)
        };
        let [a, b] = halves(q.part(0., 0., q.w - 38., 30.));
        for (area, key, icon, verb) in [
            (a, "layoutsave", "save", "Save"),
            (b, "layoutload", "folder-open", "Recall"),
        ] {
            let label = format!("{verb} layout");
            c.action(
                area,
                key,
                icon,
                if area.w >= 100. { &label } else { verb },
                WHITE,
            );
            if let Some(hit) = c.hits.last_mut().filter(|h| h.key == key) {
                hit.label = label;
            }
        }
        c.action(
            q.part(q.w - 32., 0., 32., 30.),
            "reset",
            "rotate-ccw",
            "Reset panels",
            ROSE,
        );

        c.section(
            next!(30.),
            "layers",
            "Saved stacks",
            &self.library.len().to_string(),
        );
        let [a, b] = halves(next!(36.));
        c.action(a, "savecontent", "bookmark", "Save stack", WHITE);
        c.action(b, "open:Layers", "layers", "Layers", WHITE);
        for (i, t) in self.library.iter().enumerate() {
            let q = next!(34.);
            if q.y > r.end().y || q.end().y < r.y {
                continue;
            }
            let groups = if w >= 256. { 88. } else { 33. };
            let single = q.part(0., 0., w - groups - 4., q.h);
            c.row(
                single,
                format!("apply:{i}"),
                false,
                &format!("Apply stack  ·  {}", t.name),
            );
            block::chip(c, q.at() + p(4., 5.), &t.root.behavior, 24.);
            name(c, q.part(36., 0., single.w - 85., q.h), &t.name, WHITE);
            c.right(
                q.part(single.w - 46., 0., 39., q.h),
                "Apply",
                12.,
                if single.has(c.at) { MINT } else { DIM },
            );
            let group_area = q.part(w - groups, 2., groups, 30.);
            c.action(
                group_area,
                format!("applygroups:{i}"),
                "workflow",
                "Groups",
                MINT,
            );
            let label = format!("Apply {} to groups · L{}", t.name, self.doc.layer + 1);
            if let Some(hit) = c
                .hits
                .last_mut()
                .filter(|h| h.key == format!("applygroups:{i}"))
            {
                hit.label = label.clone()
            }
            if group_area.has(c.at) {
                c.port_hint = Some(label)
            }
        }
        c.section(
            next!(30.),
            "download",
            "Exchange",
            if w < 239. { "In   /   Out" } else { "" },
        );
        for (key, title) in [
            ("project", "Project JSON"),
            ("bundle", "Bundle"),
            ("workspace", "Layout"),
            ("collection", "Stacks"),
            ("script", "ScenicScript"),
        ] {
            let q = next!(36.);
            let side = if w >= 239. {
                ((w - 128.) * 0.5).min(112.)
            } else {
                30.
            };
            let left = w - side * 2. - 12.;
            let t = q.part(0., 0., left, 30.);
            let edit = matches!(key, "project" | "script");
            if edit {
                c.row(t, format!("field:{key}"), false, &format!("Edit {title}"));
                c.icon(
                    t.at() + p(left - 19., 8.),
                    "pencil",
                    14.,
                    if t.has(c.at) { MINT } else { DIM },
                );
            }
            name(
                c,
                t.part(4., 0., left - if edit { 27. } else { 4. }, t.h),
                title,
                WHITE,
            );
            for (i, (op, verb)) in [("import", "Import"), ("export", "Export")]
                .iter()
                .enumerate()
            {
                let a = q.part(left + 6. + i as f32 * (side + 6.), 0., side, 30.);
                let icon = if i == 0 { "folder-open" } else { "download" };
                let action = format!("{op}:{key}");
                c.action(a, &action, icon, verb, WHITE);
                if let Some(hit) = c.hits.last_mut().filter(|h| h.key == action) {
                    hit.label = format!("{verb} {title}");
                }
                if a.has(c.at) && r.has(c.at) {
                    c.port_hint = Some(format!("{verb} {title}"));
                }
            }
        }
        y
    }

    fn block_overview(&self, c: &mut Canvas, r: Box2, mut y: f32) -> f32 {
        let w = r.w - 24.;
        let project = &self.doc.project;
        // The benchmark windows have fixed simultaneous target counts. In the
        // editor every layer is reachable, including projects beyond 100 Blocks.
        let (limit, columns) = match self.mode.as_str() {
            "scale" => (1000, 5),
            "scale100" | "live" | "sparse" | "interaction" => (100, 1),
            _ => (usize::MAX, ((w + 6.) / 406.).floor().max(1.) as usize),
        };
        let bench = limit != usize::MAX;
        let width = (w + 6.) / columns as f32 - 6.;
        let stacked = !bench && width < 325.;
        let capacity = if bench {
            8
        } else {
            let available = if stacked { width } else { width - 125. };
            ((available / 30.).floor() as usize).max(8)
        };
        let mut rows = Vec::new();
        let mut blocks = Vec::new();
        let mut todo = Vec::new();
        let mut longest = 0;
        'fixtures: for (j, f) in project.fixtures.iter().enumerate() {
            let Some(layers) = project.content.get(&f.id) else {
                continue;
            };
            for (l, stack) in layers.iter().enumerate() {
                let Some(stack) = stack else { continue };
                todo.push(&stack.root);
                let start = blocks.len();
                while let Some(n) = todo.pop() {
                    blocks.push(n);
                    if blocks.len() == limit {
                        break;
                    }
                    todo.extend(n.drivers.values());
                    todo.extend(n.children.iter().rev());
                }
                for from in (start..blocks.len()).step_by(capacity) {
                    let end = blocks.len().min(from + capacity);
                    rows.push((j, l, from..end));
                    longest = longest.max(end - from);
                }
                if blocks.len() == limit {
                    break 'fixtures;
                }
            }
        }
        let section = r.part(12., y, w, 28.);
        y += 30.;
        if blocks.is_empty() {
            c.section(section, "grid-3x3", "Block map", "");
            c.caption(r.part(12., y, w, 30.), "No fixture Blocks yet", 12., DIM);
            c.action(
                r.part(12., y + 36., w, 30.),
                "open:Block library",
                "plus",
                "Browse Blocks",
                WHITE,
            );
            return y + 66.;
        }
        let count = rows.len().div_ceil(columns);
        let height = if bench {
            ((r.h - 48.) / count as f32).clamp(1., 52.)
        } else if stacked {
            54.
        } else {
            52.
        };
        let mut detail = if w < 180. {
            blocks.len().to_string()
        } else {
            format!("{} Blocks", blocks.len())
        };
        for (i, (j, layer, range)) in rows.into_iter().enumerate() {
            let row = r.part(
                12. + (width + 6.) * (i % columns) as f32,
                y + height * (i / columns) as f32,
                width,
                height,
            );
            if row.y > r.end().y {
                break;
            }
            if row.end().y <= r.y {
                continue;
            }
            let fixture = &project.fixtures[j];
            let marker = self.marker(j);
            let live = self.rgb(j).max_element().clamp(0., 1.);
            let active = self.doc.fixture == fixture.id && self.doc.layer == layer;
            let name_color = if active { MINT } else { WHITE };
            let layer_id = layer + 1;
            let label = format!("L{layer_id}   {}", map_add::address(fixture));
            let mut cells = row;
            if stacked {
                let rail = (width * 0.21).clamp(30., 60.);
                let meta = if width >= 242. { 99. } else { 31. };
                c.dot(row.at() + p(6., 10.), 4., marker);
                name(
                    c,
                    row.part(17., 0., width - rail - meta - 20., 20.),
                    &fixture.name,
                    name_color,
                );
                let tag = if meta > 31. {
                    label
                } else {
                    format!("L{layer_id}")
                };
                c.right(
                    row.part(width - meta - rail, 0., meta - 7., 20.),
                    &tag,
                    11.,
                    DIM,
                );
                c.meter(row.part(width - rail, 8., rail, 4.), live, marker);
                cells = row.part(0., 20., width, 28.);
            } else if height >= 43. && width >= 325. {
                let left = (width * 0.31).clamp(102., 162.);
                c.dot(row.at() + p(6., 11.), 4., marker);
                name(
                    c,
                    row.part(17., 1., left - 23., 20.),
                    &fixture.name,
                    name_color,
                );
                c.caption(row.part(17., 20., left - 23., 16.), &label, 11., DIM);
                c.meter(row.part(17., 39., left - 31., 4.), live, marker);
                cells = row.part(left, 0., width - left, 47.);
            } else if width >= 134. && height >= 17. {
                let left = (width * 0.35).min(100.);
                c.caption(
                    row.part(0., 0., left - 4., height - 5.),
                    &fixture.name,
                    11.,
                    name_color,
                );
                c.meter(row.part(0., height - 5., left - 8., 3.), live, marker);
                cells = row.part(left, 0., width - left, height);
            }
            let step = (cells.w / longest as f32).min(52.);
            for (k, node) in blocks[range].iter().enumerate() {
                let hit = cells.part(step * k as f32, 0., step, cells.h);
                let hot = hit.has(c.at) && r.has(c.at);
                let selected = active && self.doc.selection == node.id;
                let side = (step.min(hit.h) - 5.).clamp(1., 31.);
                let tile = rect(
                    hit.center().x - side * 0.5,
                    hit.center().y - side * 0.5,
                    side,
                    side,
                );
                if selected || hot {
                    c.fill(
                        tile.inset(-2.),
                        side * 0.25 + 2.,
                        if selected { MINT } else { WHITE },
                    );
                }
                if side >= 12. {
                    block::chip(c, tile.at(), &node.behavior, side);
                } else {
                    // Very small benchmark cells still expose real, clickable Blocks.
                    c.fill(hit.inset(0.5), 1., tint(&node.behavior));
                }
                if node.bypassed && side > 12. {
                    c.line(
                        tile.at() + p(2., side - 2.),
                        tile.at() + p(side - 2., 2.),
                        2.,
                        BG,
                    );
                }
                let block_name = format!("{} #{}", title(&node.behavior), node.id);
                let hint = format!("{}  ·  Layer {layer_id}  ·  {block_name}", fixture.name);
                if hot {
                    detail = block_name;
                    c.port_hint = Some(hint.clone());
                }
                c.hit(hit, format!("goto:{j}:{layer}:{}", node.id), hint);
            }
        }
        c.section(section, "grid-3x3", "Block map", &detail);
        y + count as f32 * height
    }
}
