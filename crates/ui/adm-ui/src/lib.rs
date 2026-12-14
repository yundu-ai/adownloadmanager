//! Shared Dioxus 0.7 Cross-Platform UI Library for ADM
//! (macOS, Windows, Linux, iOS, Android, and HarmonyOS NEXT).

pub mod components;
pub mod format;
pub mod segments;
pub mod state;
pub mod transport;

#[cfg(test)]
mod tests;

/// Embedded official website Forest & Pale-Lime OKLCH design tokens.
pub const TOKENS_CSS: &str = include_str!("../assets/tokens.css");
/// Embedded Workbench layout, chrome & queue stylesheet.
pub const WORKBENCH_CSS: &str = include_str!("../assets/workbench.css");
/// Embedded Probe bar, 36px segment strip, worker cards & trace terminal stylesheet.
pub const TELEMETRY_CSS: &str = include_str!("../assets/telemetry.css");
/// Embedded Mobile Shell & responsive Master-Detail stylesheet.
pub const MOBILE_CSS: &str = include_str!("../assets/mobile.css");

/// Concatenate all Workbench stylesheets (excluding tokens) for host shells.
pub fn workbench_bundle_css() -> String {
    format!("{WORKBENCH_CSS}\n{TELEMETRY_CSS}\n{MOBILE_CSS}")
}

pub use components::{
    MobileShellRoot, ProbeCommandBar, SegmentStripPanel, TaskQueueColumn, TraceTerminalCard,
    WorkbenchPanel,
};
pub use state::{MobileTab, WorkbenchAppState};
pub use transport::{AdmTransport, NoopTransport, TransportHandle};
