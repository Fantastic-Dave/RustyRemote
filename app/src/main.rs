// The desktop program. On a phone the app starts in android.rs instead.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(not(target_os = "android"))]
fn main() { rustyremote::desktop::main() }
#[cfg(target_os = "android")]
fn main() {}
