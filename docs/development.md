# Developing [Remindear](../README.md)

## Build locally

Use a current stable Rust toolchain with Cargo. The build uses the checked-in `Cargo.lock`.

### macOS

Install Xcode Command Line Tools, then run the following commands.

```sh
scripts/package-macos.sh
open release/Remindear.app
```

Use the app bundle for notifications. Running the bare executable with Cargo lacks the bundle identity macOS needs. The script builds for the host architecture by default. To also create a universal disk image, run the following commands.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
scripts/package-macos.sh --universal
```

### Windows

Install the MSVC Rust toolchain, Visual Studio Build Tools with C++ support, and the Windows SDK. Build on Windows so the resource compiler embeds the editor dialog and icon.

```powershell
cargo build --locked --release
.\target\release\remindear.exe
```

Both the installer and portable builds register the per-user notification identity `com.furkanalp.remindear` at launch. To check it, choose **Test notification**, then enable a one-minute reminder. Both notifications should show **Remindear** and the cockatiel icon. Check that Windows lists Remindear under **Settings → System → Notifications**.

### Linux

On Debian or Ubuntu, install the build dependencies and run the app as your normal user.

```sh
sudo apt-get install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
cargo build --locked --release
./target/release/remindear
```

On Fedora, install `gcc gtk3-devel libayatana-appindicator-gtk3-devel libxdo-devel pkgconf-pkg-config` with DNF and run the same Cargo commands.

To build all four Linux formats, use a native x86_64 or aarch64 Debian 12 environment. Install `dpkg-dev rpm squashfs-tools curl` alongside the build dependencies and run `scripts/package-linux.sh`. The script verifies the SHA-256 digest of the pinned [AppImage runtime](https://github.com/AppImage/type2-runtime/releases/tag/20251108). Set `APPIMAGE_RUNTIME` to an already downloaded runtime for offline packaging.

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

To smoke-test a build, add a one-minute reminder, check that it fires once, snooze it, pause and resume, then quit and reopen. Verify that the settings survive and a second launch leaves only one tray icon.

## Publish a release

1. Use [Build Remindear](https://github.com/furkanalptokac/remindear/actions/workflows/build.yml) → **Run workflow** to check a branch without publishing. Branch pushes and pull requests also build the installers and portable archives.
2. In **Releases**, choose **Draft a new release**. Select a commit that includes the workflow and a version tag such as `v0.2.0`. Keep the version in `Cargo.toml` and `Cargo.lock` in sync with the tag.
3. Select **Publish release**. This also works for a pre-release. Saving a draft or pushing a tag alone does not upload files.
4. Once all five builds pass, the workflow verifies all 14 packages and uploads them with a versioned checksum file such as `Remindear-v0.2.0-SHA256SUMS.txt`. Re-running the workflow for that event replaces files with the same names.

Package names use the release version, including prerelease labels such as `v0.3.0-rc.1`. Local builds and builds without a recognized version tag use the version in `Cargo.toml`.

The upload job uses the repository's built-in GitHub token with `contents: write`. It needs a release that allows assets to be added after publication. With immutable releases enabled, download the artifacts from a manual run and attach them to the draft before publishing instead.
