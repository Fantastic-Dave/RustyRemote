//! Rusty Remote without a face: talks to qBittorrent and Transmission, and keeps the settings.
pub mod catalogue;
pub mod client;
pub mod config;
pub mod fmt;
pub mod http;
pub mod metainfo;
pub mod model;
pub mod prefs;
pub mod qbit;
pub mod trans;
pub mod update;
pub use client::Client;
pub use model::*;
