//! Framework-agnostic desktop domain state, i18n, preferences, IPC client, tray, clipboard
//! monitor, updater, and view helpers powering the Ironside desktop client.

pub mod bootstrap;
pub mod clipboard_monitor;
pub mod format;
pub mod headers;
pub mod helpers;
pub mod i18n;
pub mod ipc_client;
pub mod native_ops;
pub mod prefs;
pub mod sound_player;
pub mod state;
pub mod tray;
pub mod updater;
pub mod window_types;

#[cfg(test)]
mod clipboard_monitor_tests;
#[cfg(test)]
mod ipc_client_tests;
#[cfg(test)]
mod native_ops_tests;
#[cfg(test)]
mod prefs_tests;
#[cfg(test)]
mod sound_player_tests;
#[cfg(test)]
mod updater_tests;
