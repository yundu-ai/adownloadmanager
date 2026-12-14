//! Mobile & HarmonyOS NEXT `OsPlatform` implementation backed by sandbox paths and host bridges.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::os::{
    BrowserKind, FfmpegInfo, OsPlatform, PlatformAction, PlatformError, PowerAction,
};

/// Mobile operating system family for runtime capability reporting and UI labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobileOsKind {
    Ios,
    Android,
    HarmonyOsNext,
}

impl MobileOsKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
            Self::HarmonyOsNext => "harmonyos_next",
        }
    }

    pub const fn detect_compile_target() -> Self {
        #[cfg(target_os = "ios")]
        {
            Self::Ios
        }
        #[cfg(target_os = "android")]
        {
            Self::Android
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            Self::HarmonyOsNext
        }
    }
}

/// Callback interface implemented by Swift (iOS), Kotlin/JNI (Android), or ArkTS/NAPI (HarmonyOS NEXT)
/// to handle OS-mediated file sharing, notifications, clipboard, and background transfer leases.
pub trait MobileHostBridge: Send + Sync {
    fn open_or_share_file(&self, path: &Path) -> Result<(), PlatformError> {
        let _ = path;
        Ok(())
    }

    fn open_external_url(&self, url: &str) -> Result<(), PlatformError> {
        let _ = url;
        Ok(())
    }

    fn copy_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        let _ = text;
        Ok(())
    }

    fn post_notification(
        &self,
        title: &str,
        body: &str,
        target_path: Option<&Path>,
    ) -> Result<(), PlatformError> {
        let _ = (title, body, target_path);
        Ok(())
    }
}

/// Default recording bridge used during host-side tests and headless mobile previews.
#[derive(Debug, Default)]
pub struct RecordingMobileHostBridge {
    actions: Mutex<Vec<PlatformAction>>,
}

impl RecordingMobileHostBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn take_actions(&self) -> Vec<PlatformAction> {
        std::mem::take(&mut *self.actions.lock().unwrap())
    }
}

impl MobileHostBridge for RecordingMobileHostBridge {
    fn open_or_share_file(&self, path: &Path) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::OpenFile(path.to_path_buf()));
        Ok(())
    }

    fn open_external_url(&self, url: &str) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::OpenUrl(url.to_string()));
        Ok(())
    }

    fn copy_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::CopyClipboard(text.to_string()));
        Ok(())
    }

    fn post_notification(
        &self,
        title: &str,
        body: &str,
        target_path: Option<&Path>,
    ) -> Result<(), PlatformError> {
        self.actions
            .lock()
            .unwrap()
            .push(PlatformAction::NotifyCompletion {
                title: title.to_string(),
                body: body.to_string(),
                sound: true,
                target_path: target_path.map(Path::to_path_buf),
            });
        Ok(())
    }
}

/// Sandboxed `OsPlatform` implementation for iOS, Android, and HarmonyOS NEXT.
#[derive(Clone)]
pub struct MobilePlatform {
    kind: MobileOsKind,
    data_dir: PathBuf,
    download_dir: PathBuf,
    bridge: Arc<dyn MobileHostBridge>,
}

impl MobilePlatform {
    pub fn new(
        kind: MobileOsKind,
        data_dir: PathBuf,
        download_dir: PathBuf,
        bridge: Arc<dyn MobileHostBridge>,
    ) -> Self {
        crate::paths::init_data_dir_override(Some(data_dir.clone()));
        Self {
            kind,
            data_dir,
            download_dir,
            bridge,
        }
    }

    pub fn kind(&self) -> MobileOsKind {
        self.kind
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn download_dir(&self) -> &Path {
        &self.download_dir
    }
}

impl OsPlatform for MobilePlatform {
    fn open_file(&self, path: &Path) -> Result<(), PlatformError> {
        self.bridge.open_or_share_file(path)
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        self.bridge.open_external_url(url)
    }

    fn reveal_in_folder(&self, path: &Path) -> Result<(), PlatformError> {
        self.bridge.open_or_share_file(path)
    }

    fn copy_to_clipboard(&self, text: &str) -> Result<(), PlatformError> {
        self.bridge.copy_clipboard(text)
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        self.bridge.post_notification(title, body, None)
    }

    fn notify_completion(
        &self,
        title: &str,
        body: &str,
        _sound: bool,
        target_path: Option<&Path>,
    ) -> Result<(), PlatformError> {
        self.bridge.post_notification(title, body, target_path)
    }

    fn set_autostart(&self, _enabled: bool, _executable: &Path) -> Result<(), PlatformError> {
        Ok(())
    }

    fn install_native_host(
        &self,
        _browser: BrowserKind,
        _manifest_path: &Path,
    ) -> Result<(), PlatformError> {
        Err(PlatformError::Command(format!(
            "Browser Native Messaging Host is desktop-only (unavailable on {})",
            self.kind.as_str()
        )))
    }

    fn uninstall_native_host(&self, _browser: BrowserKind) -> Result<(), PlatformError> {
        Ok(())
    }

    fn power_action(&self, _action: PowerAction) -> Result<(), PlatformError> {
        Ok(())
    }

    fn detect_ffmpeg(&self, _override_path: Option<&Path>) -> Option<FfmpegInfo> {
        // Mobile shells rely on pure-Rust `adm-media` (ts_to_mp4 + fMP4 muxer) with zero FFmpeg.
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_platform_routes_actions_through_host_bridge() {
        let bridge = Arc::new(RecordingMobileHostBridge::new());
        let platform = MobilePlatform::new(
            MobileOsKind::HarmonyOsNext,
            PathBuf::from("/tmp/adm-ohos-test-data"),
            PathBuf::from("/tmp/adm-ohos-test-downloads"),
            bridge.clone(),
        );
        platform
            .open_file(Path::new("/tmp/adm-ohos-test-downloads/clip.mp4"))
            .unwrap();
        platform
            .notify_completion(
                "Done",
                "clip.mp4",
                true,
                Some(Path::new("/tmp/adm-ohos-test-downloads/clip.mp4")),
            )
            .unwrap();
        assert!(platform.detect_ffmpeg(None).is_none());
        assert_eq!(bridge.take_actions().len(), 2);
        crate::paths::init_data_dir_override(None);
    }
}
