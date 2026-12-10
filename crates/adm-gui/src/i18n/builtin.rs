pub const DEFAULT_LOCALE_CODE: &str = "zh-CN";
pub const FALLBACK_LOCALE_CODE: &str = "en";

pub struct BuiltinLocalePack {
    pub code: &'static str,
    pub meta_json: &'static str,
    pub modules: &'static [(&'static str, &'static str)],
}

macro_rules! embed_builtin_locale {
    ($code:literal) => {
        BuiltinLocalePack {
            code: $code,
            meta_json: include_str!(concat!("../../locales/", $code, "/meta.json")),
            modules: &[
                ("common", include_str!(concat!("../../locales/", $code, "/common.json"))),
                ("toolbar", include_str!(concat!("../../locales/", $code, "/toolbar.json"))),
                ("sidebar", include_str!(concat!("../../locales/", $code, "/sidebar.json"))),
                ("table", include_str!(concat!("../../locales/", $code, "/table.json"))),
                ("dialogs", include_str!(concat!("../../locales/", $code, "/dialogs.json"))),
                ("batch", include_str!(concat!("../../locales/", $code, "/batch.json"))),
                ("scheduler", include_str!(concat!("../../locales/", $code, "/scheduler.json"))),
                ("progress", include_str!(concat!("../../locales/", $code, "/progress.json"))),
                ("options", include_str!(concat!("../../locales/", $code, "/options.json"))),
                ("tray", include_str!(concat!("../../locales/", $code, "/tray.json"))),
                ("grabber", include_str!(concat!("../../locales/", $code, "/grabber.json"))),
            ],
        }
    };
}

pub static BUILTIN_LOCALES: &[BuiltinLocalePack] = &[
    embed_builtin_locale!("zh-CN"),
    embed_builtin_locale!("en"),
];
