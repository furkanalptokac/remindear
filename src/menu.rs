use crate::{
    Result,
    schedule::{Pause, Reminder, Schedule},
};
use chrono::{DateTime, Local};
use std::collections::HashMap;
use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};

#[derive(Clone, Copy)]
pub enum Action {
    Edit(Option<usize>),
    Delete(usize),
    Toggle(usize),
    Snooze(usize, u64),
    Pause(Pause),
    Startup,
    Test,
    Quit,
}

#[derive(Default)]
pub struct Actions {
    pub commands: HashMap<MenuId, Action>,
    times: Vec<MenuItem>,
}

fn next_text(reminder: &Reminder, paused: bool) -> String {
    match reminder.next {
        None => "Off".into(),
        Some(_) if paused => "Paused".into(),
        Some(time) => format!(
            "Next at {}",
            DateTime::<Local>::from(time).format("%a %H:%M")
        ),
    }
}

impl Actions {
    fn item(&mut self, text: &str, action: Action) -> MenuItem {
        let item = MenuItem::new(text, true, None);
        self.commands.insert(item.id().clone(), action);
        item
    }

    fn check(&mut self, text: &str, value: bool, action: Action) -> CheckMenuItem {
        let item = CheckMenuItem::new(text, true, value, None);
        self.commands.insert(item.id().clone(), action);
        item
    }

    pub fn update_times(&self, schedule: &Schedule) {
        for (item, reminder) in self.times.iter().zip(&schedule.reminders) {
            item.set_text(next_text(reminder, schedule.is_paused()));
        }
    }

    pub fn build(schedule: &Schedule, startup: bool) -> Result<(Menu, Self)> {
        let menu = Menu::new();
        let mut actions = Self::default();
        let header = match schedule.pause_until {
            Some(end) => format!(
                "Remindear  ·  Paused until {}",
                end.with_timezone(&Local).format("%a %H:%M")
            ),
            None if schedule.is_paused() => "Remindear  ·  Paused".into(),
            None => "Remindear".into(),
        };
        menu.append(&MenuItem::new(header, false, None))?;
        for (i, r) in schedule.reminders.iter().enumerate() {
            let mark = if r.enabled { "✓" } else { "○" };
            let title = r.title.replace('&', "&&");
            let sub = Submenu::new(format!("{mark}  {title}    {} min", r.minutes), true);
            let next = MenuItem::new(next_text(r, schedule.is_paused()), false, None);
            sub.append(&next)?;
            actions.times.push(next);
            sub.append(&actions.check("Enabled", r.enabled, Action::Toggle(i)))?;
            let snooze = Submenu::new("Snooze", r.enabled && !schedule.is_paused());
            for mins in [5, 10, 15, 30, 60] {
                snooze.append(&actions.item(&format!("+{mins} min"), Action::Snooze(i, mins)))?;
            }
            sub.append(&snooze)?;
            sub.append(&PredefinedMenuItem::separator())?;
            sub.append(&actions.item("Edit…", Action::Edit(Some(i))))?;
            sub.append(&actions.item("Delete…", Action::Delete(i)))?;
            menu.append(&sub)?;
        }
        if !schedule.reminders.is_empty() {
            menu.append(&PredefinedMenuItem::separator())?;
        }
        menu.append(&actions.item("Add reminder…", Action::Edit(None)))?;
        if schedule.is_paused() {
            menu.append(&actions.item("Resume all", Action::Pause(Pause::Resume)))?;
        } else if !schedule.reminders.is_empty() {
            let pause = Submenu::new("Pause all", true);
            for (label, mode) in [
                ("30 minutes", Pause::Minutes(30)),
                ("1 hour", Pause::Minutes(60)),
                ("Until tomorrow (00:00)", Pause::Tomorrow),
                ("Until I resume", Pause::Indefinite),
            ] {
                pause.append(&actions.item(label, Action::Pause(mode)))?;
            }
            menu.append(&pause)?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&actions.item("Test notification", Action::Test))?;
        menu.append(&actions.check("Launch at startup", startup, Action::Startup))?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&actions.item("Quit Remindear", Action::Quit))?;
        Ok((menu, actions))
    }
}

#[cfg(target_os = "macos")]
pub fn editing_shortcuts() -> Result<Menu> {
    let menu = Menu::new();
    let edit = Submenu::new("Edit", true);
    edit.append_items(&[
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ])?;
    menu.append(&Submenu::new("Remindear", true))?;
    menu.append(&edit)?;
    menu.init_for_nsapp();
    Ok(menu)
}
