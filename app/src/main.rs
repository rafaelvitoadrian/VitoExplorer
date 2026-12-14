#[cfg(not(windows))]
fn main() {
    eprintln!("VitoExplorer VE requires Windows with MSMQ.");
}

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
fn main() -> eframe::Result<()> {
    desktop::run()
}
