#!/usr/bin/env bash
# Build macOS release binaries (adm-desktop, adm-daemon, adm-native-host),
# assemble a valid ADM.app bundle, and package ADM-<version>-macos-<arch>.dmg.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

VERSION=""
OUT_DIR="${REPO_ROOT}/target/dist/macos"
ARCH="$(uname -m)"
SKIP_BUILD=0
SKIP_DMG=0
PORTABLE_TAR=0

usage() {
  cat <<'EOF'
Usage: packaging/macos/build_dmg.sh [options]
  --version <ver>     Release version (default: parsed from Cargo.toml)
  --out-dir <dir>     Output directory for ADM.app and .dmg (default: target/dist/macos)
  --arch <arch>       Target arch label (default: host uname -m, e.g. arm64 or x86_64)
  --skip-build        Skip `cargo build --release` and reuse existing target/release binaries
  --skip-dmg          Assemble and verify ADM.app only, skip hdiutil DMG creation
  --portable-tar      Also produce a Portable Mode tarball with portable.flag
  -h, --help          Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2#v}"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --arch) ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --skip-dmg) SKIP_DMG=1; shift ;;
    --portable-tar) PORTABLE_TAR=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage; exit 1 ;;
  esac
done

if [[ -z "${VERSION}" ]]; then
  VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "${REPO_ROOT}/Cargo.toml")"
  VERSION="${VERSION:-0.1.0}"
fi

if [[ "${ARCH}" == "aarch64" ]]; then
  ARCH="arm64"
fi

mkdir -p "${OUT_DIR}"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"

if [[ "${SKIP_BUILD}" -eq 0 ]]; then
  echo "[ADM] Building macOS release binaries (adm-desktop, adm-daemon, adm-native-host)..."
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

APP_BUNDLE="${OUT_DIR}/ADM.app"
rm -rf "${APP_BUNDLE}"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"

# Copy all 3 sibling Mach-O executables so spawn_sibling_daemon & Native Host work out of the box
cp "${BIN_DIR}/adm-desktop" "${APP_BUNDLE}/Contents/MacOS/adm-desktop"
cp "${BIN_DIR}/adm-daemon" "${APP_BUNDLE}/Contents/MacOS/adm-daemon"
cp "${BIN_DIR}/adm-native-host" "${APP_BUNDLE}/Contents/MacOS/adm-native-host"
chmod 755 \
  "${APP_BUNDLE}/Contents/MacOS/adm-desktop" \
  "${APP_BUNDLE}/Contents/MacOS/adm-daemon" \
  "${APP_BUNDLE}/Contents/MacOS/adm-native-host"

# Install AppIcon.icns (use committed .icns, or synthesize via sips + iconutil from adm.png)
ICNS_SRC="${REPO_ROOT}/packaging/icons/adm.icns"
PNG_SRC="${REPO_ROOT}/packaging/icons/adm.png"
if [[ -f "${ICNS_SRC}" ]]; then
  cp "${ICNS_SRC}" "${APP_BUNDLE}/Contents/Resources/AppIcon.icns"
elif [[ -f "${PNG_SRC}" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  TMP_ICONSET="$(mktemp -d)/AppIcon.iconset"
  mkdir -p "${TMP_ICONSET}"
  for sz in 16 32 128 256 512; do
    sips -z "${sz}" "${sz}" "${PNG_SRC}" --out "${TMP_ICONSET}/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    if [[ "${sz2}" -le 512 ]]; then
      sips -z "${sz2}" "${sz2}" "${PNG_SRC}" --out "${TMP_ICONSET}/icon_${sz}x${sz}@2x.png" >/dev/null
    fi
  done
  iconutil -c icns "${TMP_ICONSET}" -o "${APP_BUNDLE}/Contents/Resources/AppIcon.icns"
  rm -rf "$(dirname "${TMP_ICONSET}")"
else
  echo "[ADM] ERROR: AppIcon.icns and adm.png not found" >&2
  exit 1
fi

printf 'APPL????' > "${APP_BUNDLE}/Contents/PkgInfo"

cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>ADM</string>
  <key>CFBundleExecutable</key>
  <string>adm-desktop</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>com.adownloadmanager.adm</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>ADM</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.utilities</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
</dict>
</plist>
EOF

if command -v plutil >/dev/null 2>&1; then
  plutil -lint "${APP_BUNDLE}/Contents/Info.plist"
fi

if command -v codesign >/dev/null 2>&1; then
  SIGN_IDENTITY="${MACOS_CODESIGN_IDENTITY:--}"
  echo "[ADM] Signing ADM.app with identity '${SIGN_IDENTITY}'..."
  codesign --force --deep --sign "${SIGN_IDENTITY}" "${APP_BUNDLE}"
  codesign --verify --deep --strict "${APP_BUNDLE}"
fi

echo "[ADM] Assembled macOS bundle: ${APP_BUNDLE}"

if [[ "${SKIP_DMG}" -eq 0 ]]; then
  DMG_PATH="${OUT_DIR}/ADM-${VERSION}-macos-${ARCH}.dmg"
  DMG_STAGE="$(mktemp -d)"
  trap 'rm -rf "${DMG_STAGE}"' EXIT

  cp -R "${APP_BUNDLE}" "${DMG_STAGE}/ADM.app"
  ln -s /Applications "${DMG_STAGE}/Applications"
  cp "${REPO_ROOT}/LICENSE" "${DMG_STAGE}/LICENSE"

  rm -f "${DMG_PATH}"
  echo "[ADM] Creating DMG -> ${DMG_PATH}"
  # hdiutil's own size estimate for `-srcfolder` is too small on CI runners and
  # fails mid-copy with "No space left on device"; size the image from the payload.
  PAYLOAD_KB="$(du -sk "${DMG_STAGE}" | awk '{print $1}')"
  IMAGE_KB=$(( PAYLOAD_KB + PAYLOAD_KB / 5 + 32768 ))
  hdiutil create \
    -volname "ADM ${VERSION}" \
    -srcfolder "${DMG_STAGE}" \
    -size "${IMAGE_KB}k" \
    -fs HFS+ \
    -ov \
    -format UDZO \
    "${DMG_PATH}" >/dev/null

  hdiutil verify "${DMG_PATH}" >/dev/null
  echo "[ADM] Created & verified macOS DMG: ${DMG_PATH}"
fi

if [[ "${PORTABLE_TAR}" -eq 1 ]]; then
  PORTABLE_STAGE="$(mktemp -d)"
  PORTABLE_DIR="${PORTABLE_STAGE}/ADM-${VERSION}-macos-${ARCH}-portable"
  mkdir -p "${PORTABLE_DIR}"
  cp "${BIN_DIR}/adm-desktop" "${BIN_DIR}/adm-daemon" "${BIN_DIR}/adm-native-host" "${PORTABLE_DIR}/"
  cp "${REPO_ROOT}/LICENSE" "${PORTABLE_DIR}/LICENSE"
  : > "${PORTABLE_DIR}/portable.flag"
  TAR_PATH="${OUT_DIR}/ADM-${VERSION}-macos-${ARCH}-portable.tar.gz"
  tar -czf "${TAR_PATH}" -C "${PORTABLE_STAGE}" "$(basename "${PORTABLE_DIR}")"
  rm -rf "${PORTABLE_STAGE}"
  echo "[ADM] Created Portable archive: ${TAR_PATH}"
fi
