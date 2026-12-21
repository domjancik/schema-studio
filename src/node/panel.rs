use super::*;

impl Studio {
    pub(crate) fn node_panel(&self, c: &mut Canvas, r: Box2, offset: f32) -> f32 {
        let n = &self.node;
        let w = r.w - 24.;
        let mut y = 9. - offset;
        let mut row = |height: f32| {
            let q = r.part(12., y, w, height);
            y += height;
            q
        };
        let pair = |q: Box2| {
            let half = (w - 6.) / 2.;
            [q.part(0., 0., half, 33.), q.part(half + 6., 0., half, 33.)]
        };
        let (status, tone) = n.badge();
        let head = row(28.);
        c.section(head, "workflow", "Schéma node", "");
        c.right(head, status, 12., tone);
        #[cfg(not(target_arch = "wasm32"))]
        if !n.active && self.sharing.panel(c, w, &mut row) {
            return y;
        }
        let q = row(40.).inset(1.);
        c.outline(q, 6., BG, EDGE);
        let url = if n.address.is_empty() {
            "https://host:port"
        } else {
            &n.address
        };
        c.caption(
            q.part(10., 0., w - 43., q.h),
            url,
            13.,
            if n.address.is_empty() { MUTED } else { WHITE },
        );
        if !n.active {
            c.icon(q.at() + p(w - 28., 11.), "pencil", 15., MINT);
            c.hit(q, "field:nodeurl", format!("Node address · {url}"));
        }
        row(5.);
        if !n.active {
            let options = row(78.);
            let width = (w - 5.) / 2.;
            for (i, (mode, action, label)) in [
                (Access::Pair, "node:pair", "Pair"),
                (Access::Open, "node:open", "Open"),
                (Access::Portal, "node:portal", "Portal PIN"),
                (Access::Engine, "node:engine", "Engine"),
            ]
            .into_iter()
            .enumerate()
            {
                c.btn(
                    options.part(
                        (i % 2) as f32 * (width + 5.),
                        (i / 2) as f32 * 39.,
                        width,
                        33.,
                    ),
                    action,
                    label,
                    n.access == mode,
                );
            }
            let message = match n.access {
                Access::Pair => "Desktop or node · PIN or HTTPS token",
                Access::Open => "No login · for unprotected nodes",
                Access::Portal => "Device portal · 4 or 6 digit PIN",
                Access::Engine => "Direct engine · token or legacy PIN",
            };
            let mut explain = |text: &str, color| {
                for line in ui_core::interaction::wrap(text, w - 4., |s| panel_kit::width(s, 12.)) {
                    c.caption(row(20.), &line, 12., color);
                }
            };
            explain(message, DIM);
            if n.access != Access::Open && n.address.starts_with("http://") {
                explain("Unencrypted HTTP · use only on a trusted network.", GOLD)
            }
            #[cfg(target_arch = "wasm32")]
            if matches!(n.access, Access::Engine | Access::Pair) {
                explain(
                    "Allow local network access when asked. The node must allow this Studio site.",
                    DIM,
                );
            }
            #[cfg(target_arch = "wasm32")]
            if n.access == Access::Portal && !http::same_origin(&n.address) {
                explain(
                    "Use desktop Studio for a portal on another origin. Choose Pair for a node with Studio web access enabled.",
                    GOLD,
                );
            }
            row(6.);
            if n.cooldown > now() {
                c.caption(
                    row(35.),
                    &format!("Retry in {:.0} s", (n.cooldown - now()).ceil()),
                    13.,
                    GOLD,
                )
            } else {
                c.action(
                    row(35.),
                    "node:connect",
                    "workflow",
                    match n.access {
                        Access::Portal => "Enter portal PIN…",
                        Access::Engine => "Enter PIN or token…",
                        Access::Pair if n.scanned => "Enter pairing PIN…",
                        Access::Pair => "Enter PIN or token…",
                        Access::Open => "Connect",
                    },
                    MINT,
                );
            }
            if !n.notice.is_empty() {
                for line in
                    ui_core::interaction::wrap(&n.notice, w - 4., |s| panel_kit::width(s, 12.))
                {
                    c.caption(row(20.), &line, 12., GOLD);
                }
            }
            if !n.error.is_empty() {
                for line in
                    ui_core::interaction::wrap(&n.error, w - 4., |s| panel_kit::width(s, 12.))
                {
                    c.caption(row(20.), &line, 12., GOLD);
                }
            }
            row(12.);
            c.section(row(28.), "eye", "Live monitor", "");
            c.caption(
                row(22.),
                "Enter the node’s HTTP or HTTPS address.",
                12.,
                WHITE,
            );
            c.caption(
                row(22.),
                "Connecting leaves your local project running.",
                12.,
                DIM,
            );
            c.caption(
                row(22.),
                "Save stays local. Commit updates the node.",
                12.,
                DIM,
            );

            return y;
        }
        if matches!(n.pending, Some(Request::Logout | Request::Revoke)) {
            c.caption(row(34.), "Signing out…", 12., DIM);
            return y;
        }
        if n.access != Access::Open && n.latest.is_some() && !n.previewing() && n.sending.is_none()
        {
            let tabs = row(39.);
            let width = (w - 10.) / 3.;
            for (i, (key, title)) in [
                ("edit", "Edit"),
                ("history", "Snapshots"),
                ("perform", "Perform"),
            ]
            .into_iter()
            .enumerate()
            {
                c.btn(
                    tabs.part(i as f32 * (width + 5.), 0., width, 33.),
                    format!("node:vault:{key}"),
                    title,
                    n.archive.page == key || (i == 0 && n.archive.page.is_empty()),
                );
            }
            if n.archive.page == "history" || n.archive.page == "perform" {
                self.archive_panel(c, w, &mut row);
                return y;
            }
        }
        if n.previewing() {
            c.section(row(28.), "activity", "Installation", n.preview_status());
            if n.sending.is_none() && !n.preview.stopping {
                if n.can_commit(self.serial) {
                    if self.doc.fixture != DIR {
                        let [l, r] = pair(row(37.));
                        c.action(l, "node:vault:draft", "bookmark", "Full draft", MINT);
                        c.action(
                            r,
                            "node:vault:layer",
                            "bookmark",
                            &format!("Capture L{}", self.doc.layer + 1),
                            MINT,
                        );
                    } else {
                        c.action(
                            row(32.),
                            "node:vault:draft",
                            "bookmark",
                            "Capture draft snapshot",
                            MINT,
                        );
                    }
                    row(4.);
                }
                c.action(
                    row(38.),
                    "node:stop",
                    "x",
                    "Stop preview · restore node",
                    GOLD,
                );
                row(4.);
            }
        }
        if n.sending.is_none() {
            if n.failures > 0 && n.pending.is_none() {
                let [a, b] = pair(row(38.));
                c.action(a, "node:retry", "rotate-ccw", "Retry", MINT);
                c.action(
                    b,
                    "node:disconnect",
                    "unplug",
                    if matches!(n.access, Access::Portal | Access::Pair) {
                        "Sign out"
                    } else {
                        "Disconnect"
                    },
                    WHITE,
                );
            } else {
                c.action(
                    row(34.),
                    "node:disconnect",
                    "unplug",
                    if matches!(n.access, Access::Portal | Access::Pair)
                        && n.pending != Some(Request::Login)
                    {
                        "Sign out"
                    } else {
                        "Disconnect"
                    },
                    WHITE,
                );
                row(5.);
            }
        } else {
            c.caption(
                row(39.),
                "Sending once · waiting for acknowledgement",
                12.,
                BLUE,
            )
        }
        if !n.error.is_empty() {
            for line in ui_core::interaction::wrap(&n.error, w - 4., |s| panel_kit::width(s, 12.)) {
                c.caption(row(21.), &line, 12., GOLD);
            }
            c.caption(
                row(22.),
                &format!(
                    "Retrying in {:.0} s · edits stay local",
                    (n.next - now()).max(0.).ceil()
                ),
                12.,
                DIM,
            );
        }
        let Some(frame) = &n.latest else { return y };
        let snap = &frame.snapshot;
        let project = &frame.project;
        row(4.);
        c.section(
            row(27.),
            "activity",
            if n.ready() {
                if n.previewing() {
                    "Before preview"
                } else {
                    "Node snapshot"
                }
            } else {
                "Last snapshot"
            },
            &format!("Rev {}", snap.revision),
        );
        let q = row(57.);
        c.fill(q, 6., BG);
        c.caption(q.part(10., 3., w - 20., 24.), &project.name, 14., WHITE);
        c.caption(
            q.part(10., 27., w - 20., 24.),
            &format!(
                "{} fixtures  ·  {}  ·  frame {}",
                project.fixtures.len(),
                if snap.blackout {
                    "Blackout"
                } else if snap.paused {
                    "Paused"
                } else {
                    "Running"
                },
                snap.frame
            ),
            12.,
            if snap.blackout { GOLD } else { DIM },
        );
        let editable = n.writable();
        let live = n.output_may_be_live();
        let state = if n.access == Access::Pair && n.previewing() {
            "Desktop controls output · preview can change live lights"
        } else if n.access == Access::Pair && n.host_output.is_none() {
            "Output unknown · edits may affect live lights"
        } else if n.previewing() {
            if live {
                "Live · fixture Stacks and dimmers only"
            } else {
                "Node output disabled · preview only"
            }
        } else if !editable {
            "Read-only · monitor and pull"
        } else if live {
            "Output enabled · commit can change lights"
        } else {
            "Output disabled · revision-checked edits"
        };
        for line in ui_core::interaction::wrap(state, w - 4., |s| panel_kit::width(s, 12.)) {
            c.caption(
                row(22.),
                &line,
                12.,
                if editable && !live { MINT } else { GOLD },
            );
        }
        if !n.notice.is_empty() {
            let color = if n.notice.starts_with("Verified") {
                MINT
            } else if n.notice.starts_with("Editing") {
                DIM
            } else {
                GOLD
            };
            for line in ui_core::interaction::wrap(&n.notice, w - 4., |s| panel_kit::width(s, 12.))
            {
                c.caption(row(20.), &line, 12., color);
            }
        }
        if n.ready() && !n.preview.stopping {
            row(5.);
            if n.preview.confirm.is_some() {
                let warning = if live {
                    "Fixture Stack and dimmer edits can change lights immediately. Stop or expiry restores the running project. Studio blackout stays local."
                } else {
                    "Preview fixture Stacks and dimmers. Output is currently off. The host can enable it during preview."
                };
                for line in
                    ui_core::interaction::wrap(warning, w - 4., |s| panel_kit::width(s, 12.))
                {
                    c.caption(row(21.), &line, 12., GOLD)
                }
                row(4.);
                let [a, b] = pair(row(39.));
                c.action(a, "node:cancel", "x", "Cancel", WHITE);
                c.action(b, "node:arm", "eye", "Start preview", GOLD);
            } else if n.confirm_pull.is_some() {
                let prompt = if n.has_changes() {
                    "Replace unsent edits with the latest node revision? Undo restores your draft."
                } else if editable {
                    "Open this revision in Stack? It replaces your local project. Undo restores it."
                } else {
                    "Open a local copy? Undo restores your current project."
                };
                for line in ui_core::interaction::wrap(prompt, w - 4., |s| panel_kit::width(s, 12.))
                {
                    c.caption(row(21.), &line, 12., WHITE);
                }
                let [a, b] = pair(row(38.));
                c.action(a, "node:cancel", "x", "Cancel", WHITE);
                c.action(
                    b,
                    "node:accept",
                    if editable { "pencil" } else { "download" },
                    if editable {
                        "Start editing"
                    } else {
                        "Open copy"
                    },
                    MINT,
                );
            } else if let Some(plan) = &n.proposal {
                c.section(
                    row(28.),
                    "eye",
                    "Review edits",
                    &format!("Rev {}", plan.revision),
                );
                for detail in &plan.details {
                    for line in
                        ui_core::interaction::wrap(detail, w - 4., |s| panel_kit::width(s, 12.))
                    {
                        c.caption(row(21.), &line, 12., WHITE)
                    }
                }
                let caution = if n.previewing() {
                    "Commit keeps this draft as the node project and ends preview."
                } else if live {
                    "Commit changes the node project and may change lights immediately."
                } else {
                    "Commit changes the node project. Undo stays local."
                };
                for line in
                    ui_core::interaction::wrap(caution, w - 4., |s| panel_kit::width(s, 12.))
                {
                    c.caption(row(20.), &line, 12., if live { GOLD } else { DIM });
                }
                row(5.);
                if n.can_commit(self.serial) {
                    c.action(row(36.), "node:send", "check", "Commit to node", GOLD);
                } else {
                    c.caption(row(30.), "Waiting for node preview…", 12., DIM)
                }
                row(4.);
                c.action(row(33.), "node:cancel", "x", "Close review", WHITE);
            } else if n.following.is_some() {
                c.action(
                    row(34.),
                    "node:unfollow",
                    if editable { "pencil" } else { "pause" },
                    if editable {
                        "Switch to editing"
                    } else {
                        "Stop following edits"
                    },
                    MINT,
                );
            } else if n.checkout.is_some() {
                if editable {
                    if !n.previewing() && n.preview.supported {
                        c.action(
                            row(36.),
                            "node:preview",
                            "eye",
                            if live {
                                "Preview on installation"
                            } else {
                                "Preview on node"
                            },
                            GOLD,
                        );
                        row(5.);
                    } else if !n.previewing() && n.access != Access::Open {
                        for line in ui_core::interaction::wrap(
                            "Installation preview unavailable. Check the node version.",
                            w - 4.,
                            |s| panel_kit::width(s, 12.),
                        ) {
                            c.caption(row(19.), &line, 12., GOLD)
                        }
                    }
                    if n.previewing() {
                        if n.has_changes() {
                            c.action(row(35.), "node:review", "eye", "Review edits", MINT);
                            row(5.);
                        }
                        c.action(row(34.), "node:stack", "pencil", "Open Stack", WHITE);
                    } else if n.has_changes() {
                        c.action(row(35.), "node:review", "eye", "Review edits", MINT);
                        row(5.);
                        c.action(row(33.), "node:pull", "download", "Reload from node", WHITE);
                    } else {
                        c.action(row(35.), "node:stack", "pencil", "Open Stack", MINT);
                        row(5.);
                        let [a, b] = pair(row(38.));
                        c.action(a, "node:follow", "activity", "Follow edits", WHITE);
                        c.action(b, "node:pull", "download", "Reload", WHITE);
                    }
                } else {
                    c.action(
                        row(34.),
                        "node:follow",
                        "activity",
                        "Follow node edits",
                        WHITE,
                    );
                    row(5.);
                    c.action(row(34.), "node:pull", "download", "Pull local copy", MINT);
                }
            } else {
                c.action(
                    row(35.),
                    "node:pull",
                    if editable { "pencil" } else { "download" },
                    if editable {
                        "Edit node"
                    } else {
                        "Pull local copy"
                    },
                    MINT,
                );
            }
        }
        row(6.);
        c.section(
            row(27.),
            "lamp-ceiling",
            if n.previewing() {
                "Before preview"
            } else {
                "Captured on node"
            },
            &format!("{:.1} s", snap.time),
        );
        if snap.fixtures.is_empty() {
            c.caption(row(23.), "No evaluated fixtures", 12., DIM)
        }
        for (item, swatch) in snap.fixtures.iter().zip(&n.swatches) {
            let q = row(30.);
            if q.end().y < r.y || q.y >= r.end().y {
                continue;
            }
            let f = &item.fixture;
            let color = swatch.unwrap_or(BG);
            c.outline(q.part(2., 6., 18., 18.), 5., color, EDGE);
            c.caption(q.part(28., 0., w - 110., q.h), &f.name, 12.5, WHITE);
            let value = q.part(w - 86., 0., 84., q.h);
            if swatch.is_some() {
                c.readout(value, &format!("#{color:06X}"), 12., DIM, false)
            } else {
                c.right(value, "No capture", 11., MUTED)
            }
        }
        y
    }
}
