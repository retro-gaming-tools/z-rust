//! Crashes a real child process as the launcher could, and reads what it left
//! in recomp.log (user, 2026-11-22).

use std::process::Command;

const KIND: &str = "RECOMP_TEST_CRASH";

/// Not a test of its own: the child that crashes, when a test below asks.
#[test]
fn crashing_child() {
    let Ok(kind) = std::env::var(KIND) else { return };
    super::report_crashes("Test");
    crate::runlog::start("Test", "1.2", || None);
    crate::host::launcher::note("picked /some/disc.cue");
    if kind == "panic" {
        panic!("the launcher broke");
    }
    #[cfg(target_os = "linux")]
    if kind == "null" {
        // The game writes through a NULL pointer.
        let memory = crate::sys::reserve_memory();
        crate::sys::protect_null_page(memory);
        unsafe { memory.add(0x10).write_volatile(1) };
    }
    std::process::abort();
}

fn log_after(kind: &str) -> String {
    let folder = std::env::temp_dir().join(format!("recomp-crash-test-{}-{kind}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "loader::crash_tests::crashing_child", "--test-threads=1"])
        .current_dir(&folder)
        .env(KIND, kind)
        .env("RECOMP_HEADLESS", "1")
        // Where an AppImage is, which is where its log goes.
        .env("APPIMAGE", folder.join("game.AppImage"))
        .output()
        .unwrap()
        .status;
    assert!(!status.success());
    // The child is this same test program, so its log has this program's name.
    let log = std::fs::read_to_string(folder.join(crate::runlog::file_name())).unwrap();
    let _ = std::fs::remove_dir_all(&folder);
    log
}

#[test]
fn a_launcher_panic_is_logged_with_its_steps() {
    let log = log_after("panic");
    for wanted in ["Test 1.2, on ", "launcher: picked /some/disc.cue", "the launcher broke", "crash_tests.rs", "backtrace:"] {
        assert!(log.contains(wanted), "{wanted} isn't in:\n{log}");
    }
}

/// The player sends this file, so the crash report has to be in it, not only on the console.
#[cfg(target_os = "linux")]
#[test]
fn a_write_through_null_leaves_its_report_in_the_log() {
    let log = log_after("null");
    for wanted in ["launcher: picked /some/disc.cue", "the runtime crashed: bad memory access", "guest address 0x0000000000000010", "NULL pointer", "in thread "] {
        assert!(log.contains(wanted), "{wanted} isn't in:\n{log}");
    }
}

#[test]
fn a_crash_without_a_panic_still_leaves_the_steps() {
    let log = log_after("abort");
    assert!(log.contains("launcher: picked /some/disc.cue"), "{log}");
}
