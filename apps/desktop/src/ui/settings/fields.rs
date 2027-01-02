//! Persistent `Signal<TextEditor>` buffers owned by `SettingsCenter` so text inputs across all
//! 12 settings tabs retain cursor position, IME state, and raw comma-separated editing across
//! reactive rebuilds.

use adm_ipc::AppSettings;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;

#[derive(Clone)]
pub struct SettingsTextFields {
    pub accent_color: Signal<TextEditor>,
    pub download_dir: Signal<TextEditor>,
    pub temp_download_dir: Signal<TextEditor>,
    pub default_user_agent: Signal<TextEditor>,
    pub post_process_command: Signal<TextEditor>,
    pub capture_extensions: Signal<TextEditor>,
    pub excluded_domains: Signal<TextEditor>,
    pub subtitle_langs: Signal<TextEditor>,
    pub proxy_pac_url: Signal<TextEditor>,
    pub proxy_host: Signal<TextEditor>,
    pub proxy_port: Signal<TextEditor>,
    pub proxy_bypass_list: Signal<TextEditor>,
}

impl SettingsTextFields {
    pub fn from_settings(s: &AppSettings) -> Self {
        Self {
            accent_color: Signal::new(TextEditor::with_text(s.ui_preferences.accent_color.clone())),
            download_dir: Signal::new(TextEditor::with_text(s.download_dir.clone())),
            temp_download_dir: Signal::new(TextEditor::with_text(s.temp_download_dir.clone())),
            default_user_agent: Signal::new(TextEditor::with_text(s.default_user_agent.clone())),
            post_process_command: Signal::new(TextEditor::with_text(
                s.post_process_command.clone(),
            )),
            capture_extensions: Signal::new(TextEditor::with_text(s.capture_extensions.join(", "))),
            excluded_domains: Signal::new(TextEditor::with_text(s.excluded_domains.join(", "))),
            subtitle_langs: Signal::new(TextEditor::with_text(
                s.subtitle_preferences
                    .preferred_translate_languages
                    .join(", "),
            )),
            proxy_pac_url: Signal::new(TextEditor::with_text(s.proxy_pac_url.clone())),
            proxy_host: Signal::new(TextEditor::with_text(s.proxy_host.clone())),
            proxy_port: Signal::new(TextEditor::with_text(s.proxy_port.clone())),
            proxy_bypass_list: Signal::new(TextEditor::with_text(s.proxy_bypass_list.join(", "))),
        }
    }

    /// Resets all text buffers to match `s` (invoked only on Reset or clean external snapshot sync).
    pub fn sync_from(&self, s: &AppSettings) {
        self.accent_color
            .set(TextEditor::with_text(s.ui_preferences.accent_color.clone()));
        self.download_dir
            .set(TextEditor::with_text(s.download_dir.clone()));
        self.temp_download_dir
            .set(TextEditor::with_text(s.temp_download_dir.clone()));
        self.default_user_agent
            .set(TextEditor::with_text(s.default_user_agent.clone()));
        self.post_process_command
            .set(TextEditor::with_text(s.post_process_command.clone()));
        self.capture_extensions
            .set(TextEditor::with_text(s.capture_extensions.join(", ")));
        self.excluded_domains
            .set(TextEditor::with_text(s.excluded_domains.join(", ")));
        self.subtitle_langs.set(TextEditor::with_text(
            s.subtitle_preferences
                .preferred_translate_languages
                .join(", "),
        ));
        self.proxy_pac_url
            .set(TextEditor::with_text(s.proxy_pac_url.clone()));
        self.proxy_host
            .set(TextEditor::with_text(s.proxy_host.clone()));
        self.proxy_port
            .set(TextEditor::with_text(s.proxy_port.clone()));
        self.proxy_bypass_list
            .set(TextEditor::with_text(s.proxy_bypass_list.join(", ")));
    }
}
