pub mod app;
pub mod bootstrap;
pub mod clipboard_monitor;
pub mod components;
pub mod format;
pub mod headers;
pub mod i18n;
pub mod icons;
pub mod ipc_client;
pub mod ipc_handle;
pub mod native_ops;
pub mod prefs;
pub mod sound_player;
pub mod state;
pub mod styles;
pub mod tray;
pub mod updater;
pub mod window_ops;
pub mod windows;

#[cfg(test)]
mod app_tests;

#[cfg(test)]
mod prefs_tests;

#[cfg(test)]
mod updater_tests;

#[cfg(test)]
mod native_ops_tests;

#[cfg(test)]
mod sound_player_tests;

#[cfg(test)]
mod clipboard_monitor_tests;

#[cfg(test)]
mod property_tests;
