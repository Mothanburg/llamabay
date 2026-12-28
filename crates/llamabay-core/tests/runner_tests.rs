use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use llamabay_core::runner::{
    LaunchRequest, LlamaServerRunner, LogRingBuffer, MAX_LOG_LINES, RunnerEvent, ServerState,
    strip_ansi,
};

#[test]
fn strips_ansi_color_codes() {
    assert_eq!(strip_ansi("\x1b[32mhello\x1b[0m world"), "hello world");
    assert_eq!(strip_ansi("\x1b[1;31mERR\x1b[0m: boom"), "ERR: boom");
}

fn dummy_sleep_argv() -> Vec<String> {
    #[cfg(unix)]
    {
        vec![
            "sh".to_string(),
            "-c".to_string(),
            "printf '\\033[32mready-line\\033[0m\\n'; sleep 30".to_string(),
        ]
    }
    #[cfg(windows)]
    {
        vec![
            "cmd".to_string(),
            "/C".to_string(),
            "echo ready-line&& ping -n 30 127.0.0.1 >nul".to_string(),
        ]
    }
}

#[test]
fn spawns_streams_logs_and_stops_cleanly() {
    let mut runner = LlamaServerRunner::new();

    let pid = runner
        .start(LaunchRequest::new(dummy_sleep_argv()))
        .expect("spawn dummy");
    assert!(pid > 0);
    assert_eq!(runner.current_run_id(), 1);

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut saw_line = false;
    while Instant::now() < deadline {
        let _ = runner.drain_events();
        if runner
            .logs_snapshot()
            .iter()
            .any(|l| l.trim() == "ready-line")
        {
            saw_line = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(
        saw_line,
        "expected ready-line in logs: {:?}",
        runner.logs_snapshot()
    );

    // Non-blocking begin_stop transitions Stopping -> Stopped
    let handle = runner
        .begin_stop(Duration::from_secs(2))
        .expect("stop handle");
    assert_eq!(runner.state(), ServerState::Stopping);
    handle.join().expect("join stop");
    assert_eq!(runner.state(), ServerState::Stopped);
    assert!(!runner.is_active());

    // Confirm PID is no longer alive on Unix
    #[cfg(unix)]
    {
        std::thread::sleep(Duration::from_millis(50));
        let alive = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
        assert!(!alive, "child pid {pid} should be terminated");
    }
}

#[test]
fn rapid_restart_isolates_events_by_run_id() {
    let mut runner = LlamaServerRunner::new();

    let pid1 = runner
        .start(LaunchRequest::new(dummy_sleep_argv()))
        .expect("start run 1");
    assert_eq!(runner.current_run_id(), 1);
    assert!(pid1 > 0);

    // Stop run 1 and immediately start run 2
    runner.stop_with_timeout(Duration::from_secs(2));
    let pid2 = runner
        .start(LaunchRequest::new(dummy_sleep_argv()))
        .expect("start run 2");
    assert_eq!(runner.current_run_id(), 2);
    assert!(pid2 > 0);
    assert!(runner.is_active());

    std::thread::sleep(Duration::from_millis(120));
    let events = runner.drain_events();
    // Every returned event must belong to run_id 2; stale run 1 events must be dropped.
    assert!(events.iter().all(|e| e.run_id() == 2));
    assert!(runner.is_active());

    runner.stop_with_timeout(Duration::from_secs(2));
    assert_eq!(runner.state(), ServerState::Stopped);
}

#[test]
fn health_timeout_marks_unhealthy_instead_of_ready() {
    // Bind a tiny local server that always responds 503 Service Unavailable (model loading).
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();

    let stop_srv = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_srv_bg = stop_srv.clone();
    let srv_thread = std::thread::spawn(move || {
        while !stop_srv_bg.load(std::sync::atomic::Ordering::SeqCst) {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
                let _ = stream
                    .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n");
            } else {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    });

    let mut runner = LlamaServerRunner::new();
    let mut req = LaunchRequest::new(dummy_sleep_argv());
    req.health_url = Some(format!("http://127.0.0.1:{port}/health"));
    req.web_url = Some(format!("http://127.0.0.1:{port}"));
    req.health_timeout = Duration::from_millis(450);

    runner.start(req).expect("start server");

    let mut saw_loading = false;
    let mut saw_unhealthy = false;
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        for ev in runner.drain_events() {
            match ev {
                RunnerEvent::StateChanged {
                    state: ServerState::Loading,
                    ..
                } => saw_loading = true,
                RunnerEvent::StateChanged {
                    state: ServerState::Unhealthy(_),
                    ..
                }
                | RunnerEvent::HealthTimeout { .. } => saw_unhealthy = true,
                RunnerEvent::StateChanged {
                    state: ServerState::Ready,
                    ..
                } => panic!("health timeout must never mark server Ready"),
                _ => {}
            }
        }
        if saw_unhealthy {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }

    assert!(
        saw_loading,
        "expected HTTP 503 to transition into Loading state"
    );
    assert!(
        saw_unhealthy,
        "expected health timeout to transition into Unhealthy"
    );
    assert!(matches!(runner.state(), ServerState::Unhealthy(_)));
    assert!(runner.is_active());

    runner.stop_with_timeout(Duration::from_secs(2));
    stop_srv.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = srv_thread.join();
}

#[test]
fn log_ring_buffer_bounds_memory_under_high_frequency_burst() {
    let mut ring = LogRingBuffer::default();
    for i in 0..(MAX_LOG_LINES + 1_500) {
        ring.push(format!("line-{i}"));
    }
    assert_eq!(ring.len(), MAX_LOG_LINES);
    assert_eq!(ring.version(), (MAX_LOG_LINES + 1_500) as u64);
    let (ver, snap) = ring.snapshot();
    assert_eq!(ver, ring.version());
    assert_eq!(snap.len(), MAX_LOG_LINES);
    assert_eq!(snap.first().map(String::as_str), Some("line-1500"));
    assert_eq!(snap.last().map(String::as_str), Some("line-6499"));
}

#[test]
fn authenticated_health_retries_use_snapshot_and_refuse_redirects() {
    use llamabay_core::{catalog::Catalog, plan::LaunchPlan, validator::ValidateOptions};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let sink = TcpListener::bind("127.0.0.1:0").unwrap();
    sink.set_nonblocking(true).unwrap();
    let target = sink.local_addr().unwrap();
    let worker = std::thread::spawn(move || {
        for response in [
            "401 Unauthorized".to_string(),
            format!("302 Found\r\nLocation: http://{target}/other"),
            "200 OK".to_string(),
        ] {
            let (mut conn, _) = listener.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") && request.len() < 8192 {
                let mut b = [0];
                conn.read_exact(&mut b).unwrap();
                request.push(b[0]);
            }
            let request = String::from_utf8(request).unwrap().to_lowercase();
            assert!(request.starts_with("get /local/health "));
            assert!(request.contains("authorization: bearer test-key"));
            write!(
                conn,
                "HTTP/1.1 {response}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
            )
            .unwrap();
        }
    });
    let catalog = Catalog::from_help(include_str!("fixtures/llama_server_help_b13499.txt"));
    let plan = LaunchPlan::build(
        None,
        "llama",
        None,
        "",
        &catalog,
        &catalog.default_values(),
        &format!("--api-prefix /local --port {port} --api-key test-key"),
        ValidateOptions {
            check_port: false,
            check_paths: false,
        },
    );
    let mut req = plan.to_launch_request();
    req.argv = dummy_sleep_argv();
    let (mut runner, result) = LlamaServerRunner::new()
        .start_background(req)
        .recv_timeout(Duration::from_secs(3))
        .unwrap();
    result.unwrap();
    for attempt in 0..3 {
        if attempt > 0 {
            assert!(runner.retry_health_check());
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while !runner.state().can_open_webui() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if attempt < 2 {
            assert!(
                matches!(runner.state(), ServerState::Unhealthy(_)),
                "{:?}",
                runner.state()
            );
        } else {
            assert_eq!(runner.state(), ServerState::Ready);
        }
    }
    worker.join().unwrap();
    assert!(sink.accept().is_err());
    assert!(!runner.logs_snapshot().join("").contains("test-key"));
    runner.stop();
}
