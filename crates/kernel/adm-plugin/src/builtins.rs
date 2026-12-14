use adm_ipc::PluginSourceKind;

use crate::discovery::{load_package_from_raw, LoadedPluginPackage};
use crate::{PluginError, Result};

const DOUYIN_MANIFEST_JSON: &str = include_str!("../../../../plugins/builtin/douyin/manifest.json");
const DOUYIN_PLUGIN_TS: &str = include_str!("../../../../plugins/builtin/douyin/plugin.ts");

/// Return all first-party plugins compiled into ADM.
pub fn builtin_packages() -> Vec<LoadedPluginPackage> {
    let douyin = load_package_from_raw(
        DOUYIN_MANIFEST_JSON,
        PluginSourceKind::Builtin,
        None,
        |entry| -> Result<Vec<u8>> {
            if entry == "plugin.ts" {
                Ok(DOUYIN_PLUGIN_TS.as_bytes().to_vec())
            } else {
                Err(PluginError::InvalidPackage(format!(
                    "Unknown builtin entry '{entry}'"
                )))
            }
        },
        "builtin.douyin".to_string(),
    );
    vec![douyin]
}
