#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

cargo build --locked --release
binary="${CARGO_TARGET_DIR:-target}/release/remindear"
arch=$(dpkg --print-architecture)
case "$arch/$(uname -m)" in
    amd64/x86_64) label=x64 ;;
    arm64/aarch64) label=arm64 ;;
    *) echo "Build on an x86_64 or aarch64 Linux host of the target architecture." >&2; exit 1 ;;
esac
release_version=$(scripts/package-version.sh)
base="release/Remindear-v$release_version-Linux-$label"
# Keep the release tag in filenames and sort prereleases before stable in DEB/RPM.
version=$(printf '%s\n' "$release_version" | sed 's/-/~/')
mkdir -p release
tar -czf "$base.tar.gz" -C "$(dirname "$binary")" remindear -C "$PWD" LICENSE

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/package"
mkdir -p "$root/DEBIAN" "$work/debian"
install -Dm755 "$binary" "$root/usr/bin/remindear"
install -Dm644 build/remindear.desktop "$root/usr/share/applications/remindear.desktop"
install -Dm644 build/logo.svg "$root/usr/share/icons/hicolor/scalable/apps/remindear.svg"
install -Dm644 LICENSE "$root/usr/share/doc/remindear/copyright"

# Resolve the actual ABI dependencies on the builder. The tray loads AppIndicator dynamically.
printf 'Source: remindear\n\nPackage: remindear\nArchitecture: any\n' > "$work/debian/control"
deps=$(cd "$work" && dpkg-shlibdeps -O package/usr/bin/remindear)
cat > "$root/DEBIAN/control" <<EOF
Package: remindear
Version: $version
Architecture: $arch
Section: utils
Priority: optional
Maintainer: Remindear contributors <furkanalptokac@users.noreply.github.com>
Depends: ${deps#shlibs:Depends=}, libayatana-appindicator3-1 | libappindicator3-1
Description: Recurring reminders in the desktop system tray
EOF
deb="$base.deb"
dpkg-deb --build --root-owner-group "$root" "$deb"
dpkg-deb --info "$deb"
dpkg-deb --contents "$deb"

rpmbuild -bb build/remindear.spec \
    --define "_topdir $work/rpm" \
    --define "payload $root" \
    --define "remindear_version $version"
rpm_file="$base.rpm"
cp "$work"/rpm/RPMS/*/remindear-*.rpm "$rpm_file"
test "$(rpm -qp --queryformat '%{ARCH}' "$rpm_file")" = "$(uname -m)"
rpm -qpR "$rpm_file"
rpm -qpl "$rpm_file"

scripts/package-appimage.sh "$root" "$base.AppImage"
