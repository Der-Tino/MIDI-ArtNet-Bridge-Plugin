//! Background threads that are not owned by a plugin instance (Art-Net monitor, node search,
//! update check). When the last plugin instance goes away the host may unload the plugin
//! library – a thread still running code from it would crash the host. So every such thread
//! is registered here and joined in `shutdown()` before that happens.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

static HANDLES: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());
static STOP: AtomicBool = AtomicBool::new(false);
static INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Start a registered background thread. Returns false if it could not be started.
pub fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    let Ok(mut hs) = HANDLES.lock() else { return false };
    hs.retain(|h| !h.is_finished());
    match thread::Builder::new().name(name.into()).spawn(f) {
        Ok(h) => {
            hs.push(h);
            true
        }
        Err(_) => false,
    }
}

/// Long-running loops check this and return
pub fn stopping() -> bool {
    STOP.load(SeqCst)
}

/// Sleep in small steps so that a shutdown is not held up
pub fn sleep(d: std::time::Duration) {
    let end = std::time::Instant::now() + d;
    while std::time::Instant::now() < end && !stopping() {
        thread::sleep(std::time::Duration::from_millis(20));
    }
}

pub fn instance_created() {
    INSTANCES.fetch_add(1, SeqCst);
}

/// Called when a plugin instance is dropped; the last one stops and joins all threads
pub fn instance_dropped() {
    if INSTANCES.fetch_sub(1, SeqCst) == 1 {
        shutdown();
    }
}

fn shutdown() {
    STOP.store(true, SeqCst);
    let handles: Vec<JoinHandle<()>> = HANDLES.lock().map(|mut h| h.drain(..).collect()).unwrap_or_default();
    for h in handles {
        let _ = h.join();
    }
    STOP.store(false, SeqCst);
}
