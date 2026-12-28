#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(not(windows))]
fn main() {
    eprintln!("VitoExplorer VE requires Windows with MSMQ.");
}

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod host;
#[cfg(windows)]
fn main() -> eframe::Result<()> {
    use windows::{
        Win32::{
            System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            UI::WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW},
        },
        core::w,
    };

    if std::env::args_os().any(|a| a == "--lab-check") {
        let results = msmq_core::scenarios::run_all();
        let ok = !results.is_empty() && results.iter().all(|line| line.starts_with("PASS"));
        println!("{}", results.join("\n"));
        std::process::exit(if ok { 0 } else { 1 });
    }
    if std::env::args_os().any(|arg| arg == "--remote-lab") {
        desktop::enable_lab();
        return desktop::run();
    }

    // Load the Windows component from System32 and keep it loaded so the
    // delay-load helper resolves the same module during normal operation.
    let runtime = unsafe { LoadLibraryExW(w!("mqrt.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let check_only = std::env::args_os().any(|arg| arg == "--check-msmq");
    if std::env::args_os().any(|a| a == "--private-admin-stdio") {
        std::process::exit(if runtime.is_ok() { host::serve() } else { 2 });
    }
    if runtime.is_err() {
        if !check_only {
            let choice = unsafe {
                MessageBoxW(
                    None,
                    w!(
                        "MSMQ is unavailable. Open Remote Queue Lab with two simulated servers instead?\n\nNo live queues will be accessed. Enable Microsoft Message Queue Server in Windows Features for live connections."
                    ),
                    w!("VitoExplorer VE"),
                    MB_YESNO | MB_ICONQUESTION,
                )
            };
            if choice == IDYES {
                desktop::enable_lab();
                return desktop::run();
            }
        }
        std::process::exit(2);
    }
    if check_only {
        return Ok(());
    }
    desktop::run()
}
