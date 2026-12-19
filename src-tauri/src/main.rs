#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke" || a == "smoke") {
        attach_parent_console();
        let line = likhon_core::smoke_line(env!("CARGO_PKG_VERSION"), std::env::consts::OS);
        // CI on Windows captures stdout through a pipe that can close
        // before we write. println! panics on a broken pipe, so write
        // by hand and ignore every print error. Smoke must exit 0.
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
        // Reliable channel for CI: --smoke-file <path>,
        // --smoke-file=<path>, or LIKHON_SMOKE_FILE. Errors ignored,
        // the exit code stays 0 either way.
        if let Some(path) = smoke_file(&args) {
            let _ = std::fs::write(path, format!("{line}\n"));
        }
        std::process::exit(0);
    }
    likhon_lib::run()
}

fn smoke_file(args: &[String]) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--smoke-file" {
            if let Some(path) = iter.next() {
                return Some(path.clone());
            }
        } else if let Some(path) = arg.strip_prefix("--smoke-file=") {
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    std::env::var("LIKHON_SMOKE_FILE")
        .ok()
        .filter(|path| !path.is_empty())
}

/// Release builds on Windows use the windows subsystem, so stdout has no
/// console until we attach to the parent one. Smoke checks in CI read it.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    // ATTACH_PARENT_PROCESS is u32::MAX.
    unsafe {
        AttachConsole(u32::MAX);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}
