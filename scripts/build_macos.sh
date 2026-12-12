#!/usr/bin/env bash
set -euo pipefail

APP_NAME="Lightroom Light"
BIN_NAME="lightroom_light"
BUNDLE_ID="local.lightroom-light.app"
VERSION="0.2.0"
MIN_MACOS="10.13"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
mkdir -p "$DIST_DIR"

write_app_bundle() {
  local bin_path="$1"
  local arch_label="$2"
  local min_os="$3"
  local app_dir="$DIST_DIR/${APP_NAME} (${arch_label}).app"

  rm -rf "$app_dir"
  mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
  cp "$bin_path" "$app_dir/Contents/MacOS/$BIN_NAME"

  if [ -f "$ROOT_DIR/assets/AppIcon.icns" ]; then
    cp "$ROOT_DIR/assets/AppIcon.icns" "$app_dir/Contents/Resources/AppIcon.icns"
  fi

  cat > "$app_dir/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>${BIN_NAME}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>${min_os}</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

  touch "$app_dir"
  echo "==> Created: $app_dir"
}

compile_target() {
  local target="$1"

  echo "==> Building $target (MACOSX_DEPLOYMENT_TARGET=$MIN_MACOS)..."
  MACOSX_DEPLOYMENT_TARGET="$MIN_MACOS" \
  SDKROOT="$(xcrun --show-sdk-path)" \
  cargo build --release --target "$target" --manifest-path "$ROOT_DIR/Cargo.toml"

  local bin_path="$ROOT_DIR/target/$target/release/$BIN_NAME"
  echo "==> Verifying macOS deployment target for $target:"
  otool -l "$bin_path" | /usr/bin/grep -A 4 -E "LC_BUILD_VERSION|LC_VERSION_MIN_MACOSX" || true

  if [ "$target" = "x86_64-apple-darwin" ]; then
    echo "==> Checking x86_64 binary has no macOS 11+ only frameworks (High Sierra / Mojave / Catalina guard):"
    if otool -L "$bin_path" | /usr/bin/grep -q "UniformTypeIdentifiers"; then
      echo "ERROR: UniformTypeIdentifiers.framework linked! This breaks macOS 10.13-10.15." >&2
      exit 1
    fi
  fi
}

build_arm64() {
  compile_target "aarch64-apple-darwin"
  write_app_bundle "$ROOT_DIR/target/aarch64-apple-darwin/release/$BIN_NAME" "AppleSilicon" "11.0"
}

build_x86_64() {
  compile_target "x86_64-apple-darwin"
  write_app_bundle "$ROOT_DIR/target/x86_64-apple-darwin/release/$BIN_NAME" "Intel-x86_64" "$MIN_MACOS"
}

build_universal() {
  compile_target "aarch64-apple-darwin"
  compile_target "x86_64-apple-darwin"

  local arm_bin="$ROOT_DIR/target/aarch64-apple-darwin/release/$BIN_NAME"
  local x86_bin="$ROOT_DIR/target/x86_64-apple-darwin/release/$BIN_NAME"
  local uni_bin="$ROOT_DIR/target/${BIN_NAME}_universal"

  echo "==> Combining arm64 + x86_64 into Universal binary via lipo..."
  lipo -create -output "$uni_bin" "$arm_bin" "$x86_bin"
  lipo -info "$uni_bin"

  write_app_bundle "$uni_bin" "Universal" "$MIN_MACOS"
  rm -f "$uni_bin"
}

package_zips() {
  echo "==> Creating GitHub Release ZIP archives in $DIST_DIR..."
  (
    cd "$DIST_DIR"
    rm -f "Lightroom-Light-v${VERSION}-Universal.zip" \
          "Lightroom-Light-v${VERSION}-AppleSilicon-arm64.zip" \
          "Lightroom-Light-v${VERSION}-Intel-x86_64.zip"
    ditto -c -k --sequesterRsrc --keepParent "${APP_NAME} (Universal).app" "Lightroom-Light-v${VERSION}-Universal.zip"
    ditto -c -k --sequesterRsrc --keepParent "${APP_NAME} (AppleSilicon).app" "Lightroom-Light-v${VERSION}-AppleSilicon-arm64.zip"
    ditto -c -k --sequesterRsrc --keepParent "${APP_NAME} (Intel-x86_64).app" "Lightroom-Light-v${VERSION}-Intel-x86_64.zip"
    ls -lh "Lightroom-Light-v${VERSION}-"*.zip
  )
}

TARGET_ARG="${1:-all}"
case "$TARGET_ARG" in
  arm64|m1)
    build_arm64
    ;;
  x86_64|catalina|intel)
    build_x86_64
    ;;
  universal)
    build_universal
    ;;
  all)
    build_arm64
    build_x86_64
    build_universal
    ;;
  release)
    build_arm64
    build_x86_64
    build_universal
    package_zips
    ;;
  *)
    echo "Usage: $0 [all|arm64|x86_64|universal|release]"
    exit 1
    ;;
esac
