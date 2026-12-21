use crate::*;
// Information hierarchy follows the original Studio tiles. Hit regions and
// visible controls are derived together so zoom never changes their meaning.
pub const WIDTH: f32 = 228.;
pub const HEIGHT: f32 = 90.;
impl Studio {
    /// Square dimensions describe the face. The original Wide dimensions
    /// include the gutter, for compatibility with saved Wide layouts.
    pub fn block_size(&self) -> P {
        #[cfg(feature = "dev-reload")]
        if let Some(size) = crate::dev_reload::size(self.layout.square_blocks) {
            return size;
        }
        if self.layout.square_blocks {
            P::splat(120.)
        } else {
            p(WIDTH, HEIGHT)
        }
    }
    pub fn grid_cell(&self, scale: f32, zoom: f32) -> P {
        let mut cell = self.block_size() * scale;
        if self.layout.square_blocks {
            cell.x += gutter(cell.y, zoom);
        }
        cell
    }
}
pub fn gutter(height: f32, zoom: f32) -> f32 {
    let gap = 6.;
    #[cfg(feature = "dev-reload")]
    let gap = crate::dev_reload::gap().unwrap_or(gap);
    (gap * zoom).clamp(2., 9.).min(height * 0.25)
}
pub fn theme(k: &str) -> (&'static str, u32, u32) {
    if k == LOOK_MODIFIER {
        ("sliders-horizontal", MINT, 0x233e3d)
    } else if k == crate::layers::ABOVE {
        ("layers", LILAC, 0x39334f)
    } else if k.ends_with("Fire") {
        ("flame", 0xffb379, 0x463231)
    } else if k.ends_with("Sparks") {
        ("spark", 0xe1b9ff, 0x39324f)
    } else if k.ends_with("Fuel") {
        ("drop", 0x75c8ff, 0x233e55)
    } else if k.contains("LFO") {
        ("audio-waveform", 0xc2a2ff, 0x39334f)
    } else if k.contains(".Dim") {
        ("sun", 0xffbc76, 0x423633)
    } else if k.contains("Color") {
        ("palette", 0xff91c3, 0x432e43)
    } else if k.starts_with("Spatial") || k.contains("Position") {
        ("axis-3d", 0x86bfff, 0x283952)
    } else if k.starts_with("Combine") {
        (
            if k.ends_with("Multiply") {
                "x"
            } else {
                "combine"
            },
            0x78dfa9,
            0x243f3e,
        )
    } else if k.starts_with("Modify") {
        ("sliders-horizontal", 0x64dfdc, 0x243d47)
    } else if k.contains("Script") {
        ("code-xml", 0xffb574, 0x413631)
    } else if k.contains("Time") {
        ("rotate-ccw", 0xb8a8ff, 0x343049)
    } else if k.contains("Input") || k.contains("Audio") {
        ("activity", 0x88c4ff, 0x263652)
    } else {
        ("diamond", 0xb8a8ff, 0x343049)
    }
}
pub fn chip(c: &mut Canvas, a: P, k: &str, side: f32) {
    let (icon, col, bg) = theme(k);
    c.fill(rect(a.x, a.y, side, side), side * 0.25, bg);
    c.icon(a + P::splat(side * 0.18), icon, side * 0.64, col);
}
const NUMBER_DECIMALS: usize = 3;

pub fn snap_number(x: f64) -> f64 {
    let scale = 10_f64.powi(NUMBER_DECIMALS as i32);
    let scaled = x * scale;
    if !scaled.is_finite() || scaled.abs() >= (1_u64 << 53) as f64 {
        return x;
    }
    let rounded = scaled.round_ties_even() / scale;
    if rounded == 0. { 0. } else { rounded }
}

pub fn compact_number(x: f64) -> String {
    format!("{x:.NUMBER_DECIMALS$}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}
fn summary(n: &Node, live: Option<&crate::signals::Output>) -> String {
    let spec = scenic::catalog().iter().find(|b| b.key == n.behavior);
    let fmt = |k: &str| {
        let v = prop(n, k);
        if let Some(s) = spec
            .and_then(|b| b.info.get("options"))
            .and_then(|o| o.get(k))
            .and_then(|s| s.get(v.as_u64()? as usize))
            .and_then(|s| s.as_str())
        {
            return s.to_string();
        }
        if let Some(x) = v.as_f64() {
            return compact_number(x);
        }
        v.as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string())
    };
    if n.bypassed {
        return "Bypassed".into();
    }
    if let Some(k) = n.drivers.keys().next() {
        let current = live
            .and_then(|v| v.driven.get(k))
            .map_or_else(|| "—".into(), crate::drivers::driven_text);
        return format!("{k}  ·  {current}");
    }
    match n.behavior.as_str() {
        LOOK_MODIFIER => format!("{}× gain  ·  {} tint mix", fmt("Gain"), fmt("Tint Mix")),
        crate::layers::ABOVE if !n.drivers.contains_key("Layer") => {
            format!("{} layer above", fmt("Layer"))
        }
        "Create.Value.LFO" => format!("{}  ·  {} s", fmt("Type"), fmt("Period")),
        "Modify.Value.MapTo" => format!("{} to {}", fmt("Minimum"), fmt("Maximum")),
        "Spatial.Axis" => format!(
            "{} axis  ·  {} to {}",
            match fmt("Axis").as_str() {
                "0" => "X".into(),
                "1" => "Y".into(),
                "2" => "Z".into(),
                x => x.to_string(),
            },
            fmt("Minimum"),
            fmt("Maximum")
        ),
        "Create.Color" => fmt("Color"),
        select_block::SELECT | select_block::SWITCH | select_block::PRIORITY => fmt("Mode"),
        "Convert.Value.ToColor" => "Value to colors".into(),
        "Combine.Multiply" => format!(
            "{} input{}",
            n.children.len(),
            if n.children.len() == 1 { "" } else { "s" }
        ),
        _ => {
            let properties = n
                .properties
                .keys()
                .filter(|k| !n.drivers.contains_key(*k))
                .take(2)
                .map(|k| format!("{} {}", k, fmt(k)))
                .collect::<Vec<_>>()
                .join("  ·  ");
            if properties.is_empty() {
                n.behavior.split('.').next().unwrap_or("Block").into()
            } else {
                properties
            }
        }
    }
}
pub fn face(
    c: &mut Canvas,
    r: Box2,
    n: &Node,
    name: &str,
    selection: Option<u32>,
    fold: bool,
    replacing: bool,
    live: Option<&crate::signals::Output>,
    inline: Option<&Studio>,
    quick: Option<bool>,
    trace: Option<&History>,
) {
    let (icon, accent, chip_bg) = theme(&n.behavior);
    let tint = if n.bypassed { MUTED } else { accent };
    // Use the actual face ratio during reflow. Wide spanning parents keep
    // their original horizontal reading order in either grid.
    let tile = r.w < r.h * 1.42 && inline.is_none();
    let s = if inline.is_some() {
        1.
    } else if tile {
        (r.w / 124.).clamp(0.5, 1.25)
    } else {
        (r.h / HEIGHT).min(r.w / 198.).clamp(0.50, 1.33)
    };
    let selected = selection.is_some();
    let border = if let Some(tone) = selection {
        tone
    } else if r.has(c.at) {
        0x8892ab
    } else {
        0x454c61
    };
    let surface = if n.bypassed {
        0x1b202c
    } else if selected {
        0x23383e
    } else if r.has(c.at) {
        0x2a3244
    } else {
        0x222938
    };
    let rad = (10. * s).min(r.h / 3.);
    c.fill(r, rad, border);
    let inner = r.inset(if selected { 1.9 } else { 1. });
    c.fill(inner, rad - 1., 0x141927);
    c.fill(
        inner.part(0., 0., inner.w, inner.h - 3. * s),
        rad - 1.,
        surface,
    );
    // Keep the signal inside the face, above the socket. Only crop the
    // horizontal span so panning a tall tree doesn't move the meter vertically.
    let visible = c.clips.last().map_or(r, |clip| r.crop(*clip));
    let compact_output = live.filter(|_| !replacing);
    if r.h < 26. || r.w < 68. && !(tile && r.w >= 56. && r.h >= 56.) {
        let pad = (r.h * 0.28).clamp(1., 6.);
        let mut left = visible.x + pad;
        let right = visible.end().x - pad;
        let y = r.y + r.h * 0.43;
        if right - left >= 32. && r.h >= 16. {
            let size = (r.h - 6.).min(14.);
            c.icon(p(left, y - size * 0.5), icon, size, tint);
            left += size + 4.;
        }
        let h = (r.h * 0.32).min(6.);
        let w = (right - left).min(110.);
        let strip = rect((left + right - w) * 0.5, y - h * 0.5, w, h);
        if let Some(out) = compact_output {
            out.compact(c, strip, tint);
        }
        return;
    }
    let dense = r.h < 62. || r.w < 156.;
    let size = if tile {
        (27. * s).clamp(15., 36.)
    } else if dense {
        19.
    } else {
        (33. * s).clamp(27., 45.)
    };
    let pad = if tile {
        (10. * s).max(5.)
    } else if dense {
        6.
    } else {
        12. * s
    };
    let origin = r.at()
        + p(
            pad,
            if tile {
                pad
            } else if dense {
                6.
            } else {
                11. * s
            },
        );
    let badge = rect(origin.x, origin.y, size, size);
    if badge.has(c.at) && !replacing {
        c.fill(badge, 6., 0x23444b);
        c.icon(origin + P::splat(size * 0.16), "convert", size * 0.68, MINT);
        c.port_hint = Some(format!("Exchange {name}  ·  Drag to move"));
    } else {
        chip(c, origin, &n.behavior, size);
        if !dense && (selected || r.has(c.at)) && !replacing {
            let at = badge.end() - P::splat(5.);
            c.dot(at, 8., BG);
            c.icon(at - P::splat(6.), "convert", 12., MINT);
        }
    }
    if !replacing {
        c.hit(
            badge.inset(-3.),
            format!("exchange:{}", n.id),
            format!("Exchange {name}"),
        );
    }
    let tx = origin.x + size + if dense { 5. } else { 9. * s };
    let more = rect(r.end().x - 27. * s, r.y + 6. * s, 23. * s, 33. * s);
    let show_fold = !n.children.is_empty() && (r.w >= 104. || tile && r.w >= 60.);
    let toggle = rect(more.x - 35. * s, more.y + 4. * s, 34. * s, 25. * s);
    let mut stop = if show_fold { toggle.x } else { more.x };
    if let Some(on) = quick.filter(|_| stop - tx > if tile { 28. } else { 77. } && r.h > 49.) {
        let size = (23. * s).clamp(19., 26.);
        let b = rect(stop - size - 2., toggle.center().y - size * 0.5, size, size);
        let hot = b.has(c.at);
        c.fill(b, 5., if on || hot { 0x24544e } else { 0x16232c });
        c.icon(b.at() + P::splat(size * 0.21), "pencil", size * 0.58, MINT);
        c.hit(
            b,
            "quick:toggle",
            if on { "Close quick edit" } else { "Quick edit" },
        );
        stop = b.x;
    }
    let fs = if dense {
        11.
    } else {
        (16. * s).clamp(13., 23.)
    };
    let cap = ((stop - tx - 2.) / (fs * 0.53)) as usize;
    let mapped = inline.is_some() && !n.bypassed && crate::inline::has_range(n);
    if tile && r.h >= 55. {
        let fs = (14. * s).clamp(9.5, 18.);
        let title = r.part(pad, r.h * 0.34, r.w - pad * 2., fs * 1.25);
        c.caption(title, name, fs, if n.bypassed { MUTED } else { WHITE });
        if r.h >= 98. {
            c.caption(
                r.part(pad, r.h * 0.52, r.w - pad * 2., 15.),
                &summary(n, live),
                (11.5 * s).clamp(10., 14.),
                DIM,
            );
        }
    } else if cap >= 3 {
        let title_y = if mapped {
            origin.y + (size - fs * 1.25) * 0.5
        } else if dense {
            (origin.y + 2.).min(r.end().y - 24.)
        } else {
            origin.y - 2. * s
        };
        c.heading(
            p(tx, title_y),
            short(name, cap),
            fs,
            if n.bypassed { MUTED } else { WHITE },
        );
    }
    if !dense && !tile && !mapped {
        let hs = (11.8 * s).max(10.5);
        let a = p(tx, origin.y + size - hs - 0.7 * s);
        let info = if inline.is_some() && !n.bypassed {
            match n.behavior.as_str() {
                "Create.Color" => "Constant color".into(),
                "Modify.Value.MapTo" => "Output range".into(),
                "Create.Value.LFO" => "Waveform  ·  Seconds".into(),
                _ => summary(n, live),
            }
        } else {
            summary(n, live)
        };
        let swatch = info.starts_with('#');
        let a = if swatch {
            c.fill(rect(a.x, a.y + 2., hs - 1., hs - 1.), 2., col(&info));
            a + p(hs + 4., 0.)
        } else {
            a
        };
        c.text(
            a,
            short(&info, ((more.x - a.x) / (hs * 0.54)) as usize),
            hs,
            DIM,
        )
    }
    if show_fold {
        c.fill(
            toggle,
            5.,
            if toggle.has(c.at) { 0x435269 } else { 0x171d2a },
        );
        c.icon(
            toggle.at() + p(2., 5.) * s,
            if fold {
                "chevron-right"
            } else {
                "chevron-down"
            },
            15. * s,
            if fold { MINT } else { DIM },
        );
        c.bold(
            toggle.at() + p(18., 5.) * s,
            n.children.len().to_string(),
            11.5 * s,
            WHITE,
        );
        c.hit(
            toggle,
            format!("fold:{}", n.id),
            if fold { "Expand inputs" } else { "Fold inputs" },
        )
    }
    if more.has(c.at) {
        c.fill(more, 4., HOVER)
    }
    c.icon(
        more.center() - P::splat(9. * s),
        "ellipsis-vertical",
        18. * s,
        DIM,
    );
    c.hit(more, format!("more:{}", n.id), "Block actions");
    if let Some(studio) = inline {
        studio.inline_rows(c, r, n, tint);
    }
    if replacing {
        // Use the live readout area for feedback until release.
        if r.h > 42. {
            let h = if dense {
                15.
            } else {
                (20. * s).clamp(16., 24.)
            };
            let badge = rect(
                r.x + pad,
                r.end().y - h - if dense { 5. } else { 8. * s },
                82f32.min(r.w - pad * 2.),
                h,
            );
            c.outline(badge, 5., 0x142e47, BLUE);
            c.icon(badge.at() + p(6., (h - 13.) * 0.5), "rotate-ccw", 13., BLUE);
            c.caption(
                badge.part(23., 0., badge.w - 25., h),
                "Replace",
                if dense { 10. } else { 12. },
                BLUE,
            );
        }
        return;
    }
    if r.h <= 41. {
        // At the shortest sizes, keep the strip clear of the fold button.
        if let Some(out) = compact_output {
            let left = tx.max(visible.x + pad);
            let right = if r.h < 32. {
                stop - 2.
            } else {
                r.end().x - pad
            };
            let w = (right.min(visible.end().x - pad) - left).min(130.);
            out.compact(c, rect(left, r.end().y - 11., w, 4.), tint);
        }
    } else {
        let empty = crate::signals::Output::default();
        let output = live.unwrap_or(&empty);
        let y = r.end().y
            - if tile {
                (r.h * 0.245).min(33.)
            } else if dense {
                15.
            } else {
                24. * s
            };
        let h = if tile {
            (r.h * 0.13).clamp(8., 18.)
        } else if dense {
            13.
        } else {
            17. * s
        };
        // A parent can be much wider than the editor. Keep the readout in
        // the visible span without moving its connection or its hit bounds.
        let mut left = visible.x + pad;
        let right = visible.end().x - pad;
        // Keep driver shortcuts available without covering the outgoing data.
        let reserve = if !output.extra.is_empty() {
            if output.value.is_some() { 131. } else { 91. }
        } else {
            64.
        };
        for k in n.drivers.keys().filter(|_| inline.is_none()) {
            let b = rect(
                left,
                y - h * 0.5,
                (crate::panel_kit::width(k, 11.) + 32.).min(right - left - reserve),
                h,
            );
            if b.w < 24. {
                break;
            }
            c.fill(b, 5., chip_bg);
            let size = h.min(14.);
            c.icon(p(b.x + 4., y - size * 0.5), "cable", size, MINT);
            if b.w >= 39. {
                c.caption(b.part(21., 0., b.w - 23., h), k, 11., WHITE)
            }
            c.hit(b, format!("owner:{}:{k}", n.id), format!("Open {k} driver"));
            left += b.w + 8.;
        }
        let label = if fold {
            "FOLDED"
        } else if n.bypassed {
            "BYPASS"
        } else if n.behavior.ends_with("Multiply") {
            "PRODUCT"
        } else if n.behavior.starts_with("Combine") {
            "COMBINED"
        } else if output.value.is_some() {
            "VALUE"
        } else {
            "—"
        };
        let row = rect(left, y - h * 0.5, right - left, h);
        if row.inset(-3.).has(c.at) && !output.extra.is_empty() {
            c.output_hover = Some((n.id, visible))
        }
        if tile && row.w < 85. && output.value.is_some() && output.extra.is_empty() {
            let x = if row.w >= 60. { 43. } else { 0. };
            output.compact(c, rect(left, y - 2.5, row.w - x, 5.), tint);
            if x > 0. {
                c.scalar(
                    row.part(row.w - x, 0., x, row.h),
                    output.value.unwrap(),
                    10.,
                    tint,
                    3,
                    false,
                );
            }
        } else if tile && row.w < 60. {
            output.compact(c, row, tint);
        } else {
            output.footer(c, row, n, tint, dense, label, trace);
        }
    }
}
