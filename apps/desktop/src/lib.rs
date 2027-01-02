//! `adm-desktop`: ADM desktop client built on the Ironside GPU UI framework.

pub use adm_desktop_core::{bootstrap, i18n, ipc_client, prefs, state, updater};

pub mod app;
pub mod context;
pub mod host;
pub mod icons;
pub mod ipc;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod windows;
