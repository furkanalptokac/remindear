#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
target_dir=${CARGO_TARGET_DIR:-target}
if [ "${1:-}" = "--universal" ]; then
    arch=Universal
    cargo build --locked --release --target aarch64-apple-darwin --target x86_64-apple-darwin
    lipo -create "$target_dir"/aarch64-apple-darwin/release/remindear \
        "$target_dir"/x86_64-apple-darwin/release/remindear -output "$target_dir/remindear-universal"
    binary="$target_dir/remindear-universal"
    lipo "$binary" -verify_arch arm64
    lipo "$binary" -verify_arch x86_64
else
    case "$(uname -m)" in
        arm64) arch=arm64 ;;
        x86_64) arch=x64 ;;
        *) echo "Unsupported macOS architecture" >&2; exit 1 ;;
    esac
    cargo build --locked --release
    binary="$target_dir/release/remindear"
fi
app="release/Remindear.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
install -m 755 "$binary" "$contents/MacOS/Remindear"
cp build/icon.icns "$contents/Resources/Remindear.icns"
version=$(scripts/package-version.sh)
base="release/Remindear-v$version-macOS-$arch"
version=${version%%-*}
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleExecutable</key><string>Remindear</string>
    <key>CFBundleName</key><string>Remindear</string>
    <key>CFBundleIdentifier</key><string>com.furkanalp.remindear</string>
    <key>CFBundleIconFile</key><string>Remindear</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$contents/Info.plist"
codesign --force --sign - --identifier com.furkanalp.remindear "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "$base.zip"

if [ "$arch" = Universal ]; then
    staging=$(mktemp -d)
    trap 'rm -rf "$staging"' EXIT
    ditto "$app" "$staging/Remindear.app"
    ln -s /Applications "$staging/Applications"
    dmg="$base.dmg"
    hdiutil create -ov -format UDZO -volname Remindear -srcfolder "$staging" "$dmg"
    hdiutil verify "$dmg"
fi
