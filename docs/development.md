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

To check the editor, open **Add reminder…** and type a title. Tab to the optional message and verify that the editor stays open. Press Enter to add the default 30-minute reminder. Edit it, select **Weekdays** and **09:00 – 18:00**, then switch both menus to **Custom…**. Check that weekdays and the chosen times carry over. Try deselecting all days and setting identical times. Saving should be disabled until both issues are fixed.

Try an overnight window from 22:17 to 02:03. Check the preview and confirm that saving and reopening preserves both minutes. Try changing a value and pressing Escape to cancel. Pause for 30 minutes and quit. After reopening, check the displayed deadline, then resume early and verify a fresh interval.

## GitHub Actions

- Branch pushes and pull requests run Clippy and tests on Linux, macOS and Windows. Linux also checks formatting and the desktop entry. A newer run on the same ref cancels superseded checks.
- [Build Remindear](https://github.com/furkanalptokac/remindear/actions/workflows/build.yml) → **Run workflow** builds the five package targets as downloadable workflow artifacts. Use this to try installers without publishing.
- Both workflows cache Rust dependencies. The Linux packaging jobs use Debian 12 caches separate from the Ubuntu checks. The macOS job uses an Intel runner to build the Universal package and verifies both CPU architectures.

## Publish a release

1. Push the version commit and check that all platform checks pass.
2. In **Releases**, choose **Draft a new release**. Select a commit that includes the workflow and a version tag such as `v0.3.0`. Keep the version in `Cargo.toml` and `Cargo.lock` in sync with the tag.
3. Select **Publish release**. This also works for a pre-release. Saving a draft or pushing a tag alone does not upload files.
4. Each target uploads its own files when ready. If a runner fails, use **Re-run failed jobs** on the release run. Previously successful targets stay available. Retrying a target replaces its matching files.
5. After all five targets finish, the checksum job compares the 14 built files with the SHA-256 digests on GitHub and attaches a versioned checksum file such as `Remindear-v0.3.0-SHA256SUMS.txt`. Check this job before announcing the full set of downloads.

Package names use the release version, including prerelease labels such as `v0.3.0-rc.1`. Local builds and builds without a recognized version tag use the version in `Cargo.toml`.

The upload jobs use the repository's built-in GitHub token with `contents: write`. They need a release that allows assets to be added after publication. With immutable releases enabled, download the artifacts from a manual run and attach them to the draft before publishing instead.
