//! Zero-Tokio helper for offloading blocking OS/IO operations to a dedicated OS thread
//! while resuming GPUI tasks strictly through GPUI's own [`BackgroundExecutor`] timer so
//! both production desktops and GPUI's deterministic `TestScheduler` stay happy and responsive.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gpui_kit::BackgroundExecutor;

/// Run a blocking closure on a dedicated OS thread and await its result using GPUI's scheduler.
pub async fn spawn_blocking_thread<T: Send + 'static>(
    executor: &BackgroundExecutor,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let slot: Arc<Mutex<Option<T>>> = Arc::new(Mutex::new(None));
    let slot_bg = slot.clone();
    thread::spawn(move || {
        let value = work();
        let mut guard = slot_bg.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(value);
    });

    loop {
        if let Some(val) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            return val;
        }
        executor.timer(Duration::from_millis(15)).await;
    }
}
