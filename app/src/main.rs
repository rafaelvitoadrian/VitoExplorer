#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(not(windows))]
fn main() {
    eprintln!("VitoExplorer VE requires Windows with MSMQ.");
}

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
fn main() -> eframe::Result<()> {
    use windows::{
        Win32::{
            System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
        },
        core::w,
    };

    if desktop::lab_mode() {
        return desktop::run();
    }

    // Load the Windows component from System32 and keep it loaded so the
    // delay-load helper resolves the same module during normal operation.
    let runtime = unsafe { LoadLibraryExW(w!("mqrt.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let check_only = std::env::args_os().any(|arg| arg == "--check-msmq");
    if runtime.is_err() {
        if !check_only {
            unsafe {
                MessageBoxW(
                    None,
                    w!(
                        "Microsoft Message Queuing (MSMQ) is unavailable. Enable Microsoft Message Queue Server in Windows Features, then run VitoExplorer.exe again."
                    ),
                    w!("VitoExplorer VE"),
                    MB_ICONERROR,
                );
            }
        }
        std::process::exit(2);
    }
    if check_only {
        return Ok(());
    }
    desktop::run()
}
