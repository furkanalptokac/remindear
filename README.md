<p align="center">
  <img src="build/logo.svg" width="120" height="120" alt="Remindear cockatiel">
</p>

<h1 align="center">Remindear</h1>

<p align="center">
  Recurring reminders from your menu bar or system tray.<br>
  Built in Rust for Windows, macOS and Linux.
</p>

<p align="center">
  <a href="https://github.com/furkanalptokac/remindear/releases"><strong>Download Remindear</strong></a>
  &nbsp;·&nbsp; <a href="#your-first-reminder">Quick start</a>
  &nbsp;·&nbsp; <a href="docs/development.md">Build from source</a>
  &nbsp;·&nbsp; <a href="LICENSE">MIT license</a>
</p>

<p align="center">
  <a href="https://github.com/furkanalptokac/remindear/actions/workflows/build.yml"><img src="https://github.com/furkanalptokac/remindear/actions/workflows/build.yml/badge.svg?branch=main" alt="Build status on main"></a>
</p>

Set a reminder to rest your eyes every 20 minutes, refill your glass every half hour, or take a walk between meetings. Click the cockatiel to see what's due next, snooze one reminder, or pause them all.

Remindear uses native menus and desktop notifications. Its timer sleeps until a reminder is due or you change the schedule. Everything stays on your computer and works offline, without an account or a bundled browser.

## Install

Open [Releases](https://github.com/furkanalptokac/remindear/releases) and expand **Assets** for the version you want. Quit any running copy before upgrading.

| System | Choose the file ending in | How to install |
| --- | --- | --- |
| Windows | `Windows-x64-Setup.exe` or `Windows-arm64-Setup.exe` | Run the installer, then open Remindear from Start. Choose `Portable.zip` to run it from an extracted folder. |
| macOS | `macOS-Universal.dmg` | Drag Remindear into Applications. The same app runs on Intel and Apple Silicon. |
| Debian / Ubuntu | `.deb` | Install with APT. |
| Fedora | `.rpm` | Install with DNF. |
| Other Linux desktops | `.AppImage` | Make the file executable and run it. |

Choose **x64** for 64-bit Intel or AMD processors (`x86_64`, `amd64`) and **arm64** for 64-bit ARM processors (`aarch64`). On Linux, run `uname -m` to check.

> [!NOTE]
> The Windows installer is unsigned. The macOS app is ad-hoc signed and has no Apple notarization. Your system may warn you or block the first launch.

<details>
<summary><strong>Linux installation commands and dependencies</strong></summary>

In your download directory, set the filename prefix to match your version and architecture. Run only the commands for your package.

```sh
base=Remindear-v0.2.0-Linux-x64

# Debian / Ubuntu
sudo apt install "./$base.deb"

# Fedora
sudo dnf install "./$base.rpm"

# AppImage
chmod +x "$base.AppImage"
"./$base.AppImage"
```

Linux builds require a glibc-based desktop with GTK 3 and a notification daemon. GNOME users may need the [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/) to see the tray icon.

The AppImage includes the indicator libraries. If FUSE is unavailable, run `"./$base.AppImage" --appimage-extract-and-run`. The `.tar.gz` archive contains the executable and license and needs Ayatana AppIndicator or AppIndicator for GTK 3 installed on the system.

</details>

## Your first reminder

1. Open Remindear. Look for the cockatiel in the macOS menu bar, Windows notification area or Linux system tray.
2. Choose **Test notification** and allow notifications if prompted.
3. Choose **Rest your eyes → Enabled**. Your first reminder will arrive in 20 minutes. Open the same menu to see the next scheduled time.

All three examples start switched off. To create your own, choose **Add reminder…**, enter a title, an optional message and a repeat interval from 1 to 10,080 minutes (one week). Choose **Save** to start the timer.

| When you want to… | Choose |
| --- | --- |
| Finish a call before taking a break | **Snooze** to add 5, 10, 15, 30 or 60 minutes to the next alert. |
| Change one reminder | **Edit…** to save changes and restart its interval. A disabled reminder stays disabled. |
| Stop notifications for a while | **Pause all**, then **Resume all** to start fresh intervals. Your enabled reminders and pause setting survive a restart. |
| Start Remindear when you sign in | **Launch at startup** after moving the app to its permanent location. Turn it off before moving or uninstalling the app. |

Remindear sends notifications while it is running. It skips alerts that are more than 30 seconds late, so you won't get a backlog after sleep. Reopening the app starts fresh intervals and clears snoozes.

## Settings and backups

Remindear saves your reminders and pause setting in a local JSON file. Quit the app before copying, restoring or editing it. If the file is invalid, Remindear reports the error and leaves it untouched.

| Platform | Settings file |
| --- | --- |
| Windows | `%APPDATA%\Remindear\reminders.json` |
| macOS | `~/Library/Application Support/Remindear/reminders.json` |
| Linux | `$XDG_CONFIG_HOME/Remindear/reminders.json` or `~/.config/Remindear/reminders.json` |

## Development

See the [developer guide](docs/development.md) for platform dependencies, local builds, tests and release packaging. The [GitHub Actions workflow](.github/workflows/build.yml) builds 14 packages across five targets and attaches them with SHA-256 checksums when a release is published.

Distributed under the [MIT license](LICENSE).
