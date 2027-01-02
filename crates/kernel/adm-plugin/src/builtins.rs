use adm_ipc::PluginSourceKind;

use crate::discovery::{load_package_from_raw, LoadedPluginPackage};
use crate::{PluginError, Result};

const DOUYIN_MANIFEST_JSON: &str = include_str!("../../../../plugins/builtin/douyin/manifest.json");
const DOUYIN_PLUGIN_TS: &str = include_str!("../../../../plugins/builtin/douyin/plugin.ts");
const BILIBILI_MANIFEST_JSON: &str =
    include_str!("../../../../plugins/official/bilibili-capture/manifest.json");
const YOUTUBE_MANIFEST_JSON: &str =
    include_str!("../../../../plugins/official/youtube-chapters/manifest.json");
const YOUTUBE_PLUGIN_JS: &str =
    include_str!("../../../../plugins/official/youtube-chapters/plugin.js");
const INSTAGRAM_MANIFEST_JSON: &str =
    include_str!("../../../../plugins/official/instagram-capture/manifest.json");
const INSTAGRAM_PLUGIN_JS: &str =
    include_str!("../../../../plugins/official/instagram-capture/plugin.js");
const X_TWITTER_MANIFEST_JSON: &str =
    include_str!("../../../../plugins/official/x-twitter-capture/manifest.json");
const X_TWITTER_PLUGIN_JS: &str =
    include_str!("../../../../plugins/official/x-twitter-capture/plugin.js");
const FACEBOOK_MANIFEST_JSON: &str =
    include_str!("../../../../plugins/official/facebook-capture/manifest.json");
const FACEBOOK_PLUGIN_JS: &str =
    include_str!("../../../../plugins/official/facebook-capture/plugin.js");

fn load_builtin_js(id: &str, manifest_json: &str, plugin_js: &'static str) -> LoadedPluginPackage {
    load_package_from_raw(
        manifest_json,
        PluginSourceKind::Builtin,
        None,
        move |entry| -> Result<Vec<u8>> {
            if entry == "plugin.js" {
                Ok(plugin_js.as_bytes().to_vec())
            } else {
                Err(PluginError::InvalidPackage(format!(
                    "Unknown builtin entry '{entry}'"
                )))
            }
        },
        id.to_string(),
    )
}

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
    let bilibili = load_package_from_raw(
        BILIBILI_MANIFEST_JSON,
        PluginSourceKind::Builtin,
        None,
        |entry| -> Result<Vec<u8>> {
            Err(PluginError::InvalidPackage(format!(
                "Unexpected entry '{entry}' for declarative builtin"
            )))
        },
        "official.bilibili-capture".to_string(),
    );
    let youtube = load_builtin_js(
        "official.youtube-chapters",
        YOUTUBE_MANIFEST_JSON,
        YOUTUBE_PLUGIN_JS,
    );
    let instagram = load_builtin_js(
        "official.instagram-capture",
        INSTAGRAM_MANIFEST_JSON,
        INSTAGRAM_PLUGIN_JS,
    );
    let x_twitter = load_builtin_js(
        "official.x-twitter-capture",
        X_TWITTER_MANIFEST_JSON,
        X_TWITTER_PLUGIN_JS,
    );
    let facebook = load_builtin_js(
        "official.facebook-capture",
        FACEBOOK_MANIFEST_JSON,
        FACEBOOK_PLUGIN_JS,
    );
    let ytdlp_executor = load_builtin_js(
        "official.ytdlp-executor",
        include_str!("../../../../plugins/official/ytdlp-executor/manifest.json"),
        include_str!("../../../../plugins/official/ytdlp-executor/plugin.js"),
    );
    let subtitle_providers = load_builtin_js(
        "official.subtitle-providers",
        include_str!("../../../../plugins/official/subtitle-providers/manifest.json"),
        include_str!("../../../../plugins/official/subtitle-providers/plugin.js"),
    );
    vec![
        douyin,
        bilibili,
        youtube,
        instagram,
        x_twitter,
        facebook,
        ytdlp_executor,
        subtitle_providers,
    ]
}
