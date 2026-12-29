//! Run this test executable as its own controlled llama-server fixture on every OS.
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use llamabay_core::binary::{probe_binary, probe_binary_with_options, resolve_executable};
use llamabay_core::catalog::Catalog;
use llamabay_core::runner::{LaunchRequest, LlamaServerRunner};
use llamabay_core::state::AppState;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help") => {
            if std::env::current_exe()
                .unwrap()
                .with_extension("slow")
                .exists()
            {
                std::thread::sleep(Duration::from_secs(15));
            }
            print!("{}", include_str!("fixtures/llama_server_help_b13499.txt"));
        }
        Some("--version") => println!("version: 123 (test)"),
        Some("serve") => {
            assert_eq!(fs::read_to_string(&args[1]).unwrap(), "模型");
            let mut child = Command::new(std::env::current_exe().unwrap())
                .arg("listen")
                .spawn()
                .unwrap();
            child.wait().unwrap();
        }
        Some("listen") => {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            println!("listening {}", listener.local_addr().unwrap());
            std::thread::sleep(Duration::from_secs(30));
        }
        _ => test_native_process(),
    }
}

fn test_native_process() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("本地 server (test)");
    fs::create_dir(&root).unwrap();
    let exe = root.join(format!("llama-server{}", std::env::consts::EXE_SUFFIX));
    fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let program = exe.to_str().unwrap();
    assert_eq!(resolve_executable(program).as_deref(), Some(exe.as_path()));
    let (_, help) = probe_binary(&exe, Some("none")).unwrap();
    let catalog = Catalog::from_help(&help);
    let slow = exe.with_extension("slow");
    fs::write(&slow, "").unwrap();
    let err = probe_binary_with_options(&exe, Some("none"), Duration::from_millis(200), None)
        .unwrap_err();
    assert!(err.is_timeout);
    fs::remove_file(slow).unwrap();

    let model = root.join("模型 & sample.gguf");
    fs::write(&model, "模型").unwrap();
    let mut state = AppState::default();
    state.launcher.executable = program.into();
    state.save_to_dir(&root, &catalog).unwrap();
    state.recent_models.push(model.display().to_string());
    state.save_to_dir(&root, &catalog).unwrap();
    assert_eq!(AppState::load_from_dir(&root).unwrap(), state);

    let mut runner = LlamaServerRunner::new();
    let missing = root.join("missing").display().to_string();
    assert!(runner.start(LaunchRequest::new(vec![missing])).is_err());
    assert!(!runner.is_active());
    for drop_runner in [false, true] {
        let address = launch(&mut runner, program, &model);
        if drop_runner {
            drop(runner);
            wait_for_release(&address);
            break;
        }
        runner.stop();
        wait_for_release(&address);
        runner.clear_logs();
    }
}

fn launch(runner: &mut LlamaServerRunner, program: &str, model: &Path) -> String {
    let args = vec![program.into(), "serve".into(), model.display().to_string()];
    runner.start(LaunchRequest::new(args)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let logs = runner.logs_snapshot();
        if let Some(addr) = logs.iter().find_map(|line| line.strip_prefix("listening ")) {
            assert!(TcpListener::bind(addr).is_err());
            return addr.into();
        }
        assert!(Instant::now() < deadline, "{logs:?}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn wait_for_release(address: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpListener::bind(address).is_err() {
        assert!(Instant::now() < deadline, "child still holds {address}");
        std::thread::sleep(Duration::from_millis(25));
    }
}
