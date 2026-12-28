//! Zero-Tokio helper for offloading blocking OS/IO operations to a dedicated OS thread
//! while resuming GPUI tasks strictly through GPUI's own [`BackgroundExecutor`] timer so
//! both production desktops and GPUI's deterministic `TestScheduler` stay happy and responsive.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use gpui_kit::BackgroundExecutor;

/// Run a blocking closure on a dedicated OS thread and await its result using GPUI's scheduler.
pub async fn spawn_blocking_thread<T: Send + 'static>(
    executor: &BackgroundExecutor,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .spawn(move || {
            let _ = tx.send(work());
        })
        .map_err(|e| e.to_string())?;
    receive(executor, rx).await
}

pub async fn receive<T>(executor: &BackgroundExecutor, rx: mpsc::Receiver<T>) -> Result<T, String> {
    loop {
        match rx.try_recv() {
            Ok(value) => return Ok(value),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err("Background operation failed".into());
            }
            Err(mpsc::TryRecvError::Empty) => executor.timer(Duration::from_millis(15)).await,
        }
    }
}
