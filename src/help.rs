//! Read-only guidance. Workspace operations live in Commands.
use crate::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Topic {
    Stack,
    Block,
    Show,
}

const ACTIONS: [(&str, &str); 5] = [
    ("help:stack", "Stack"),
    ("help:block", "Block"),
    ("help:show", "Show"),
    ("bindings", "Keyboard shortcuts"),
    ("help:close", "Close"),
];

type Tip = (&'static str, String, String);

fn tip(icon: &'static str, heading: &str, detail: &str) -> Tip {
    (icon, heading.into(), detail.into())
}

fn block_tips(node: Option<&Node>) -> Vec<Tip> {
    let Some(n) = node else {
        return vec![tip(
            "blocks",
            "Select a Block",
            "Choose a Block in Stack or Outline, then return here to see its inputs and output.",
        )];
    };
    let name = title(&n.behavior);
    let Some(b) = scenic::catalog().iter().find(|b| b.key == n.behavior) else {
        return vec![tip(
            "blocks",
            &name,
            "This Block has no entry in the engine catalog.",
        )];
    };
    let info = |k: &str| {
        b.info
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("Unspecified")
    };
    let mut tips = vec![
        tip("blocks", &name, &format!("Input · {}", info("inputs"))),
        tip("activity", "Output", info("output")),
    ];
    let count = b
        .defaults
        .keys()
        .filter(|k| select_block::active(n, k))
        .count();
    if count > 3 {
        tips.push(tip(
            "sliders-horizontal",
            "Parameters",
            &format!("Open Inspector to edit all {count} parameters."),
        ));
    } else if count > 0 {
        let defaults = b
            .defaults
            .iter()
            .filter(|(k, _)| select_block::active(n, k))
            .map(|(k, v)| {
                let label = b
                    .info
                    .get("options")
                    .and_then(|o| o.get(k))
                    .and_then(|list| list.get(v.as_u64()? as usize))
                    .and_then(Value::as_str);
                let value = if let Some(s) = label.or_else(|| v.as_str()) {
                    if s.is_empty() {
                        "unset".to_owned()
                    } else {
                        s.into()
                    }
                } else if let Some(x) = v.as_f64() {
                    x.to_string()
                } else {
                    v.to_string()
                };
                format!("{k} {value}")
            })
            .collect::<Vec<_>>()
            .join("  ·  ");
        tips.push(tip("sliders-horizontal", "Defaults", &defaults));
    }
    tips
}

impl Studio {
    pub fn open_help(&mut self, page: &str) {
        let topic = match page {
            "close" => {
                self.popup = None;
                self.focus.clear();
                return;
            }
            "block" => Topic::Block,
            "show" => Topic::Show,
            "" if self.desk.open => Topic::Show,
            _ => Topic::Stack,
        };
        self.focus = format!("menu:{}", ACTIONS[topic as usize].0);
        self.popup = Some(Popup {
            pos: self.at,
            rows: ACTIONS
                .iter()
                .map(|&(k, label)| (k.into(), label.into()))
                .chain((topic == Topic::Block).then(|| ("guide".into(), "Block guide".into())))
                .collect(),
            help: Some(topic),
        });
    }
    pub fn paint_help(&self, c: &mut Canvas, m: &Popup, topic: Topic) {
        let tips = match topic {
            Topic::Stack => vec![
                tip(
                    "blocks",
                    "Connect Blocks",
                    "Tap a connector to add an input. Inputs sit above their Block and run left to right.",
                ),
                tip(
                    "git-branch",
                    "Move a branch",
                    "Choose Branch to drag a Block with its inputs. Choose Block to move it alone.",
                ),
                tip(
                    "cable",
                    "Drive a parameter",
                    "In Inspector, use the cable beside a parameter to control it with another Stack.",
                ),
            ],
            Topic::Block => block_tips(self.doc.node()),
            Topic::Show => vec![
                tip(
                    "cable",
                    "Patch fixtures",
                    "In Show, open Patch. Choose a model, count and starting address, then check for overlaps.",
                ),
                tip(
                    "blocks",
                    "Capture a look",
                    "Select fixtures in Looks. Capture all layers to recall their Stacks and drivers together.",
                ),
                tip(
                    "clapperboard",
                    "Run cues",
                    "In Perform, set the cue order and fade times. Press GO to advance to the next cue.",
                ),
            ],
        };
        let w = (self.size.x - 16.).min(416.);
        let h = (self.size.y - 16.).min(if w < 360. { 400. } else { 366. });
        let right = c
            .hits
            .iter()
            .find(|hit| hit.key == "help")
            .map(|hit| hit.r.end().x)
            .unwrap_or(self.size.x - 8.);
        let x = (right - w).min(self.size.x - w - 8.).max(8.);
        let y = 58f32.min(self.size.y - h - 8.);
        let r = rect(x, y, w, h);
        c.fill(r.shift(p(0., 4.)).inset(-2.), 12., BG);
        c.outline(r, 11., BASE, 0x46627c);
        c.hit(r, "help-body", "Help");
        c.icon(r.at() + p(15., 14.), "help", 18., MINT);
        c.bold(r.at() + p(41., 13.), "Help", 16., WHITE);
        let step = (w - 20.) / 3.;
        for (i, (key, label)) in m.rows.iter().enumerate() {
            let q = match i {
                5 => r.part(w * 0.52 + 3., h - 46., w * 0.48 - 15., 34.),
                4 => r.part(w - 44., 6., 34., 34.),
                3 => r.part(
                    12.,
                    h - 46.,
                    if topic == Topic::Block {
                        w * 0.52 - 15.
                    } else {
                        w - 24.
                    },
                    34.,
                ),
                _ => r.part(12. + i as f32 * step, 48., step - 4., 35.),
            };
            let active = i == topic as usize;
            c.action(
                q,
                format!("menu:{key}"),
                self.action_icon(key),
                label,
                if active { MINT } else { WHITE },
            );
            if active && let Some(hit) = c.hits.last_mut() {
                for (_, head, body) in &tips {
                    hit.label.push_str(&format!(". {head}. {body}"));
                }
            }
        }
        let stride = (h - 145.) / 3.;
        let font = if stride < 71. || w < 360. { 12. } else { 13. };
        let available = w - 34.;
        for (i, (icon, head, body)) in tips.iter().enumerate() {
            let top = 95. + stride * i as f32;
            c.section(r.part(16., top, available, 18.), icon, head, "");
            let mut rest = body.as_str();
            let lines = ((stride - 22.) / (font + 3.)).floor().max(1.) as usize;
            for j in 0..lines {
                let mut end = rest.len();
                if j + 1 < lines && panel_kit::width(rest, font) > available - 1. {
                    end = rest
                        .match_indices(' ')
                        .map(|(i, _)| i)
                        .take_while(|&i| panel_kit::width(&rest[..i], font) <= available - 1.)
                        .last()
                        .unwrap_or(end);
                }
                c.caption(
                    r.part(
                        16.,
                        top + 20. + j as f32 * (font + 3.),
                        available,
                        font + 3.,
                    ),
                    &rest[..end],
                    font,
                    WHITE,
                );
                rest = rest[end..].trim_start();
                if rest.is_empty() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_is_read_only_and_commands_stay_available() {
        let mut s = Studio::new();
        let before = (s.events, s.serial, s.doc.selection);
        for size in [p(320., 568.), p(844., 390.), p(1440., 900.)] {
            s.frame(size);
            s.action("help");
            for (key, _) in &ACTIONS[..3] {
                s.invoke(&format!("menu:{key}"));
                s.frame(size);
                let controls = s.controls();
                assert_eq!(
                    controls.len(),
                    ACTIONS.len() + usize::from(*key == "help:block")
                );
                for (action, _) in ACTIONS {
                    let r = controls
                        .iter()
                        .find(|h| h.key == format!("menu:{action}"))
                        .unwrap()
                        .r;
                    assert!(r.x >= 0. && r.y >= 0. && r.end().x <= size.x && r.end().y <= size.y);
                }
            }
            s.invoke("menu:help:close");
            assert!(s.popup.is_none());
        }
        assert_eq!(before, (s.events, s.serial, s.doc.selection));
        for key in [
            "help",
            "display",
            "palette",
            "bindings",
            "field:query",
            "save",
            "load",
            "undo",
            "redo",
            "one",
            "drivers",
            "fit",
            "reduce",
            "reset",
        ] {
            assert!(commands::catalog().iter().any(|e| e.id == key), "{key}");
        }
    }
    #[test]
    fn selection_uses_the_engine_contract() {
        assert!(block_tips(None)[0].1.contains("Select"));
        let s = Studio::new();
        let mut node = s.doc.node().unwrap().clone();
        node.behavior = "Modify.Value.Map".into();
        let tips = block_tips(Some(&node));
        assert!(tips[0].2.contains("Value in source range"));
        assert_eq!(tips[1].2, "Value in target range");
        assert!(tips[2].2.contains("4 parameters"));
        node.behavior = "Create.Value.LFO".into();
        assert!(block_tips(Some(&node))[2].2.contains("Sawtooth"));
    }
}
