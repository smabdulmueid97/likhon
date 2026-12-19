#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke" || a == "smoke") {
        attach_parent_console();
        println!(
            "{}",
            likhon_core::smoke_line(env!("CARGO_PKG_VERSION"), std::env::consts::OS)
        );
        std::process::exit(0);
    }
    likhon_lib::run()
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
