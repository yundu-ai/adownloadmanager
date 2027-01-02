//! Real OS multi-window subsystem built on Ironside's `WinitHost` + `MultiWindowContext`.

pub mod complete;
pub mod drop_target;
pub mod manager;
pub mod offer;
pub mod progress;

#[cfg(test)]
mod tests;

pub use manager::{WindowManager, build_child_window_config};
