//! Embeddable workspace lifecycle. No window, renderer, transport or global event loop.
//! The host supplies a fresh instance ID on mount and routes only matching events.
pub trait Session {
    type Event;
    type Export;
    fn dispatch(&mut self, event: Self::Event) -> Result<(), String>;
    fn advance(&mut self, seconds: f64) -> Result<(), String>;
    fn export(&self) -> Self::Export;
}

pub struct Workspace<S, P> {
    id: u64,
    session: S,
    panels: Vec<P>,
    exportable: bool,
    interval: f64,
    last: Option<f64>,
    seen: Option<u64>,
    paused: bool,
    continuous: bool,
    dirty: bool,
}

impl<S: Session, P> Workspace<S, P> {
    pub fn new(id: u64, session: S, panels: Vec<P>, fps: u32) -> Self {
        Self {
            id,
            session,
            panels,
            exportable: false,
            interval: 1. / fps.clamp(1, 120) as f64,
            last: None,
            seen: None,
            paused: false,
            continuous: true,
            dirty: true,
        }
    }
    pub fn allow_export(mut self) -> Self {
        self.exportable = true;
        self
    }
    pub fn panels(&self) -> &[P] {
        &self.panels
    }
    pub fn session(&self) -> &S {
        &self.session
    }
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    /// Static panels only need a fresh snapshot following an edit.
    pub fn set_continuous(&mut self, enabled: bool) {
        self.continuous = enabled;
    }
    pub fn continuous(&self) -> bool {
        self.continuous
    }
    pub fn pause(&mut self, pause: bool) {
        self.paused = pause;
        self.last = None;
    }
    pub fn route<'a>(&self, address: &'a str) -> Option<&'a str> {
        let (id, local) = address.split_once(':')?;
        (id.parse::<u64>().ok()? == self.id).then_some(local)
    }
    pub fn dispatch(&mut self, event: S::Event) -> Result<(), String> {
        self.session.dispatch(event)?;
        self.dirty = true;
        Ok(())
    }
    pub fn export(&self) -> Option<S::Export> {
        self.exportable.then(|| self.session.export())
    }
    /// Call only while visible. Multiple layout passes must never advance twice.
    /// After a hidden frame resume at the current playhead, without catch-up.
    pub fn present(&mut self, frame: u64, now: f64) -> Result<bool, String> {
        if self.seen == Some(frame) {
            return Ok(false);
        }
        if self.seen.and_then(|f| f.checked_add(1)) != Some(frame) {
            self.last = None
        }
        self.seen = Some(frame);
        let elapsed = self.last.map(|t| (now - t).clamp(0., 0.25)).unwrap_or(0.);
        if !self.dirty && (self.paused || !self.continuous || elapsed < self.interval) {
            self.last.get_or_insert(now);
            return Ok(false);
        }
        self.last = Some(now);
        self.dirty = false;
        self.session.advance(if self.paused || !self.continuous {
            0.
        } else {
            elapsed
        })?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Counter(f64);
    impl Session for Counter {
        type Event = f64;
        type Export = f64;
        fn dispatch(&mut self, n: f64) -> Result<(), String> {
            self.0 = n;
            Ok(())
        }
        fn advance(&mut self, dt: f64) -> Result<(), String> {
            self.0 += dt;
            Ok(())
        }
        fn export(&self) -> f64 {
            self.0
        }
    }
    #[test]
    fn scopes_clocks_and_export_are_local() {
        let mut a = Workspace::new(7, Counter::default(), vec!["graph", "meter"], 30);
        let b = Workspace::new(8, Counter::default(), vec!["meter"], 10).allow_export();
        assert_eq!(a.route("7:gain"), Some("gain"));
        assert_eq!(b.route("7:gain"), None);
        assert_eq!(a.export(), None);
        assert!(a.present(1, 0.).unwrap());
        assert!(!a.present(1, 0.2).unwrap());
        assert!(!a.present(2, 0.01).unwrap());
        assert!(a.present(3, 0.04).unwrap());
        assert!(!a.present(20, 5.).unwrap());
        assert_eq!(a.session().0, 0.04);
        a.pause(true);
        a.dispatch(2.).unwrap();
        assert!(a.present(21, 6.).unwrap());
        assert!(!a.present(22, 7.).unwrap());
        assert_eq!(a.session().0, 2.);
        assert_eq!(b.export(), Some(0.));
    }
}
