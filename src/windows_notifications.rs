use crate::Result;
use std::{fs, path::Path};
use windows_registry::CURRENT_USER;
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

pub const APP_ID: &str = "com.furkanalp.remindear";
const ICON: &[u8] = include_bytes!("../build/tray.png");

// Register per user at launch so the portable EXE works without an installer.
pub fn register() -> Result<()> {
    let dir = dirs::data_local_dir()
        .ok_or("Missing local application data directory")?
        .join("Remindear");
    let key = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
    register_assets(&key, &dir)?;

    let id: Vec<u16> = APP_ID.encode_utf16().chain([0]).collect();
    // The UTF-16 string is terminated and stays alive throughout the call.
    let status = unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    if status < 0 {
        return Err(format!("Cannot set Windows application ID (HRESULT {status:#x}).").into());
    }
    Ok(())
}

fn register_assets(key: &str, dir: &Path) -> Result<()> {
    let icon = dir.join("notification.png");
    if fs::read(&icon).as_deref().ok() != Some(ICON) {
        fs::create_dir_all(dir)?;
        fs::write(&icon, ICON)?;
    }
    let registration = CURRENT_USER.create(key)?;
    registration.set_string("DisplayName", "Remindear")?;
    registration.set_string(
        "IconUri",
        icon.to_str().ok_or("Invalid notification icon path")?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_and_repairs_notification_assets() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Remindear");
        let key = format!(r"Software\RemindearTest-{}", std::process::id());
        register_assets(&key, &path)?;
        let icon = path.join("notification.png");
        fs::write(&icon, b"outdated")?;
        register_assets(&key, &path)?;
        let registration = CURRENT_USER.open(&key)?;
        let name = registration.get_string("DisplayName")?;
        let uri = registration.get_string("IconUri")?;
        drop(registration);
        CURRENT_USER.remove_tree(&key)?;
        assert_eq!(name, "Remindear");
        assert_eq!(Path::new(&uri), icon);
        assert_eq!(fs::read(icon)?, ICON);
        Ok(())
    }
}
