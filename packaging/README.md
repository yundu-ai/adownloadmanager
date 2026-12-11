# ADM Cross-Platform Packaging & Portable Mode Guide

Every official ADM package bundles the three sibling pure-Rust release binaries:

- `adm-desktop` — Dioxus 0.7 Desktop GUI
- `adm-daemon` — Single-instance download engine, scheduler, SQLite store, and local IPC daemon/CLI
- `adm-native-host` — Browser Native Messaging Host bridge (Chrome / Edge / Brave / Opera / Firefox)

Keeping these three binaries side-by-side allows `adm-desktop` to auto-launch `adm-daemon`, allows `adm-daemon` to wake `adm-desktop` on browser Download Offers, and allows one-click Native Messaging registration with zero extra configuration.

---

## 1. Windows (NSIS Silent Installer & Portable ZIP)

Prerequisites: Rust stable toolchain and NSIS (`choco install nsis` or `winget install NSIS.NSIS`).

```powershell
.\packaging\windows\build.ps1
# Outputs under target\dist\windows\:
#   ADM-<version>-windows-x64-setup.exe
#   ADM-<version>-windows-x64-portable.zip
```

### Silent / Unattended Installation

The NSIS installer natively supports unattended deployment via `/S` and custom target paths via `/D=`:

```powershell
ADM-0.1.0-windows-x64-setup.exe /S
ADM-0.1.0-windows-x64-setup.exe /S /D=C:\Tools\ADM
```

- Running instances of `adm-desktop.exe` / `adm-daemon.exe` are stopped cleanly before binaries are updated.
- User data (`%LOCALAPPDATA%\ADM\adm.db`, tasks, queues, categories, settings, `ipc_token`, `desktop_ui_prefs.json`) is **strictly preserved** across upgrades and uninstalls.
- Optional MSI builds for enterprise GPO deployment can also be produced via Dioxus bundler (`dx bundle --platform desktop --package-types msi`) using `crates/adm-desktop/Dioxus.toml`.

---

## 2. macOS (`.app` Bundle & `.dmg` Disk Image)

Prerequisites: Rust stable toolchain and standard macOS tools (`hdiutil`, `codesign`, `plutil`).

```bash
./packaging/macos/build_dmg.sh
# Outputs under target/dist/macos/:
#   ADM.app
#   ADM-<version>-macos-<arch>.dmg

# Optional flags:
./packaging/macos/build_dmg.sh --out-dir /tmp/adm-out --skip-dmg
./packaging/macos/build_dmg.sh --version 0.2.0 --portable-tar
```

- `ADM.app/Contents/MacOS/` contains `adm-desktop`, `adm-daemon`, and `adm-native-host`.
- Ad-hoc code signing (`codesign --force --deep --sign -`) is applied automatically; set `MACOS_CODESIGN_IDENTITY` for Developer ID signing.
- Upgrading by replacing `/Applications/ADM.app` preserves `~/Library/Application Support/ADM/`.

---

## 3. Linux (`.deb`, `.AppImage`, & Portable Tarball)

Prerequisites: Rust stable toolchain, `libgtk-3-dev`, `libwebkit2gtk-4.1-dev` (or `4.0`), `libayatana-appindicator3-dev`, `dpkg-deb`, and optionally `appimagetool`.

```bash
./packaging/linux/build_packages.sh
# Outputs under target/dist/linux/:
#   ADM-<version>-linux-<arch>.deb
#   ADM-<version>-linux-<arch>.AppImage   (or ADM-<version>-linux-<arch>-AppDir.tar.gz if appimagetool is absent)
#   ADM-<version>-linux-<arch>-portable.tar.gz
```

---

## 4. Zero-Config Portable Mode

ADM supports full Portable Mode with zero writes to the OS user data directory (`%LOCALAPPDATA%\ADM`, `~/Library/Application Support/ADM`, or `~/.local/share/adm`). Precedence from highest to lowest:

1. **CLI flag**: `adm-desktop --data-dir /path/to/usb/adm-data` (and `adm-daemon --data-dir /path/to/usb/adm-data serve`)
2. **Environment variable**: `ADM_DATA_DIR=/path/to/usb/adm-data`
3. **Portable flag file**: place an empty `portable.flag` next to `adm-desktop` and `adm-daemon` — all runtime files (`adm.db`, `ipc_token`, `adm-daemon.lock`, `adm-gui.lock`, `adm-ipc-v1.sock`, `desktop_ui_prefs.json`, and WebView cache) are automatically stored under `<exe_dir>/data/`.

---

## 5. Quick Update (GitHub Releases)

- Configured in **Settings -> General -> Quick Update Checks** (default: enabled, weekly every 7 days) with an instant **Check for Updates Now** button.
- Queries the GitHub Releases API (overridable via `ADM_UPDATE_API_URL` for mirrors or local testing), matches the native installer asset for your OS/arch, displays the changelog, and lets you download the update directly via `adm-daemon` or open the release page while preserving all SQLite tasks and settings.
