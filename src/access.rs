use crate::Studio;
use accesskit::*;
use accesskit_windows::{HWND, SubclassingAdapter};
use std::sync::mpsc::*;
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
struct Init;
impl ActivationHandler for Init {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        None
    }
}
struct Input(Sender<ActionRequest>);
impl ActionHandler for Input {
    fn do_action(&mut self, r: ActionRequest) {
        let _ = self.0.send(r);
    }
}
pub struct Access {
    adapter: SubclassingAdapter,
    rx: Receiver<ActionRequest>,
}
impl Access {
    pub fn new(w: &Window) -> Self {
        let RawWindowHandle::Win32(h) = w.window_handle().unwrap().as_raw() else {
            unreachable!()
        };
        let (tx, rx) = channel();
        Self {
            adapter: SubclassingAdapter::new(HWND(h.hwnd.get() as *mut _), Init, Input(tx)),
            rx,
        }
    }
    pub fn update(&mut self, s: &mut Studio, scale: f32) {
        for req in self.rx.try_iter() {
            let Some(item) = s
                .controls()
                .get(req.target_node.0.saturating_sub(1) as usize)
                .cloned()
            else {
                continue;
            };
            s.focus = item.key.clone();
            match req.action {
                Action::Click => s.invoke(&item.key),
                Action::Increment => s.bump(&item.key, 1.),
                Action::Decrement => s.bump(&item.key, -1.),
                _ => {}
            }
        }
        if let Some(events) = self.adapter.update_if_active(|| tree(s, scale)) {
            events.raise()
        }
    }
}
fn tree(s: &Studio, scale: f32) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label("Schéma Studio");
    let mut nodes = vec![];
    let mut focus = NodeId(0);
    for (i, item) in s.controls().iter().enumerate() {
        let id = NodeId(1 + i as u64);
        let r = item.r;
        let a = r.at() * scale;
        let b = r.end() * scale;
        let inline = item
            .key
            .strip_prefix("inline:")
            .and_then(|s| s.split_once(':'))
            .and_then(|(id, action)| {
                Some((id.parse::<u64>().ok()?, action.strip_prefix("slider:")?))
            });
        let slider = item.key.starts_with("slider:") || inline.is_some();
        let mut n = Node::new(if slider { Role::Slider } else { Role::Button });
        n.set_bounds(Rect::new(a.x as f64, a.y as f64, b.x as f64, b.y as f64));
        n.set_label(item.label.clone());
        n.add_action(Action::Focus);
        n.add_action(Action::Click);
        if slider {
            n.add_action(Action::Increment);
            n.add_action(Action::Decrement);
            let value = if let Some((id, key)) = inline {
                s.visible_root().and_then(|r| r.find(id)).and_then(|node| {
                    let (op, k) = key.split_once(':')?;
                    if op == "prop" {
                        crate::prop(node, k).as_f64()
                    } else {
                        Some(s.displayed_range(item.scope, node, k).0[usize::from(op == "max")])
                    }
                })
            } else {
                s.read(&item.key[7..]).as_f64()
            };
            if let Some(v) = value {
                n.set_numeric_value(v)
            }
        }
        if item.key == s.focus
            || s.palette.as_ref().is_some_and(|m| {
                !m.editing
                    && !m.reset_all
                    && m.selected()
                        .is_some_and(|e| item.key.strip_prefix("cmd:run:") == Some(e.id.as_str()))
            })
        {
            focus = id
        }
        root.push_child(id);
        nodes.push((id, n))
    }
    nodes.push((NodeId(0), root));
    TreeUpdate {
        nodes,
        tree: Some(Tree::new(NodeId(0))),
        tree_id: TreeId::ROOT,
        focus,
    }
}
