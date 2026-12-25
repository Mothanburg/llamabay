use std::time::{Duration, Instant};

use llamabay_core::runner::{LaunchRequest, LlamaServerRunner, ServerState, strip_ansi};

#[test]
fn strips_ansi_color_codes() {
    assert_eq!(strip_ansi("\x1b[32mhello\x1b[0m world"), "hello world");
    assert_eq!(strip_ansi("\x1b[1;31mERR\x1b[0m: boom"), "ERR: boom");
}

#[test]
fn spawns_streams_logs_and_stops_cleanly() {
    let mut runner = LlamaServerRunner::new();

    #[cfg(unix)]
    let argv = vec![
        "sh".to_string(),
        "-c".to_string(),
        "printf '\\033[32mready-line\\033[0m\\n'; sleep 30".to_string(),
    ];
    #[cfg(windows)]
    let argv = vec![
        "cmd".to_string(),
        "/C".to_string(),
        "echo ready-line&& ping -n 30 127.0.0.1 >nul".to_string(),
    ];

    let pid = runner.start(LaunchRequest::new(argv)).expect("spawn dummy");
    assert!(pid > 0);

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

    runner.stop_with_timeout(Duration::from_secs(2));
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
