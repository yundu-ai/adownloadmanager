/// Embedded CSS stylesheets bundled cleanly into the Dioxus Desktop WebView shell.
pub const THEME_CSS: &str = include_str!("../assets/theme.css");
pub const LAYOUT_CSS: &str = include_str!("../assets/layout.css");
pub const VIEWS_CSS: &str = include_str!("../assets/views.css");
pub const TASKS_CSS: &str = include_str!("../assets/tasks.css");
pub const INSPECTOR_CSS: &str = include_str!("../assets/inspector.css");
pub const DIALOGS_CSS: &str = include_str!("../assets/dialogs.css");
pub const SCHEDULER_CSS: &str = include_str!("../assets/scheduler.css");
pub const GRABBER_CSS: &str = include_str!("../assets/grabber.css");
pub const SETTINGS_CSS: &str = include_str!("../assets/settings.css");
pub const PLUGINS_CSS: &str = include_str!("../assets/plugins.css");
pub const UPDATER_CSS: &str = include_str!("../assets/updater.css");
pub const CREATOR_CSS: &str = include_str!("../assets/creator.css");

pub const SHELL_STYLES: &[&str] = &[
    THEME_CSS,
    LAYOUT_CSS,
    VIEWS_CSS,
    TASKS_CSS,
    INSPECTOR_CSS,
    DIALOGS_CSS,
    SCHEDULER_CSS,
    GRABBER_CSS,
    SETTINGS_CSS,
    PLUGINS_CSS,
    UPDATER_CSS,
    CREATOR_CSS,
    adm_ui::WORKBENCH_CSS,
    adm_ui::TELEMETRY_CSS,
    adm_ui::MOBILE_CSS,
];
