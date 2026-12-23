//! Read-only discovery. Keep scan state on the connection, never in project history.
use super::*;
#[cfg(test)]
mod tests;

#[derive(Deserialize)]
pub(crate) struct Device {
    serial: String,
    description: String,
}
#[derive(Deserialize)]
struct Inventory {
    open_dmx: bool,
    devices: Vec<Device>,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) enum Devices {
    #[default]
    Idle,
    Queued,
    Reading,
    #[cfg(any(windows, target_os = "macos"))]
    Local(std::sync::mpsc::Receiver<Result<Vec<Device>, String>>),
    Found(Vec<Device>, bool),
    Unavailable(&'static str),
}

fn valid(serial: &str) -> bool {
    (1..=64).contains(&serial.len())
        && serial
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

impl Devices {
    pub(crate) fn busy(&self) -> bool {
        match self {
            Self::Queued | Self::Reading => true,
            #[cfg(any(windows, target_os = "macos"))]
            Self::Local(_) => true,
            _ => false,
        }
    }

    pub(crate) fn local() -> Self {
        #[cfg(all(not(test), any(windows, target_os = "macos")))]
        {
            Self::native()
        }
        #[cfg(any(test, not(any(windows, target_os = "macos"))))]
        {
            Self::Unavailable("No local USB access")
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn native() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("FTDI discovery".into())
            .spawn(move || {
                let list = schema_rs::open_dmx_devices().map(|items| {
                    items
                        .into_iter()
                        .map(|d| Device {
                            serial: d.serial,
                            description: d.description,
                        })
                        .collect()
                });
                let _ = tx.send(list);
            });
        if worker.is_ok() {
            Self::Local(rx)
        } else {
            Self::Unavailable("USB scan failed")
        }
    }

    pub(crate) fn poll(&mut self) {
        #[cfg(any(windows, target_os = "macos"))]
        if let Self::Local(rx) = self {
            *self = match rx.try_recv() {
                Ok(Ok(list)) => Self::list(list, true),
                Ok(Err(_)) => Self::Unavailable("Check FTDI D2XX driver"),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Self::Unavailable("USB scan interrupted"),
            };
        }
    }

    pub(crate) fn remote(code: u16, text: &str) -> Self {
        let reason = match code {
            200 if text.len() <= 256 * 1024 => match serde_json::from_str::<Inventory>(text) {
                Ok(i)
                    if i.error.as_deref().is_some_and(|s| !s.is_empty())
                        && i.devices.is_empty() =>
                {
                    if i.open_dmx {
                        "Check node FTDI driver"
                    } else {
                        "Node USB unavailable"
                    }
                }
                Ok(i) if i.devices.len() <= 256 => return Self::list(i.devices, i.open_dmx),
                _ => "Invalid device list",
            },
            401 | 403 => "Device access denied",
            404 | 405 | 501 => "Node lacks discovery",
            429 => "Retry in one minute",
            0 if cfg!(target_arch = "wasm32") => "Check node origin",
            _ => "Node scan failed",
        };
        Self::Unavailable(reason)
    }

    fn list(mut items: Vec<Device>, supported: bool) -> Self {
        for d in &mut items {
            d.description = d
                .description
                .chars()
                .filter(|c| !c.is_control())
                .take(100)
                .collect();
            if d.description.trim().is_empty() {
                d.description = "FTDI USB".into()
            }
        }
        items.sort_by(|a, b| a.serial.cmp(&b.serial));
        Self::Found(items, supported)
    }

    pub(crate) fn unique(&self, serial: &str) -> bool {
        valid(serial)
            && matches!(self, Self::Found(items,_) if items.iter().filter(|d| d.serial==serial).count()==1)
    }

    fn status(&self, saved: &str) -> (&str, u32) {
        match self {
            Self::Idle => ("Scan devices", BLUE),
            Self::Unavailable(msg) => (msg, GOLD),
            Self::Found(list, _)
                if !saved.is_empty() && !list.iter().any(|d| d.serial == saved) =>
            {
                ("Disconnected", GOLD)
            }
            Self::Found(list, _) if list.is_empty() => ("No devices found", DIM),
            Self::Found(_, _) if !saved.is_empty() && !self.unique(saved) => {
                ("Ambiguous serial", GOLD)
            }
            Self::Found(list, _) if !saved.is_empty() => (
                &list.iter().find(|d| d.serial == saved).unwrap().description,
                MINT,
            ),
            Self::Found(list, _) if list.len() == 1 && self.unique(&list[0].serial) => {
                ("One device · tap to use", MINT)
            }
            Self::Found(_, _) => ("Choose a device", WHITE),
            _ => ("Scanning…", BLUE),
        }
    }
}

impl Studio {
    pub(super) fn device_summary(&self, c: &mut Canvas, q: Box2) {
        let serial = &self.doc.project.output.device;
        let (label, tone) = self.node.devices.status(serial);
        let row = q.part(0., 0., q.w, 48.);
        c.outline(row, 6., BG, if row.has(c.at) { MINT } else { EDGE });
        c.caption(row.part(9., 3., q.w - 34., 21.), serial, 13., WHITE);
        c.caption(row.part(9., 24., q.w - 34., 19.), label, 11., tone);
        c.icon(row.at() + p(q.w - 22., 16.), "chevron-right", 15., DIM);
        c.hit(row, "tx:dmx", format!("Open DMX · {serial} · {label}"));
    }

    pub(super) fn device_list(&self, c: &mut Canvas, take: &mut impl FnMut(f32) -> Box2, w: f32) {
        let scan = &self.node.devices;
        let cfg = &self.doc.project.output;
        let remote = self.node.devices_remote();
        let local = self.transport.machine.picking;
        let override_serial = self.machine_text("device");
        let selected = if local && !override_serial.is_empty() {
            &override_serial
        } else {
            &cfg.device
        };
        let host = if local {
            "USB override"
        } else if remote {
            "Node USB"
        } else if cfg!(target_arch = "wasm32") {
            "Browser"
        } else {
            "Local USB"
        };
        let head = take(34.);
        c.section(head.part(0., 0., w - 35., 30.), "unplug", host, "");
        c.action(
            head.part(w - 30., 0., 30., 30.),
            "tx:dismiss",
            "x",
            "Close",
            DIM,
        );
        if remote {
            c.caption(take(22.), &self.node.address, 11., DIM);
            c.caption(take(21.), "Selection stays local", 11., DIM);
        }
        if !selected.is_empty() {
            c.caption(take(21.), &format!("Saved · {selected}"), 12., WHITE);
        }
        let (status, tone) = scan.status(selected);
        c.caption(take(24.), status, 12., tone);
        let browser = !remote && cfg!(target_arch = "wasm32");
        if browser {
            c.caption(take(21.), "Use desktop or a node", 11., DIM);
            c.action(take(36.), "open:Node", "cable", "Connect to node", BLUE);
        } else if !scan.busy() {
            let q = take(38.);
            c.action(
                q.part(0., 0., w, 32.),
                "tx:rescan",
                "rotate-ccw",
                "Refresh devices",
                BLUE,
            );
        }
        if let Devices::Found(items, supported) = scan {
            if !supported {
                c.caption(take(24.), "Inventory only · no sender", 11., GOLD);
            }
            for (i, d) in items.iter().enumerate() {
                let q = take(52.).part(0., 0., w, 48.);
                let unique = valid(&d.serial)
                    && (i == 0 || items[i - 1].serial != d.serial)
                    && items.get(i + 1).is_none_or(|next| next.serial != d.serial);
                let active =
                    unique && (&d.serial == selected || (items.len() == 1 && selected.is_empty()));
                let tone = if !unique {
                    GOLD
                } else if active {
                    MINT
                } else {
                    WHITE
                };
                let name = if !valid(&d.serial) {
                    "Invalid serial"
                } else if !unique {
                    "Duplicate serial"
                } else {
                    &d.description
                };
                if unique {
                    c.row(
                        q,
                        format!("tx:use:{}", d.serial),
                        active,
                        &format!("Use {name} · {}", d.serial),
                    );
                    c.icon(
                        q.at() + p(w - 24., 16.),
                        if active { "check" } else { "chevron-right" },
                        15.,
                        tone,
                    );
                }
                c.caption(q.part(10., 3., w - 36., 21.), name, 13., tone);
                c.caption(q.part(10., 24., w - 36., 19.), &d.serial, 11., DIM);
                if q.has(c.at) {
                    c.port_hint = Some(format!("{name} · {}", d.serial));
                }
            }
        }
        take(5.);
        c.action(take(34.), "tx:manual", "pencil", "Enter serial", WHITE);
    }
}
