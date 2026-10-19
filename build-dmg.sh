#!/bin/bash
# Builds "Camera Check.app" and "CameraCheck.dmg" on a Mac.
# Run from the camera-check folder (the one with Cargo.toml):
#     chmod +x build-dmg.sh && ./build-dmg.sh
set -euo pipefail

if [[ "$(uname)" != "Darwin" ]]; then
  echo "This script must be run on a Mac (it needs lipo, codesign and hdiutil)." >&2
  exit 1
fi
command -v cargo >/dev/null || { echo "Rust not found. Install from https://rustup.rs first." >&2; exit 1; }

APP_NAME="Camera Check"
DMG_NAME="CameraCheck.dmg"
BUILD="build"

echo "==> Building for Apple Silicon and Intel"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

echo "==> Creating app bundle"
rm -rf "$BUILD"
APP="$BUILD/stage/$APP_NAME.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create \
  target/aarch64-apple-darwin/release/camera-check \
  target/x86_64-apple-darwin/release/camera-check \
  -output "$APP/Contents/MacOS/camera-check"

# Launcher: double-clicking the app opens Terminal running live watch mode
cat > "$APP/Contents/MacOS/CameraCheck" <<'EOF'
#!/bin/bash
DIR="$(cd "$(dirname "$0")" && pwd)"
osascript \
  -e 'tell application "Terminal" to activate' \
  -e "tell application \"Terminal\" to do script \"clear; '$DIR/camera-check' --watch\""
EOF
chmod +x "$APP/Contents/MacOS/CameraCheck" "$APP/Contents/MacOS/camera-check"

cat > "$APP/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Camera Check</string>
  <key>CFBundleDisplayName</key><string>Camera Check</string>
  <key>CFBundleIdentifier</key><string>local.camera-check</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleExecutable</key><string>CameraCheck</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict>
</plist>
EOF

echo "==> Ad-hoc signing"
codesign --force --deep --sign - "$APP"

echo "==> Creating DMG"
ln -s /Applications "$BUILD/stage/Applications"
rm -f "$DMG_NAME"
hdiutil create -volname "$APP_NAME" -srcfolder "$BUILD/stage" -ov -format UDZO "$DMG_NAME"

echo
echo "Done: $(pwd)/$DMG_NAME"
echo "Open it and drag Camera Check to Applications."
echo "First launch: right-click the app > Open (macOS may ask to confirm)."
