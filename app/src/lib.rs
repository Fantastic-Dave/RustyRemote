slint::include_modules!();
pub mod list;
pub mod menu;
pub mod pages;
pub mod server;
pub mod torrent;
pub mod ui;
#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub use android as platform;
#[cfg(not(target_os = "android"))]
pub mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop as platform;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
