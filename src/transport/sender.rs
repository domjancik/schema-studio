//! Native session output. Only the latest evaluated frame waits for the device.
//! Driver calls run on their own thread and never hold the producer's lock.
use super::output::{Plan, State};
use super::*;
use schema_rs::model::{OutputConfig, Snapshot};
use std::sync::{Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Port {
    pub bus: Arc<Bus>,
    worker: Option<JoinHandle<()>>,
    #[cfg(test)]
    local_receiver: Option<std::net::SocketAddr>,
}
#[derive(Default)]
pub(crate) struct Bus {
    shared: Mutex<Shared>,
    wake: Condvar,
}
#[derive(Default)]
struct Shared {
    state: State,
    run: Option<Run>,
}
struct Run {
    plan: Arc<Plan>,
    pending: Option<Arc<Plan>>,
    latest: Option<Snapshot>,
    received: Instant,
}
impl Shared {
    fn stop(&mut self, reason: &str) {
        if self.run.take().is_some() {
            self.state.stopping = true;
            self.state.note = reason.into();
        }
    }
}
impl Bus {
    // Queue the route mask before submitting the edit. Only a complete evaluated
    // frame from that edit (or a later coalesced edit) can switch the worker.
    pub(super) fn repatch(&self, mut next: Plan, hold: bool) -> Result<(), String> {
        let mut shared = self.shared.lock().unwrap();
        let run = shared.run.as_mut().ok_or("Output is no longer running")?;
        let prior = run.pending.as_ref().unwrap_or(&run.plan);
        if prior.authored != next.authored || prior.config != next.config {
            return Err("Review the output destination first".into());
        }
        for (key, old) in &prior.slots {
            let used = next.slots.get(key);
            let held = prior.held.get(key);
            let mask: Vec<_> = (0..512)
                .map(|i| {
                    !used.is_some_and(|m| m[i]) && (held.is_some_and(|m| m[i]) || hold && old[i])
                })
                .collect();
            // Keep transmitting retired universes to enforce hold/zero and blackout.
            next.slots
                .entry(key.clone())
                .or_insert_with(|| vec![false; 512]);
            if mask.contains(&true) {
                next.held.insert(key.clone(), mask);
            }
        }
        run.pending = Some(Arc::new(next));
        Ok(())
    }
    pub fn state(&self) -> State {
        self.shared.lock().unwrap().state.clone()
    }
    pub fn stop(&self, reason: &str) {
        self.shared.lock().unwrap().stop(reason);
        self.wake.notify_one();
    }
    pub fn publish(&self, serial: u64, p: &Project, snap: &Snapshot, error: &str) {
        let mut shared = self.shared.lock().unwrap();
        let Some(run) = &mut shared.run else { return };
        if serial < run.plan.serial {
            return;
        }
        let reason = if !error.is_empty() {
            "Engine error"
        } else if p.output != run.plan.authored {
            "Output changed"
        } else if snap.channel_test.is_some() || snap.debug_focus.is_some() {
            "Test or debug active"
        } else {
            ""
        };
        if !reason.is_empty() {
            shared.stop(reason);
        } else if snap.evaluated_revision != Some(snap.revision) {
            // A command may have changed the project after this evaluation.
            return;
        } else {
            if run.pending.as_ref().is_some_and(|p| serial >= p.serial) {
                run.plan = run.pending.take().unwrap();
                run.latest = None;
            }
            let mut next = Snapshot::default();
            next.blackout = snap.blackout;
            let mut complete = true;
            for (id, universes) in &run.plan.routes {
                let source = if id.is_empty() {
                    Some(&snap.universes)
                } else {
                    snap.destination_universes.get(id)
                };
                let target = if id.is_empty() {
                    &mut next.universes
                } else {
                    next.destination_universes.entry(id.clone()).or_default()
                };
                for u in universes {
                    if let Some(bytes) = source.and_then(|m| m.get(u)).filter(|b| b.len() == 512) {
                        target.insert(*u, bytes.clone());
                    } else {
                        complete = false;
                    }
                }
            }
            if complete {
                for (id, u) in run.plan.slots.keys() {
                    channels(&mut next, id, *u);
                }
                run.latest = Some(next);
                run.received = Instant::now();
            } else {
                shared.stop("Patch no longer available");
            }
        }
        self.wake.notify_one();
    }
    fn next(&self, due: Instant) -> Option<(Snapshot, Arc<Plan>)> {
        let mut shared = self.shared.lock().unwrap();
        loop {
            let run = shared.run.as_mut()?;
            let now = Instant::now();
            let deadline = run.received + Duration::from_secs(1);
            if now >= deadline {
                shared.stop("Engine frames stalled");
                return None;
            }
            if now >= due && run.latest.is_some() {
                return Some((run.latest.take()?, run.plan.clone()));
            }
            let until = if now < due {
                due.min(deadline)
            } else {
                deadline
            };
            shared = self.wake.wait_timeout(shared, until - now).unwrap().0;
        }
    }
}
fn channels<'a>(frame: &'a mut Snapshot, id: &str, u: u16) -> &'a mut Vec<u8> {
    let universes = if id.is_empty() {
        &mut frame.universes
    } else {
        frame
            .destination_universes
            .entry(id.to_owned())
            .or_default()
    };
    universes.entry(u).or_insert_with(|| vec![0; 512])
}
trait Sink {
    fn write(&mut self, config: &OutputConfig, frame: &Snapshot) -> Result<(), String>;
}
enum Native {
    Art(schema_rs::artnet::Sender),
    #[cfg(any(windows, target_os = "macos"))]
    Usb(schema_rs::OpenDmxSender),
}
impl Native {
    fn open(cfg: &OutputConfig) -> Result<Self, String> {
        if cfg.transport.is_art_net() {
            return schema_rs::artnet::Sender::new().map(Self::Art);
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            let list = schema_rs::open_dmx_devices()?;
            if list.iter().filter(|d| d.serial == cfg.device).count() != 1 {
                return Err("USB device missing or ambiguous".into());
            }
            schema_rs::OpenDmxSender::open(&cfg.device).map(Self::Usb)
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        Err("Open DMX requires Windows or macOS".into())
    }
}
impl Sink for Native {
    fn write(&mut self, cfg: &OutputConfig, s: &Snapshot) -> Result<(), String> {
        match self {
            Self::Art(tx) => tx.send_frame(cfg, s),
            #[cfg(any(windows, target_os = "macos"))]
            Self::Usb(tx) => tx.send(
                s.universes
                    .get(&cfg.universe)
                    .ok_or("Missing USB universe")?,
            ),
        }
    }
}
fn send_loop<T: Sink>(
    bus: &Bus,
    cfg: &OutputConfig,
    open: impl FnOnce(&OutputConfig) -> Result<T, String>,
) -> Result<(), String> {
    let mut due = Instant::now();
    let period = Duration::from_secs_f64(1. / cfg.fps as f64);
    let mut sink = None;
    let mut zeros = None;
    let mut result = Ok(());
    let mut open = Some(open);
    let mut since = Instant::now();
    let mut count = 0;
    let mut previous = Snapshot::default();
    let mut last_plan: Option<Arc<Plan>> = None;
    while let Some((mut frame, plan)) = bus.next(due) {
        if let Some(open) = open.take() {
            sink = Some(open(cfg)?);
            // Device discovery/open can block. Never send the stale startup frame.
            continue;
        }
        if bus.shared.lock().unwrap().run.is_none() {
            break;
        }
        if !frame.blackout {
            for ((id, u), mask) in &plan.held {
                let from = channels(&mut previous, id, *u);
                let to = channels(&mut frame, id, *u);
                for (i, held) in mask.iter().enumerate() {
                    if *held {
                        to[i] = from[i];
                    }
                }
            }
        }
        if !last_plan.as_ref().is_some_and(|p| Arc::ptr_eq(p, &plan)) {
            last_plan = Some(plan);
            let mut packet = frame.clone();
            for bytes in packet.universes.values_mut().chain(
                packet
                    .destination_universes
                    .values_mut()
                    .flat_map(|m| m.values_mut()),
            ) {
                bytes.fill(0);
            }
            zeros = Some(packet);
        }
        let start = Instant::now();
        if let Err(e) = sink.as_mut().unwrap().write(cfg, &frame) {
            result = Err(e);
            break;
        }
        if !frame.blackout {
            previous = frame;
        }
        due = start + period;
        let mut shared = bus.shared.lock().unwrap();
        shared.state.frames += 1;
        count += 1;
        let elapsed = since.elapsed().as_secs_f32();
        if elapsed >= 1. {
            shared.state.rate = count as f32 / elapsed;
            count = 0;
            since = Instant::now();
        }
    }
    // Close with a zero frame on exactly the reviewed destinations.
    if let (Some(sink), Some(packet)) = (sink.as_mut(), zeros.as_ref()) {
        if let Err(e) = sink.write(cfg, packet) {
            return Err(format!("Final zero frame failed · {e}"));
        }
    }
    result
}
impl Port {
    pub(super) fn start(&mut self, plan: Plan) -> Result<(), String> {
        #[cfg(test)]
        if !plan.config.transport.is_art_net()
            || !plan.config.destinations.is_empty()
            || !self
                .local_receiver
                .is_some_and(|a| a.ip().is_loopback() && a.to_string() == plan.config.target)
        {
            return Err("Hardware disabled in tests".into());
        }
        self.launch(plan, Native::open)
    }
    fn launch<T: Sink>(
        &mut self,
        plan: Plan,
        open: impl FnOnce(&OutputConfig) -> Result<T, String> + Send + 'static,
    ) -> Result<(), String> {
        if self.bus.state().busy() {
            return Err("Output is already active".into());
        }
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
        let plan = Arc::new(plan);
        *self.bus.shared.lock().unwrap() = Shared {
            state: State {
                active: true,
                ..Default::default()
            },
            run: Some(Run {
                plan: plan.clone(),
                pending: None,
                latest: None,
                received: Instant::now(),
            }),
        };
        let bus = self.bus.clone();
        let task = std::thread::Builder::new()
            .name("Studio output".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    send_loop(&bus, &plan.config, open)
                }))
                .unwrap_or_else(|_| Err("Output driver stopped unexpectedly".into()));
                let mut shared = bus.shared.lock().unwrap();
                shared.run = None;
                shared.state.active = false;
                shared.state.stopping = false;
                if let Err(e) = result {
                    shared.state.note = e;
                    shared.state.failed = true;
                }
            });
        match task {
            Ok(t) => {
                self.worker = Some(t);
                Ok(())
            }
            Err(e) => {
                *self.bus.shared.lock().unwrap() = Shared::default();
                Err(e.to_string())
            }
        }
    }
}
impl Drop for Port {
    fn drop(&mut self) {
        self.bus.stop("");
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests;
