use crate::schedule::Reminder;

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod native;

pub use native::{confirm, error};

pub fn edit(existing: Option<&Reminder>) -> Option<Reminder> {
    let caption = if existing.is_some() {
        "Edit reminder"
    } else {
        "Add reminder"
    };
    let mut fields = match existing {
        Some(r) => [r.title.clone(), r.message.clone(), r.minutes.to_string()],
        None => [String::new(), String::new(), "30".into()],
    };
    while native::form(caption, &mut fields) {
        let mut reminder = Reminder::new(
            &fields[0],
            &fields[1],
            fields[2].trim().parse().unwrap_or(0),
        );
        if let Err(reason) = reminder.validate() {
            error(reason);
            continue;
        }
        if let Some(old) = existing {
            reminder.enabled = old.enabled;
        }
        return Some(reminder);
    }
    None
}
