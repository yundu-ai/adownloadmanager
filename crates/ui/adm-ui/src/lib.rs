//! Shared Ironside Cross-Platform UI Library for ADM
//! (macOS, Windows, Linux, iOS, Android, and HarmonyOS NEXT).

pub mod components;
pub mod format;
pub mod segments;
pub mod state;
pub mod transport;

#[cfg(test)]
mod tests;

/// Embedded Tailwind CSS v4 bundle retained for HarmonyOS NEXT ArkWeb host shells (`adm-ohos`).
pub const TAILWIND_CSS: &str = include_str!("../assets/tailwind.css");

/// Return the embedded Tailwind CSS stylesheet for HarmonyOS ArkWeb host shells.
pub fn workbench_styles() -> String {
    TAILWIND_CSS.to_string()
}

/// Legacy alias returning the unified Tailwind CSS stylesheet for HarmonyOS ArkWeb host shells.
pub fn workbench_bundle_css() -> String {
    TAILWIND_CSS.to_string()
}

pub use components::{
    MobileShellRoot, ProbeCommandBar, SegmentStripPanel, TaskQueueColumn, TraceTerminalCard,
    WorkbenchPanel,
};
pub use state::{MobileTab, WorkbenchAppState};
pub use transport::{AdmTransport, NoopTransport, TransportHandle};
