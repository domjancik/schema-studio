use super::*;
use crate::panel_kit::blend;
use Form::*;

fn cell(q: Box2, i: usize, n: usize) -> Box2 {
    let step = (q.w + 5.) / n as f32;
    q.part(i as f32 * step, 0., step - 5., q.h)
}

// Small diagrams and the main preview share the exact same point generator.
fn diagram(c: &mut Canvas, r: Box2, f: &Fixture, d: Recipe, mini: bool) {
    let old = if mini { 0 } else { d.prefix(f) };
    let n = old + d.len();
    let project = |i: usize| {
        let v = if i < old {
            f.pixel_positions[i]
        } else {
            d.point(f, i - old)
        };
        let (a, b, _) = PLANES[d.plane];
        let q = match d.form {
            Strip if old > 0 => p((v[0] + 0.48 * v[2]) as f32, (-v[1] + 0.38 * v[2]) as f32),
            Strip if d.axis == 1 => p(0., -v[1] as f32),
            Strip if d.axis == 2 => p(v[2] as f32 * 0.75, v[2] as f32 * 0.55),
            Strip => p(v[0] as f32, 0.),
            Helix => p(v[a] as f32, (-v[3 - a - b] + 0.35 * v[b]) as f32),
            _ if d.plane == 1 => p(v[0] as f32, v[2] as f32),
            _ if d.plane == 2 => p(-v[2] as f32, -v[1] as f32),
            _ => p(v[a] as f32, -v[b] as f32),
        };
        q
    };
    let mut indices = Vec::new();
    // Keep both ends of a join visible, including on very long strips.
    for (start, len, limit) in [(0, old, 80), (old, d.len(), if mini { 16 } else { 180 })] {
        let m = len.min(limit);
        indices.extend((0..m).map(|i| start + i * (len - 1) / (m - 1).max(1)));
    }
    let mut points = indices.iter().map(|&i| project(i)).collect::<Vec<_>>();
    let mut lo = points[0];
    let mut hi = lo;
    for &q in &points {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let scale = (r.size() / (hi - lo).max(P::splat(1e-6))).min_element();
    for q in &mut points {
        *q = r.center() + (*q - (lo + hi) * 0.5) * scale;
    }
    if !mini {
        let origin = r.center() - (lo + hi) * 0.5 * scale;
        if r.has(origin) {
            for dir in [P::X, P::Y] {
                c.line(origin - dir * 7., origin + dir * 7., 1.5, BLUE)
            }
        }
        c.caption(
            r.part(0., 0., 115., 18.),
            &if d.form == Strip {
                format!("+{}", AXES[d.axis].to_uppercase())
            } else {
                ["X right / Y up", "X right / Z down", "Z left / Y up"][d.plane].into()
            },
            11.,
            BLUE,
        );
    }
    let sample = points.len() < n;
    let radius = if mini {
        1.35
    } else if sample {
        1.75
    } else {
        (scale * d.spacing.abs() as f32 * 0.22).clamp(2., 4.)
    };
    // Don't draw false cross-links through omitted rows or empty centres.
    for (k, pair) in points.windows(2).enumerate() {
        let gap = indices[k + 1] - indices[k];
        if gap > 1 && !matches!(d.form, Strip | Ring | Arc | Helix) {
            continue;
        }
        if indices[k] < old && gap > 1 {
            continue;
        }
        let tone = if indices[k + 1] < old {
            0x394960
        } else if mini {
            0x5b7585
        } else {
            0x456179
        };
        c.line(pair[0], pair[1], if mini { 1. } else { 1.5 }, tone);
    }
    for (&i, &q) in indices.iter().zip(&points) {
        let col = if i < old {
            MUTED
        } else {
            blend(MINT, LILAC, ((i - old) * 100 / (d.len() - 1).max(1)) as u32)
        };
        c.dot(q, radius, col);
    }
    if !mini {
        let first = points[indices.binary_search(&old).unwrap()];
        c.dot(first, 6., MINT);
        c.dot(first, 4.3, BG);
        c.dot(first, 2.5, MINT);
        if d.len() > 1 {
            c.dot(*points.last().unwrap(), 3.6, LILAC);
            // Direction follows generated pixel order, including Flip.
            let delta = points[indices.binary_search(&old).unwrap() + 1] - first;
            if delta.length() >= 14. {
                let dir = delta.normalize();
                let tip = first + delta * 0.68;
                for sign in [-1., 1.] {
                    c.line(tip, tip - dir * 4.5 + dir.perp() * 3. * sign, 1.8, MINT);
                }
            }
        }
    }
}

fn dimension(c: &mut Canvas, r: Box2, key: &str, label: &str, value: String) {
    let side = if r.w < 166. { 25. } else { 30. };
    let mid = r.part(side + 3., 0., r.w - 2. * side - 6., r.h);
    c.action(
        r.part(0., 0., side, r.h),
        format!("pixel:dec:{key}"),
        "minus",
        &format!("Decrease {label}"),
        WHITE,
    );
    c.action(
        r.part(r.w - side, 0., side, r.h),
        format!("pixel:inc:{key}"),
        "plus",
        &format!("Increase {label}"),
        WHITE,
    );
    c.outline(mid, 6., if mid.has(c.at) { HOVER } else { BG }, EDGE);
    c.caption(mid.part(7., 1., mid.w - 12., 15.), label, 10.5, DIM);
    c.caption(mid.part(7., 15., mid.w - 12., 21.), &value, 13.5, WHITE);
    if matches!(key, "spacing" | "radius" | "angle") {
        c.hit(
            mid.part(0., 0., mid.w, 15.),
            format!("slider:pixel:{key}"),
            format!("Drag {label}"),
        );
        c.fill(mid.part(5., 14., mid.w - 10., 1.), 0., BLUE);
    }
    c.hit(
        if matches!(key, "spacing" | "radius" | "angle") {
            mid.part(0., 15., mid.w, mid.h - 15.)
        } else {
            mid
        },
        format!("field:pixel:{key}"),
        format!("{label} · {value}"),
    );
}
impl Studio {
    pub(super) fn reset_pixel_scroll(&mut self) {
        for (id, offset) in &mut self.scroll {
            if self.layout.kind(*id) == Some("Pixel map") {
                *offset = 0.;
            }
        }
    }
    pub(super) fn design_panel(&self, c: &mut Canvas, r: Box2, f: &Fixture) -> f32 {
        let d = self.pixel.settings(&self.doc);
        let w = r.w;
        let mut y = 0.;
        let mut next = |height: f32| {
            let q = r.part(0., y, w, height);
            y += height + 6.;
            q
        };
        let columns = if w >= 332. { 6 } else { 3 };
        for chunk in FORMS.chunks(columns) {
            let row = next(48.);
            for (i, &(form, name)) in chunk.iter().enumerate() {
                let q = cell(row, i, columns);
                let active = form == d.form;
                c.outline(
                    q,
                    6.,
                    if active {
                        0x1a363b
                    } else if q.has(c.at) {
                        HOVER
                    } else {
                        0x192333
                    },
                    if active { MINT } else { EDGE },
                );
                let mini = Recipe {
                    form,
                    cols: 4,
                    rows: 3,
                    count: if form == Helix { 16 } else { 8 },
                    anchor: Anchor::Center,
                    ..Default::default()
                };
                diagram(c, q.part(9., 7., q.w - 18., 15.), f, mini, true);
                let x = (q.w - crate::panel_kit::width(name, 11.)) / 2.;
                c.text(
                    q.at() + p(x.max(1.), 28.),
                    name,
                    11.,
                    if active { MINT } else { WHITE },
                );
                c.hit(q, format!("pixel:form:{name}"), format!("LED {name}"));
            }
        }
        let prefix = d.prefix(f);
        let count = prefix + d.len();
        let patch = d.validate().and_then(|_| plan(&self.doc.project, f, count));
        let preview = next(if d.form == Strip && prefix == 0 {
            96.
        } else if r.h > 525. {
            157.
        } else {
            128.
        });
        c.outline(preview, 8., BG, EDGE);
        let info = preview.part(10., 4., w - 20., 22.);
        let applied = self.doc.led.get(&f.id) == Some(&d)
            && count == f.pixel_positions.len()
            && prefix == 0
            && f.pixel_positions
                .iter()
                .enumerate()
                .all(|(i, &p)| p == d.point(f, i));
        let number = format!(
            "{} · {count} LEDs",
            if applied { "Applied" } else { "Preview" }
        );
        let data = patch
            .as_ref()
            .map(|p| format!("{} ch", p.channels))
            .unwrap_or_default();
        c.caption(
            info.part(0., 0., info.w - 65., 22.),
            &number,
            12.,
            if applied { MINT } else { WHITE },
        );
        c.right(info.part(info.w - 65., 0., 65., 22.), &data, 11., BLUE);
        let plot = preview.part(18., 34., w - 36., preview.h - 65.);
        c.clip(preview.inset(2.));
        for axis in [P::X, P::Y] {
            let span = axis * plot.size() * 0.54;
            c.line(plot.center() - span, plot.center() + span, 1., 0x202f42);
        }
        diagram(c, plot, f, d, false);
        c.pop();
        let legend = preview.part(10., preview.h - 24., w - 20., 21.);
        let side = legend.w / 2.;
        c.dot(legend.at() + p(4., 10.), 3.5, MINT);
        c.caption(
            legend.part(13., 0., side - 13., 20.),
            &format!("Start #{}", prefix + 1),
            11.,
            MINT,
        );
        let fmt = block::compact_number;
        let size = match d.form {
            Strip => format!(
                "{} m",
                fmt(d.spacing.abs() * (d.count - usize::from(prefix == 0)) as f64)
            ),
            Matrix | Frame => format!(
                "{} × {} m",
                fmt(d.spacing.abs() * (d.cols - 1) as f64),
                fmt(d.spacing.abs() * (d.rows - 1) as f64)
            ),
            Ring | Arc | Helix => format!("Ø {} m", fmt(2. * d.radius)),
        };
        c.right(legend.part(side, 0., side, 20.), &size, 11., DIM);
        let mut fields = Vec::new();
        if matches!(d.form, Matrix | Frame) {
            fields.push(("cols", "Columns", d.cols.to_string()));
            fields.push(("rows", "Rows", d.rows.to_string()));
        } else {
            fields.push((
                "count",
                if prefix > 0 { "Add LEDs" } else { "LEDs" },
                d.count.to_string(),
            ));
        }
        if matches!(d.form, Strip | Matrix | Frame) {
            fields.push(("spacing", "Pitch · m", fmt(d.spacing)));
        } else {
            fields.push(("radius", "Radius · m", fmt(d.radius)));
        }
        match d.form {
            Arc => fields.push(("sweep", "Arc · °", fmt(d.sweep))),
            Helix => {
                fields.push(("turns", "Turns", fmt(d.turns)));
                fields.push(("rise", "Rise · m", fmt(d.rise)));
            }
            _ => {}
        }
        if d.form != Strip {
            fields.push(("angle", "Rotate · °", fmt(d.angle)));
        }
        let cols = if w >= 273. { 2 } else { 1 };
        for chunk in fields.chunks(cols) {
            let q = next(38.);
            for (i, (key, label, value)) in chunk.iter().enumerate() {
                let use_half = chunk.len() == 1 && d.form == Matrix && cols == 2;
                let field = if chunk.len() == 2 || use_half {
                    cell(q, i, 2)
                } else {
                    q
                };
                dimension(c, field, key, label, value.clone());
                if use_half {
                    c.action(
                        cell(q, 1, 2),
                        "pixel:snake",
                        "workflow",
                        if d.snake { "Serpentine" } else { "Rows" },
                        if d.snake { MINT } else { WHITE },
                    );
                }
            }
        }
        if cols == 1 && d.form == Matrix {
            c.action(
                next(30.),
                "pixel:snake",
                "workflow",
                if d.snake {
                    "Serpentine"
                } else {
                    "Straight rows"
                },
                if d.snake { MINT } else { WHITE },
            );
        }
        let row = next(31.);
        let strip = d.form == Strip;
        for i in 0..3 {
            let (k, t, active) = if strip {
                (
                    format!("pixel:axis:{}", AXES[i]),
                    AXES[i].to_uppercase(),
                    d.axis == i,
                )
            } else {
                (
                    format!("pixel:orientation:{}", PLANES[i].2),
                    if w >= 356. {
                        ["XY · Front", "XZ · Top", "YZ · Side"][i].to_string()
                    } else {
                        PLANES[i].2.to_string()
                    },
                    d.plane == i,
                )
            };
            c.action(
                cell(row, i, 4),
                k,
                "",
                &t,
                if active { MINT } else { WHITE },
            );
        }
        c.action(
            cell(row, 3, 4),
            "pixel:flip",
            "rotate-ccw",
            "Flip",
            if d.flip { LILAC } else { WHITE },
        );
        let row = next(31.);
        let n = if strip { 3 } else { 2 };
        for (i, &(id, name, mode)) in [
            ("first", "First LED", Anchor::First),
            ("center", "Center", Anchor::Center),
            ("extend", "Extend", Anchor::Extend),
        ]
        .iter()
        .take(n)
        .enumerate()
        {
            c.action(
                cell(row, i, n),
                format!("pixel:origin:{id}"),
                "",
                name,
                if mode == d.anchor() { MINT } else { WHITE },
            );
        }
        match patch {
            Ok(patch) => {
                let moving = patch.conflict.is_some();
                let patch_row = next(23.);
                let label = patch.label();
                let tone = if moving { GOLD } else { BLUE };
                if let Some(other) = &patch.conflict {
                    let note = if other == "Universe limit" {
                        other.clone()
                    } else {
                        format!("Overlap · {other}")
                    };
                    if w < 316. {
                        c.caption(patch_row, &note, 12., tone);
                        c.caption(next(22.), &format!("Free · {label}"), 12., BLUE);
                    } else {
                        let label = format!("Free · {label}");
                        let span = crate::panel_kit::width(&label, 12.) + 2.;
                        c.caption(patch_row.part(0., 0., w - span - 8., 23.), &note, 12., tone);
                        c.right(patch_row.part(w - span, 0., span, 23.), &label, 12., BLUE);
                    }
                } else {
                    c.caption(patch_row, &format!("Patch   ·   {label}"), 12., tone);
                }
                let replace = f.pixel_positions.len() > 1 && prefix == 0;
                let verb = if prefix > 0 {
                    "Extend"
                } else if replace {
                    "Replace"
                } else {
                    "Build"
                };
                let name = if !applied
                    && d.form == Ring
                    && let Some(old) = self
                        .doc
                        .led
                        .get(&f.id)
                        .filter(|old| old.radius != d.radius && old.form == Ring)
                {
                    format!(
                        "{} · {} to {} m dia.",
                        if moving { "Repatch" } else { verb },
                        fmt(old.radius * 2.),
                        fmt(d.radius * 2.)
                    )
                } else if moving {
                    format!("Repatch & {}", verb.to_lowercase())
                } else {
                    format!("{verb} · {} LEDs", d.len())
                };
                let key = if moving {
                    "pixel:move"
                } else if strip {
                    "pixel:strip"
                } else {
                    "pixel:apply"
                };
                let mut q = next(36.);
                if moving {
                    let review = if q.w >= 300. { 102. } else { 38. };
                    c.action(
                        q.part(0., 0., review, q.h),
                        "pixel:review",
                        "cable",
                        "Review",
                        WHITE,
                    );
                    q = q.part(review + 6., 0., q.w - review - 6., q.h);
                }
                c.action(
                    q,
                    key,
                    if moving { "cable" } else { "check" },
                    &name,
                    if moving { GOLD } else { MINT },
                );
                if q.has(c.at) {
                    c.port_hint = Some(format!(
                        "{verb} {} LEDs on {} · {label} · One undo",
                        d.len(),
                        f.name
                    ));
                }
            }
            Err(error) => {
                c.caption(next(31.), &error, 12., GOLD);
                c.action(
                    next(31.),
                    "open:Fixture setup",
                    "cable",
                    "Fixture setup",
                    WHITE,
                );
            }
        }
        y
    }
}
