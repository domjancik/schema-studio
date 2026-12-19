use super::*;
use crate::block::compact_number;

impl Studio {
    pub(super) fn paint_look_controls(&self, c: &mut Canvas, r: Box2, editor: bool) -> f32 {
        let desk = &self.desk;
        let book = &self.doc.show;
        let editable = editor && !self.live_mode();
        let mut y = 0.;
        let mut take = |h: f32| {
            let b = r.part(0., y, r.w, h);
            y += h + 7.;
            b
        };
        if editor {
            let b = take(37.);
            c.heading(
                b.at(),
                "Look controls",
                if r.w > 380. { 23. } else { 18. },
                WHITE,
            );
            c.action(
                b.part(b.w - 106., 0., 106., 33.),
                "look:back",
                "looks",
                "Looks",
                MINT,
            );
            if editable {
                match self.doc.modifier_target() {
                    Ok(root) => {
                        let existing = root.behavior == LOOK_MODIFIER;
                        let fixture = self
                            .doc
                            .fixture_index()
                            .map(|i| &self.doc.project.fixtures[i].name)
                            .map_or("Fixture", String::as_str);
                        c.section(
                            take(26.),
                            "sliders-horizontal",
                            "Look Modifier",
                            &format!("{} · L{}", short(fixture, 16), self.doc.layer + 1),
                        );
                        if !existing {
                            c.caption(take(22.), "Expose gain, tint, mix and saturation", 12., DIM);
                        }
                        c.action(
                            take(34.),
                            "look:modifier",
                            if existing { "blocks" } else { "plus" },
                            if existing {
                                "Open modifier in Stack"
                            } else {
                                "Wrap layer & expose controls"
                            },
                            MINT,
                        );
                    }
                    Err(reason) => c.caption(take(23.), reason, 12., DIM),
                }
            }
            if book.controls.is_empty() {
                c.section(take(31.), "looks", "Expose to Looks", "Inspector");
                c.caption(
                    take(24.),
                    "Tap the framed sparkle beside a Block value.",
                    12.,
                    WHITE,
                );
                c.caption(
                    take(24.),
                    "For a driver, expose its parameters or range ends.",
                    12.,
                    DIM,
                );
                c.caption(
                    take(24.),
                    "Link two numeric controls here to make a macro.",
                    12.,
                    DIM,
                );
                c.action(take(37.), "op:graph", "blocks", "Open Stack", MINT);
                return y;
            }
            let linking = desk
                .linking
                .and_then(|id| book.controls.iter().find(|k| k.id == id));
            if let Some(k) = linking {
                let row = take(34.);
                c.caption(
                    row.part(0., 0., r.w - 90., row.h),
                    &format!("Link a number to {}", k.name),
                    13.,
                    LILAC,
                );
                c.action(
                    row.part(r.w - 84., 0., 84., row.h),
                    format!("look:link:{}", k.id),
                    "x",
                    "Cancel",
                    WHITE,
                );
            } else {
                c.caption(
                    take(23.),
                    if editable {
                        "Link two numbers for a macro · tap a name to rename"
                    } else {
                        "Live · release to the running source"
                    },
                    12.,
                    DIM,
                );
            }
            if editable
                && let Some(cue) = book
                    .current
                    .and_then(|i| book.cues.get(i))
                    .filter(|cue| cue.all_layers())
            {
                c.action(
                    take(34.),
                    "look:update",
                    "save",
                    &format!("Update Look · {}", cue.name),
                    BLUE,
                );
            }
        }
        for (i, k) in book.controls.iter().enumerate() {
            let id = k.id;
            let value = self.live_control(id).or_else(||k.value(&self.doc));
            let numeric = k.numeric();
            let multiple = k.links.len() > 1;
            let tone = if multiple { LILAC } else { MINT };
            let expanded = editable && desk.expand_control == Some(id);
            let changed = if self.live_mode(){self.live_control(id).is_some()}else{k.changed(&self.doc)};
            let link_w = if r.w > 410. { 120. } else { 67. };
            let tools = if editable {
                if numeric { 72. + link_w } else { 70. }
            } else {
                35.
            };
            let header = take(31.);
            let label = if multiple {
                format!("{}  ·  {} linked", k.name, k.links.len())
            } else {
                k.name.clone()
            };
            let text = header.part(0., 0., r.w - tools - 3., 31.);
            if editable {
                c.action(text, format!("field:look:name:{id}"), "", &label, tone);
                let edit = header.part(r.w - 30., 0., 30., 30.);
                c.action(
                    edit,
                    format!("look:settings:{id}"),
                    "settings-2",
                    "Control settings",
                    if expanded { MINT } else { WHITE },
                );
                if numeric {
                    let joining = desk.linking;
                    c.action(
                        header.part(r.w - 72. - link_w, 0., link_w, 30.),
                        format!("look:link:{id}"),
                        if joining == Some(id) {
                            "x"
                        } else if joining.is_some() {
                            "plus"
                        } else {
                            "workflow"
                        },
                        if joining == Some(id) {
                            "Cancel"
                        } else if r.w <= 410. {
                            "Link"
                        } else if joining.is_some() {
                            "Link target"
                        } else if multiple {
                            "Add target"
                        } else {
                            "Link as macro"
                        },
                        if joining.is_some() { MINT } else { LILAC },
                    );
                }
            } else {
                c.caption(text, &label, 14., tone);
            }
            let reset = header.part(r.w - if editable { 66. } else { 31. }, 0., 31., 30.);
            if changed && value.is_some() {
                c.action(
                    reset,
                    format!("look:release:{id}"),
                    "rotate-ccw",
                    "Release to stored values",
                    GOLD,
                );
            } else {
                c.icon(reset.at() + p(8., 8.), "rotate-ccw", 15., DIM)
            }
            let key = format!("look:play:{id}");
            if let Some(v) = value {
                let source = if multiple {
                    let pct = v.as_f64().unwrap_or_default();
                    let mixed = k.links.iter().any(|l| {
                        l.value(&self.doc).and_then(|v| v.as_f64()).is_none_or(|x| {
                            (x - (l.bounds[0] + pct * (l.bounds[1] - l.bounds[0]) / 100.)).abs()
                                > 0.00001
                        })
                    });
                    if mixed {
                        "Macro % · mixed".to_owned()
                    } else {
                        "Macro %".to_owned()
                    }
                } else {
                    let l = &k.links[0];
                    let fixture = self
                        .doc
                        .project
                        .fixtures
                        .iter()
                        .find(|f| f.id == l.fixture)
                        .map_or("?", |f| f.name.as_str());
                    format!("{} · L{} · {}", fixture, l.layer + 1, l.label())
                };
                self.value_row(
                    c,
                    take(if numeric { 51. } else { 29. }),
                    &key,
                    &source,
                    v.clone(),
                );
                if let Some(color) = v.as_str() {
                    let q = take(29.);
                    for (j, hue) in crate::edit::SWATCH.iter().enumerate() {
                        let b = cell(q, j, crate::edit::SWATCH.len());
                        c.fill(b, 5., *hue);
                        if color.eq_ignore_ascii_case(&format!("#{hue:06x}")) {
                            c.icon(b.center() - P::splat(8.), "check", 16., BG)
                        }
                        c.hit(
                            b,
                            format!("swatch:#{hue:06x}:{key}"),
                            format!("Choose #{hue:06x}"),
                        );
                    }
                }
            } else {
                c.caption(
                    take(28.),
                    "Unlinked · check the source Block or driver",
                    12.,
                    GOLD,
                );
            }
            if expanded {
                for (j, l) in k.links.iter().enumerate() {
                    let fixture = self
                        .doc
                        .project
                        .fixtures
                        .iter()
                        .find(|f| f.id == l.fixture)
                        .map_or("Missing", |f| f.name.as_str());
                    let title = format!(
                        "{} · L{} · {} / {}",
                        fixture,
                        l.layer + 1,
                        title(&l.behavior),
                        l.label()
                    );
                    let b = take(30.);
                    let now = l
                        .value(&self.doc)
                        .and_then(|v| v.as_f64())
                        .map(compact_number);
                    c.action(
                        b.part(0., 0., 30., 30.),
                        format!("look:source:{id}:{j}"),
                        "blocks",
                        "Reveal source Block",
                        BLUE,
                    );
                    c.caption(b.part(37., 0., r.w - 99., b.h), &title, 12., BLUE);
                    if let Some(s) = now {
                        c.right(b, &s, 12., WHITE)
                    }
                    if numeric {
                        let q = take(34.);
                        let ends = q.part(0., 0., q.w - if multiple { 78. } else { 39. }, q.h);
                        for (a, tag) in ["from", "to"].iter().enumerate() {
                            c.action(
                                cell(ends, a, 2),
                                format!("field:look:{tag}:{id}:{j}"),
                                "",
                                &format!(
                                    "{}  {}",
                                    if a == 0 { "From" } else { "To" },
                                    compact_number(l.bounds[a])
                                ),
                                WHITE,
                            );
                        }
                        c.action(
                            q.part(ends.w + 5., 0., 33., q.h),
                            format!("look:reverse:{id}:{j}"),
                            "rotate-ccw",
                            "Reverse mapping",
                            LILAC,
                        );
                        if multiple {
                            c.action(
                                q.part(q.w - 33., 0., 33., q.h),
                                format!("look:split:{id}:{j}"),
                                "unplug",
                                "Separate control",
                                GOLD,
                            );
                        }
                    }
                }
                let b = take(32.);
                if i > 0 {
                    c.action(
                        cell(b, 0, 2),
                        format!("look:up:{id}"),
                        "",
                        "↑ Move up",
                        WHITE,
                    )
                }
                c.action(
                    cell(b, 1, 2),
                    format!("look:remove:{id}"),
                    "x",
                    "Remove control",
                    ROSE,
                );
            }
            c.fill(take(1.), 0., EDGE);
        }
        y
    }
}
