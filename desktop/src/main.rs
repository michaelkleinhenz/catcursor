#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "macos"))]
mod log;
#[cfg(any(windows, target_os = "macos"))]
mod menu;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    platform::run();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("This app is for Windows and macOS. On GNOME, use the extension in the repository's root.");
    std::process::exit(1);
}
