//! Centralized application metadata so renaming before public release requires minimal edits.

pub const APP_NAME: &str = "CircuitBench";
pub const APP_DATA_DIR_NAME: &str = "CircuitBench";
pub const APP_DESCRIPTION_EN: &str = "CircuitBench - Offline Electronics Design Companion";
pub const APP_WINDOW_TITLE: &str = "CircuitBench — Offline Electronics Design Companion";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(feature = "offline")]
pub const IS_OFFLINE_BUILD: bool = true;

#[cfg(not(feature = "offline"))]
pub const IS_OFFLINE_BUILD: bool = false;
