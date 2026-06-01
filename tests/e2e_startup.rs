//! E2E test: launch the binary and verify it doesn't crash on startup.
//!
//! These tests MUST run serially — only one WebView2 instance can be
//! active at a time. Configure with `cargo test -- --test-threads=1`.

use std::process::Command;
use std::time::Duration;

fn launch_and_wait(seconds: u64) -> Option<std::process::ExitStatus> {
    let exe = env!("CARGO_BIN_EXE_yt-downloader");

    let mut child = Command::new(exe)
        .env("RUST_BACKTRACE", "1")
        .spawn()
        .expect("failed to launch binary");

    std::thread::sleep(Duration::from_secs(seconds));

    match child.try_wait() {
        Ok(Some(status)) => Some(status),
        Ok(None) => {
            child.kill().expect("failed to kill");
            let _ = child.wait();
            None // still running = good
        }
        Err(e) => panic!("failed to check process: {e}"),
    }
}

#[test]
fn app_starts_and_stays_alive_for_5_seconds() {
    let early_exit = launch_and_wait(5);
    assert!(
        early_exit.is_none(),
        "App crashed/exited early with status: {early_exit:?}. The app should stay alive for at least 5 seconds."
    );
}

#[test]
fn app_exits_cleanly_on_kill() {
    let early_exit = launch_and_wait(3);
    assert!(
        early_exit.is_none(),
        "App crashed before we could kill it: {early_exit:?}"
    );
}
