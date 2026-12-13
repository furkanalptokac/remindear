use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::Path,
    time::{Duration, SystemTime},
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reminder {
    pub title: String,
    pub message: String,
    pub minutes: u32,
    pub enabled: bool,
    #[serde(skip)]
    pub next: Option<SystemTime>,
}

impl Reminder {
    pub fn new(title: &str, message: &str, minutes: u32) -> Self {
        Self {
            title: title.trim().into(),
            message: message.trim().into(),
            minutes,
            enabled: true,
            next: None,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.title.trim().is_empty() || self.title.encode_utf16().count() > 80 {
            return Err("Enter a title up to 80 characters long.");
        }
        if self.message.encode_utf16().count() > 500 {
            return Err("Enter a message of up to 500 characters.");
        }
        if self
            .title
            .chars()
            .chain(self.message.chars())
            .any(char::is_control)
        {
            return Err("Use one line for each field.");
        }
        if !(1..=10080).contains(&self.minutes) {
            return Err("Enter a whole number of minutes from 1 to 10080 (one week).");
        }
        Ok(())
    }

    fn restart(&mut self, now: SystemTime) {
        self.next = self
            .enabled
            .then(|| now + Duration::from_mins(self.minutes.into()));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Schedule {
    pub reminders: Vec<Reminder>,
    pub paused: bool,
}

impl Default for Schedule {
    fn default() -> Self {
        let mut reminders = vec![
            Reminder::new("Drink water", "Time for a glass of water.", 30),
            Reminder::new(
                "Rest your eyes",
                "Look away from the screen for a moment.",
                20,
            ),
            Reminder::new("Stand up", "Take a short walk and stretch.", 60),
        ];
        for reminder in &mut reminders {
            reminder.enabled = false;
        }
        Self {
            reminders,
            paused: false,
        }
    }
}

pub enum Change {
    Save(Option<usize>, Reminder),
    Delete(usize),
    Toggle(usize),
    Snooze(usize, u64),
    Pause,
}

impl Schedule {
    pub fn load(path: &Path, now: SystemTime) -> io::Result<Self> {
        let mut schedule: Self = match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e),
        };
        for reminder in &mut schedule.reminders {
            reminder.validate().map_err(io::Error::other)?;
            reminder.restart(now);
        }
        Ok(schedule)
    }

    // Only publish a change to the scheduler after the file was replaced successfully.
    pub fn commit(&mut self, path: &Path, change: Change, now: SystemTime) -> io::Result<()> {
        if let Change::Snooze(index, minutes) = change {
            let reminder = &mut self.reminders[index];
            if let Some(next) = &mut reminder.next {
                *next += Duration::from_mins(minutes);
            }
            return Ok(());
        }
        let mut updated = self.clone();
        updated.apply(change, now);
        let mut file = NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer_pretty(&mut file, &updated)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        *self = updated;
        Ok(())
    }

    fn apply(&mut self, change: Change, now: SystemTime) {
        match change {
            Change::Save(index, mut reminder) => {
                reminder.restart(now);
                match index {
                    Some(i) => self.reminders[i] = reminder,
                    None => self.reminders.push(reminder),
                }
            }
            Change::Delete(i) => {
                self.reminders.remove(i);
            }
            Change::Toggle(i) => {
                let r = &mut self.reminders[i];
                r.enabled = !r.enabled;
                r.restart(now);
            }
            Change::Pause => {
                self.paused = !self.paused;
                if !self.paused {
                    for r in &mut self.reminders {
                        r.restart(now);
                    }
                }
            }
            Change::Snooze(..) => unreachable!(),
        }
    }

    pub fn delay(&self, now: SystemTime) -> Option<Duration> {
        if self.paused {
            return None;
        }
        self.reminders
            .iter()
            .filter_map(|r| r.next)
            .min()
            .map(|t| t.duration_since(now).unwrap_or_default())
    }

    // Never replay missed intervals after suspend or a large jump in wall time.
    pub fn advance(&mut self, now: SystemTime) -> Vec<(String, String)> {
        let mut due = vec![];
        if !self.paused {
            for r in &mut self.reminders {
                if let Some(next) = r.next
                    && let Ok(late) = now.duration_since(next)
                {
                    if late < Duration::from_secs(30) {
                        due.push((r.title.clone(), r.message.clone()));
                    }
                    r.restart(now);
                }
            }
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH as START;

    fn at(min: u64) -> SystemTime {
        START + Duration::from_mins(min)
    }

    #[test]
    fn first_run_is_quiet_and_waits_for_earliest_enabled_reminder() {
        let mut s = Schedule::default();
        assert_eq!(s.delay(START), None);
        s.apply(Change::Toggle(0), START);
        s.apply(Change::Toggle(1), START);
        assert_eq!(s.delay(at(10)), Some(Duration::from_mins(10)));
        assert_eq!(s.advance(at(20))[0].0, "Rest your eyes");
        assert!(s.advance(at(20)).is_empty());
        assert_eq!(s.delay(at(20)), Some(Duration::from_mins(10)));
    }

    #[test]
    fn editing_replaces_the_timer_and_sleep_skips_missed_intervals() {
        let mut s = Schedule::default();
        s.apply(Change::Toggle(0), START);
        s.apply(Change::Save(Some(0), Reminder::new("Break", "", 10)), at(5));
        assert_eq!(s.advance(at(15)).len(), 1);
        assert!(s.advance(at(180)).is_empty());
        assert_eq!(s.delay(at(180)), Some(Duration::from_mins(10)));
        assert_eq!(s.advance(at(190)).len(), 1);
        s.apply(Change::Delete(0), at(190));
        assert_eq!(s.delay(at(190)), None);
    }

    #[test]
    fn simultaneous_reminders_fire_once_each() {
        let mut s = Schedule::default();
        s.apply(Change::Toggle(0), START);
        s.apply(Change::Toggle(2), START);
        assert_eq!(s.advance(at(30)).len(), 1);
        assert_eq!(s.advance(at(60)).len(), 2);
        assert!(s.advance(at(60)).is_empty());
        assert_eq!(s.delay(at(60)), Some(Duration::from_mins(30)));
        s.apply(Change::Toggle(0), at(61));
        assert_eq!(s.delay(at(61)), Some(Duration::from_mins(59)));
    }

    #[test]
    fn paused_state_and_enabled_items_survive_relaunch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut s = Schedule::default();
        s.commit(&path, Change::Toggle(1), START).unwrap();
        s.commit(&path, Change::Pause, START).unwrap();
        let mut reopened = Schedule::load(&path, at(20)).unwrap();
        assert_eq!(reopened.delay(at(20)), None);
        reopened.apply(Change::Pause, at(25));
        assert_eq!(reopened.delay(at(25)), Some(Duration::from_mins(20)));
    }

    #[test]
    fn pause_and_resume_preserve_disabled_items() {
        let mut s = Schedule::default();
        s.apply(Change::Toggle(0), START);
        s.apply(Change::Pause, at(10));
        assert!(s.advance(at(30)).is_empty());
        assert_eq!(s.delay(at(35)), None);
        s.apply(Change::Pause, at(40));
        assert_eq!(s.delay(at(40)), Some(Duration::from_mins(30)));
        assert!(s.reminders[1].next.is_none());
    }

    #[test]
    fn round_trip_preserves_text_but_not_temporary_snooze() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut s = Schedule::load(&path, START).unwrap();
        s.commit(
            &path,
            Change::Save(None, Reminder::new("Mola", "Çay iç", 5)),
            START,
        )
        .unwrap();
        s.commit(&path, Change::Snooze(3, 10), START).unwrap();
        assert_eq!(s.delay(START), Some(Duration::from_mins(15)));
        let loaded = Schedule::load(&path, START).unwrap();
        assert_eq!(loaded.reminders[3].message, "Çay iç");
        assert_eq!(loaded.delay(START), Some(Duration::from_mins(5)));
        s.commit(&path, Change::Delete(3), START).unwrap();
        assert_eq!(Schedule::load(&path, START).unwrap().reminders.len(), 3);
    }

    #[test]
    fn failed_write_leaves_schedule_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Schedule::default();
        assert!(
            s.commit(
                &dir.path().join("missing/config.json"),
                Change::Pause,
                START
            )
            .is_err()
        );
        assert!(!s.paused);
    }

    #[test]
    fn rejects_invalid_input_and_corrupt_settings() {
        assert!(Reminder::new(" ", "", 5).validate().is_err());
        assert!(Reminder::new("Title", "", 0).validate().is_err());
        assert!(Reminder::new("Title", "", 10081).validate().is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, "{").unwrap();
        assert!(Schedule::load(&path, START).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "{");
    }
}
