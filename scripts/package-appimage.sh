#!/bin/sh
# Build a Type 2 AppImage from the same staged files as the system packages.
set -eu
root=$1
image=$2
work=$(dirname "$root")
arch=$(uname -m)
case "$arch" in
    x86_64) digest=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64) digest=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
    *) echo "Unsupported AppImage architecture: $arch" >&2; exit 1 ;;
esac
runtime=${APPIMAGE_RUNTIME:-$work/runtime}
if [ -z "${APPIMAGE_RUNTIME:-}" ]; then
    curl -fsSL --retry 3 "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" -o "$runtime"
fi
echo "$digest  $runtime" | sha256sum -c -

appdir="$work/Remindear.AppDir"
mkdir -p "$appdir/usr/lib"
cp -a "$root/usr/." "$appdir/usr/"
sed 's|^Exec=.*|Exec=remindear|' build/remindear.desktop > "$appdir/remindear.desktop"
cp build/logo.svg "$appdir/remindear.svg"
ln -s remindear.svg "$appdir/.DirIcon"

# Use the host's GTK theme and bundle the less common indicator libraries.
for package in libayatana-appindicator3-1 libayatana-indicator3-7 libayatana-ido3-0.4-0 libdbusmenu-glib4 libdbusmenu-gtk3-4; do
    # Skip the legacy libappindicator3.so.1 alias provided by Ayatana.
    library=$(dpkg-query -L "$package" | grep -E '/lib(ayatana|dbusmenu)[^/]*\.so\.[0-9]+$')
    install -Dm644 "$library" "$appdir/usr/lib/${library##*/}"
    install -Dm644 "/usr/share/doc/$package/copyright" "$appdir/usr/share/doc/$package/copyright"
done
test -s "$appdir/usr/lib/libayatana-appindicator3.so.1"

cat > "$appdir/AppRun" <<'APPRUN'
#!/bin/sh
set -eu
export LD_LIBRARY_PATH="$APPDIR/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$APPDIR/usr/bin/remindear" "$@"
APPRUN
chmod 755 "$appdir/AppRun"
mksquashfs "$appdir" "$work/root.squashfs" -noappend -all-root -no-progress -comp gzip
cat "$runtime" "$work/root.squashfs" > "$image"
chmod 755 "$image"
# Validate the embedded filesystem even on hosts emulating a different CPU.
unsquashfs -no-progress -offset "$(stat -c %s "$runtime")" -d "$work/squashfs-root" "$image"
test -x "$work/squashfs-root/AppRun"
cmp "$root/usr/bin/remindear" "$work/squashfs-root/usr/bin/remindear"
