#!/usr/bin/env bash
# Build Linux release binaries (adm-desktop, adm-daemon, adm-native-host) and
# assemble Debian (.deb), AppImage (or AppDir tarball), and Portable tarball packages.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

VERSION=""
OUT_DIR="${REPO_ROOT}/target/dist/linux"
DEB_ARCH=""
APPIMAGE_ARCH="$(uname -m)"
SKIP_BUILD=0

usage() {
  cat <<'EOF'
Usage: packaging/linux/build_packages.sh [options]
  --version <ver>     Release version (default: parsed from Cargo.toml)
  --out-dir <dir>     Output directory (default: target/dist/linux)
  --arch <arch>       Debian arch (amd64 or arm64; default: auto-detected)
  --skip-build        Skip `cargo build --release` and reuse existing target/release binaries
  -h, --help          Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2#v}"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --arch) DEB_ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage; exit 1 ;;
  esac
done

if [[ -z "${VERSION}" ]]; then
  VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "${REPO_ROOT}/Cargo.toml")"
  VERSION="${VERSION:-0.1.0}"
fi

if [[ -z "${DEB_ARCH}" ]]; then
  case "${APPIMAGE_ARCH}" in
    x86_64|amd64) DEB_ARCH="amd64"; APPIMAGE_ARCH="x86_64" ;;
    aarch64|arm64) DEB_ARCH="arm64"; APPIMAGE_ARCH="aarch64" ;;
    *) DEB_ARCH="${APPIMAGE_ARCH}" ;;
  esac
fi

mkdir -p "${OUT_DIR}"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"

if [[ "${SKIP_BUILD}" -eq 0 ]]; then
  echo "[ADM] Building Linux release binaries (adm-desktop, adm-daemon, adm-native-host)..."
  (
    cd "${REPO_ROOT}"
    cargo build --release -p adm-desktop -p adm-daemon -p adm-native-host
  )
fi

BIN_DIR="${REPO_ROOT}/target/release"
for bin in adm-desktop adm-daemon adm-native-host; do
  if [[ ! -x "${BIN_DIR}/${bin}" ]]; then
    echo "[ADM] ERROR: missing executable release binary: ${BIN_DIR}/${bin}" >&2
    exit 1
  fi
done

DESKTOP_ENTRY='[Desktop Entry]
Type=Application
Name=ADM
GenericName=Download Manager
Comment=Modern high-speed cross-platform download manager
Exec=adm-desktop %U
Icon=adm
Terminal=false
Categories=Network;FileTransfer;
StartupWMClass=adm-desktop
'

# ---------------------------------------------------------------------------
# 1. Debian (.deb) package staging & build
# ---------------------------------------------------------------------------
DEB_STAGE="${OUT_DIR}/deb-root"
rm -rf "${DEB_STAGE}"
mkdir -p \
  "${DEB_STAGE}/DEBIAN" \
  "${DEB_STAGE}/usr/bin" \
  "${DEB_STAGE}/usr/share/applications" \
  "${DEB_STAGE}/usr/share/icons/hicolor/512x512/apps" \
  "${DEB_STAGE}/usr/share/icons/hicolor/scalable/apps" \
  "${DEB_STAGE}/usr/share/doc/adm"

install -m 755 "${BIN_DIR}/adm-desktop" "${DEB_STAGE}/usr/bin/adm-desktop"
install -m 755 "${BIN_DIR}/adm-daemon" "${DEB_STAGE}/usr/bin/adm-daemon"
install -m 755 "${BIN_DIR}/adm-native-host" "${DEB_STAGE}/usr/bin/adm-native-host"
printf '%s' "${DESKTOP_ENTRY}" > "${DEB_STAGE}/usr/share/applications/adm.desktop"
install -m 644 "${REPO_ROOT}/packaging/icons/adm.png" "${DEB_STAGE}/usr/share/icons/hicolor/512x512/apps/adm.png"
install -m 644 "${REPO_ROOT}/packaging/icons/adm.svg" "${DEB_STAGE}/usr/share/icons/hicolor/scalable/apps/adm.svg"
install -m 644 "${REPO_ROOT}/LICENSE" "${DEB_STAGE}/usr/share/doc/adm/copyright"

INSTALLED_KB="$(du -sk "${DEB_STAGE}/usr" | awk '{print $1}')"
cat > "${DEB_STAGE}/DEBIAN/control" <<EOF
Package: adm
Version: ${VERSION}
Section: net
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_KB}
Maintainer: ADM Contributors <maintainers@adownloadmanager.local>
Depends: libgtk-3-0, libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37, libayatana-appindicator3-1 | libappindicator3-1
Homepage: https://github.com/adownloadmanager/adownloadmanager
Description: Modern cross-platform high-speed download manager
 ADM provides dynamic segmented HTTP/HTTPS/FTP downloads, HLS/DASH remuxing
 and live recording, Download/Sync Queues, Download Quotas, Site Grabber,
 and 5-browser Native Messaging integration.
EOF
chmod 644 "${DEB_STAGE}/DEBIAN/control"

if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_OUT="${OUT_DIR}/ADM-${VERSION}-linux-${DEB_ARCH}.deb"
  rm -f "${DEB_OUT}"
  dpkg-deb --root-owner-group --build "${DEB_STAGE}" "${DEB_OUT}"
  rm -rf "${DEB_STAGE}"
  echo "[ADM] Created Debian package: ${DEB_OUT}"
else
  echo "[ADM] dpkg-deb not installed; staged Debian tree at ${DEB_STAGE}"
fi

# ---------------------------------------------------------------------------
# 2. AppDir & AppImage (falls back to AppDir.tar.gz if appimagetool absent)
# ---------------------------------------------------------------------------
APPDIR="${OUT_DIR}/ADM.AppDir"
rm -rf "${APPDIR}"
mkdir -p \
  "${APPDIR}/usr/bin" \
  "${APPDIR}/usr/share/applications" \
  "${APPDIR}/usr/share/icons/hicolor/512x512/apps"

install -m 755 "${BIN_DIR}/adm-desktop" "${APPDIR}/usr/bin/adm-desktop"
install -m 755 "${BIN_DIR}/adm-daemon" "${APPDIR}/usr/bin/adm-daemon"
install -m 755 "${BIN_DIR}/adm-native-host" "${APPDIR}/usr/bin/adm-native-host"
printf '%s' "${DESKTOP_ENTRY}" > "${APPDIR}/adm.desktop"
printf '%s' "${DESKTOP_ENTRY}" > "${APPDIR}/usr/share/applications/adm.desktop"
install -m 644 "${REPO_ROOT}/packaging/icons/adm.png" "${APPDIR}/adm.png"
install -m 644 "${REPO_ROOT}/packaging/icons/adm.png" "${APPDIR}/usr/share/icons/hicolor/512x512/apps/adm.png"

cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export PATH="${HERE}/usr/bin:${PATH}"
exec "${HERE}/usr/bin/adm-desktop" "$@"
EOF
chmod 755 "${APPDIR}/AppRun"

if command -v appimagetool >/dev/null 2>&1; then
  APPIMAGE_OUT="${OUT_DIR}/ADM-${VERSION}-linux-${APPIMAGE_ARCH}.AppImage"
  rm -f "${APPIMAGE_OUT}"
  ARCH="${APPIMAGE_ARCH}" appimagetool --no-appstream "${APPDIR}" "${APPIMAGE_OUT}"
  chmod 755 "${APPIMAGE_OUT}"
  rm -rf "${APPDIR}"
  echo "[ADM] Created AppImage: ${APPIMAGE_OUT}"
else
  APPDIR_TAR="${OUT_DIR}/ADM-${VERSION}-linux-${APPIMAGE_ARCH}-AppDir.tar.gz"
  tar -czf "${APPDIR_TAR}" -C "${OUT_DIR}" "ADM.AppDir"
  echo "[ADM] appimagetool not installed; packaged staged AppDir tarball: ${APPDIR_TAR}"
fi

# ---------------------------------------------------------------------------
# 3. Portable Linux tarball (all 3 sibling binaries + portable.flag)
# ---------------------------------------------------------------------------
PORTABLE_STAGE="$(mktemp -d)"
PORTABLE_DIR="${PORTABLE_STAGE}/ADM-${VERSION}-linux-${APPIMAGE_ARCH}-portable"
mkdir -p "${PORTABLE_DIR}"
install -m 755 "${BIN_DIR}/adm-desktop" "${PORTABLE_DIR}/adm-desktop"
install -m 755 "${BIN_DIR}/adm-daemon" "${PORTABLE_DIR}/adm-daemon"
install -m 755 "${BIN_DIR}/adm-native-host" "${PORTABLE_DIR}/adm-native-host"
install -m 644 "${REPO_ROOT}/LICENSE" "${PORTABLE_DIR}/LICENSE"
: > "${PORTABLE_DIR}/portable.flag"
PORTABLE_TAR="${OUT_DIR}/ADM-${VERSION}-linux-${APPIMAGE_ARCH}-portable.tar.gz"
tar -czf "${PORTABLE_TAR}" -C "${PORTABLE_STAGE}" "$(basename "${PORTABLE_DIR}")"
rm -rf "${PORTABLE_STAGE}"
echo "[ADM] Created Portable Linux tarball: ${PORTABLE_TAR}"
