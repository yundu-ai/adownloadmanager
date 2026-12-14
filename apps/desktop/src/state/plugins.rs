use adm_ipc::{MessageBody, PluginActionResultDto, PluginSummaryDto, PluginsListPayload};

/// Dedicated UI state slice for Plugin management, permission review, and schema form feedback.
#[derive(Debug, Clone, Default)]
pub struct PluginsUiState {
    pub version: u64,
    pub plugins: Vec<PluginSummaryDto>,
    pub selected_plugin_id: Option<String>,
    pub last_action_message: Option<String>,
    pub last_action_ok: Option<bool>,
    pub last_validation_errors: Vec<String>,
    pub import_path_input: String,
}

impl PluginsUiState {
    /// Apply plugin-domain IPC messages (`PluginsList`, `PluginsUpdated`, `PluginActionResult`).
    pub fn apply_message(&mut self, msg: &MessageBody) -> bool {
        match msg {
            MessageBody::PluginsList(payload) | MessageBody::PluginsUpdated(payload) => {
                self.apply_list(payload);
                true
            }
            MessageBody::PluginActionResult(result) => {
                self.apply_action_result(result);
                true
            }
            _ => false,
        }
    }

    pub fn apply_list(&mut self, payload: &PluginsListPayload) {
        self.version = payload.version;
        self.plugins = payload.plugins.clone();
        let selection_valid = self
            .selected_plugin_id
            .as_deref()
            .is_some_and(|sel| self.plugins.iter().any(|p| p.id == sel));
        if !selection_valid {
            self.selected_plugin_id = self.plugins.first().map(|p| p.id.clone());
        }
    }

    pub fn apply_action_result(&mut self, result: &PluginActionResultDto) {
        self.last_action_ok = Some(result.ok);
        self.last_action_message = result.message.clone();
        self.last_validation_errors = result.validation_errors.clone();

        if let Some(ref updated) = result.plugin {
            if let Some(slot) = self.plugins.iter_mut().find(|p| p.id == updated.id) {
                *slot = updated.clone();
            } else {
                self.plugins.push(updated.clone());
                self.selected_plugin_id = Some(updated.id.clone());
            }
            if self.selected_plugin_id.is_none() {
                self.selected_plugin_id = Some(updated.id.clone());
            }
        }
    }

    pub fn select_plugin(&mut self, plugin_id: impl Into<String>) {
        let next = plugin_id.into();
        if self.selected_plugin_id.as_deref() != Some(next.as_str()) {
            self.selected_plugin_id = Some(next);
            self.last_validation_errors.clear();
        }
    }

    pub fn selected_plugin(&self) -> Option<&PluginSummaryDto> {
        if let Some(ref sel) = self.selected_plugin_id
            && let Some(found) = self.plugins.iter().find(|p| &p.id == sel)
        {
            return Some(found);
        }
        self.plugins.first()
    }

    pub fn clear_feedback(&mut self) {
        self.last_action_message = None;
        self.last_action_ok = None;
        self.last_validation_errors.clear();
    }
}
