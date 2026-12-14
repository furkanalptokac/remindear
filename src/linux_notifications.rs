use notify_rust::{Hint, Notification};
use std::{fs, io::Write, path::Path};

const DESKTOP_ID: &str = "remindear";
const INSTALLED_ICON: &str = "/usr/share/icons/hicolor/scalable/apps/remindear.svg";
const PNG: &[u8] = include_bytes!("../build/tray.png");

pub fn configure(notification: &mut Notification) {
    let cache = dirs::cache_dir();
    set_identity(notification, Path::new(INSTALLED_ICON), cache.as_deref());
}

fn set_identity(notification: &mut Notification, installed_icon: &Path, cache: Option<&Path>) {
    // Plasma resolves the application header from the desktop entry. Other
    // notification servers may use only the app_icon argument.
    notification
        .hint(Hint::DesktopEntry(DESKTOP_ID.into()))
        .icon(DESKTOP_ID);

    // AppImage and standalone binaries may have no host icon theme entry.
    // Keep the icon available in history even after the AppImage unmounts.
    if !installed_icon.is_file()
        && let Some(path) = cache.and_then(cached_icon)
    {
        notification.icon(&path);
    }
}

fn cached_icon(cache: &Path) -> Option<String> {
    let dir = cache.join("Remindear");
    let path = dir.join("notification.png");
    if fs::read(&path).as_deref().ok() != Some(PNG) {
        fs::create_dir_all(&dir).ok()?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).ok()?;
        tmp.write_all(PNG).ok()?;
        tmp.persist(&path).ok()?;
    }
    path.to_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_identity_matches_the_desktop_file() {
        let mut notification = Notification::new();
        let dir = tempfile::tempdir().unwrap();
        set_identity(
            &mut notification,
            Path::new("build/logo.svg"),
            Some(dir.path()),
        );
        let desktop = include_str!("../build/remindear.desktop");
        assert!(
            desktop
                .lines()
                .any(|line| line == format!("Icon={}", notification.icon))
        );
        assert!(
            notification
                .hints
                .contains(&Hint::DesktopEntry("remindear".into()))
        );
    }

    #[test]
    fn portable_uses_cached_png_and_falls_back_to_icon_name() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.svg");
        let mut notification = Notification::new();
        set_identity(&mut notification, &missing, Some(dir.path()));
        assert_eq!(fs::read(&notification.icon).unwrap(), PNG);
        set_identity(&mut notification, &missing, None);
        assert_eq!(notification.icon, DESKTOP_ID);
    }
}
