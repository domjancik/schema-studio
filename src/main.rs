fn main() {
    #[cfg(feature = "dev-reload")]
    if atelier::dev_reload::engine_main() {
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--headless") {
        atelier::headless();
        return;
    }
    if std::env::var_os("ATELIER_CAPTURE").is_none() && std::env::var_os("trial").is_none() {
        if let Ok(path) = std::env::current_exe() {
            if let Some(dir) = path.parent() {
                let _ = std::env::set_current_dir(dir);
            }
        }
    }
    pollster::block_on(atelier::start())
}
