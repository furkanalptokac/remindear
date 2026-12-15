use crate::availability::{self, Availability};
use chrono::{DateTime, Utc};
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
    #[serde(default)]
    pub active: Availability,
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
            active: Availability::default(),
            next: None,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.title.trim().is_empty() {
            return Err("Enter a title.");
        }
        self.validate_draft()
    }

    pub fn validate_draft(&self) -> Result<(), &'static str> {
        if self.title.encode_utf16().count() > 80 {
            return Err("Title limit is 80 characters.");
        }
        if self.message.encode_utf16().count() > 500 {
            return Err("Message limit is 500 characters.");
        }
        if self
            .title
            .chars()
            .chain(self.message.chars())
            .any(char::is_control)
        {
            return Err("Use one line per field.");
        }
        if !(1..=10080).contains(&self.minutes) {
            return Err("Choose 1 minute to 7 days.");
        }
        self.active.validate()
    }

    pub fn next_from(&self, now: SystemTime) -> SystemTime {
        self.active
            .next_allowed(now + Duration::from_mins(self.minutes.into()))
    }

    fn restart(&mut self, now: SystemTime) {
        self.next = self.enabled.then(|| self.next_from(now));
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Schedule {
    pub reminders: Vec<Reminder>,
    // The old boolean continues to mean an indefinite pause.
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_until: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy)]
pub enum Pause {
    Indefinite,
    Minutes(u64),
    Tomorrow,
    Resume,
}

pub enum Change {
    Save(Option<usize>, Reminder),
    Delete(usize),
    Toggle(usize),
    Snooze(usize, u64),
    Pause(Pause),
}

impl Schedule {
    pub fn load(path: &Path, now: SystemTime) -> io::Result<Self> {
        let mut schedule: Self = match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e),
        };
        if schedule.paused
            || schedule
                .pause_until
                .is_some_and(|t| t <= DateTime::<Utc>::from(now))
        {
            schedule.pause_until = None;
        }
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
                *next = reminder
                    .active
                    .next_allowed(*next + Duration::from_mins(minutes));
            }
            return Ok(());
        }
        if let Change::Save(_, reminder) = &change {
            reminder.validate().map_err(io::Error::other)?;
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
            Change::Pause(mode) => {
                self.paused = matches!(mode, Pause::Indefinite);
                self.pause_until = match mode {
                    Pause::Minutes(n) => Some((now + Duration::from_mins(n)).into()),
                    Pause::Tomorrow => Some(availability::tomorrow(now).into()),
                    Pause::Indefinite | Pause::Resume => None,
                };
                if matches!(mode, Pause::Resume) {
                    for r in &mut self.reminders {
                        r.restart(now);
                    }
                }
            }
            Change::Snooze(..) => unreachable!(),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused || self.pause_until.is_some()
    }

    pub fn delay(&self, now: SystemTime) -> Option<Duration> {
        if let Some(until) = self.pause_until {
            return Some(
                SystemTime::from(until)
                    .duration_since(now)
                    .unwrap_or_default(),
            );
        }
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
        if let Some(until) = self.pause_until {
            if DateTime::<Utc>::from(now) >= until {
                self.apply(Change::Pause(Pause::Resume), now);
            }
            return due;
        }
        if !self.paused {
            for r in &mut self.reminders {
                if let Some(next) = r.next
                    && let Ok(late) = now.duration_since(next)
                {
                    if late < Duration::from_secs(30) && r.active.allows(now) {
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
    fn first_run_starts_empty_and_waits_for_the_first_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reminders.json");
        let mut s = Schedule::load(&path, START).unwrap();
        assert!(s.reminders.is_empty());
        assert!(!s.is_paused());
        assert_eq!(s.delay(START), None);
        assert!(!path.exists());
        s.commit(
            &path,
            Change::Save(None, Reminder::new("Walk", "", 30)),
            START,
        )
        .unwrap();
        assert_eq!(s.delay(START), Some(Duration::from_mins(30)));
        let reopened = Schedule::load(&path, START).unwrap();
        assert_eq!(reopened.reminders.len(), 1);
        assert_eq!(reopened.reminders[0].title, "Walk");
    }

    #[test]
    fn waits_for_earliest_enabled_reminder() {
        let mut s = Schedule::default();
        s.apply(Change::Save(None, Reminder::new("Walk", "", 30)), START);
        s.apply(Change::Save(None, Reminder::new("Break", "", 20)), START);
        assert_eq!(s.delay(at(10)), Some(Duration::from_mins(10)));
        assert_eq!(s.advance(at(20))[0].0, "Break");
        assert!(s.advance(at(20)).is_empty());
        assert_eq!(s.delay(at(20)), Some(Duration::from_mins(10)));
    }

    #[test]
    fn editing_replaces_the_timer_and_sleep_skips_missed_intervals() {
        let mut s = Schedule::default();
        s.apply(Change::Save(None, Reminder::new("Walk", "", 30)), START);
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
        s.apply(Change::Save(None, Reminder::new("Walk", "", 30)), START);
        s.apply(Change::Save(None, Reminder::new("Break", "", 60)), START);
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
        s.commit(
            &path,
            Change::Save(None, Reminder::new("Break", "", 20)),
            START,
        )
        .unwrap();
        s.commit(&path, Change::Pause(Pause::Indefinite), START)
            .unwrap();
        let mut reopened = Schedule::load(&path, at(20)).unwrap();
        assert_eq!(reopened.delay(at(20)), None);
        reopened.apply(Change::Pause(Pause::Resume), at(25));
        assert_eq!(reopened.delay(at(25)), Some(Duration::from_mins(20)));
    }

    #[test]
    fn pause_and_resume_preserve_disabled_items() {
        let mut s = Schedule::default();
        s.apply(Change::Save(None, Reminder::new("Walk", "", 30)), START);
        s.apply(Change::Save(None, Reminder::new("Break", "", 20)), START);
        s.apply(Change::Toggle(1), START);
        s.apply(Change::Pause(Pause::Indefinite), at(10));
        assert!(s.advance(at(30)).is_empty());
        assert_eq!(s.delay(at(35)), None);
        s.apply(Change::Pause(Pause::Resume), at(40));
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
        s.commit(&path, Change::Snooze(0, 10), START).unwrap();
        assert_eq!(s.delay(START), Some(Duration::from_mins(15)));
        let loaded = Schedule::load(&path, START).unwrap();
        assert_eq!(loaded.reminders[0].message, "Çay iç");
        assert_eq!(loaded.delay(START), Some(Duration::from_mins(5)));
        s.commit(&path, Change::Delete(0), START).unwrap();
        assert!(Schedule::load(&path, START).unwrap().reminders.is_empty());
    }

    #[test]
    fn failed_write_leaves_schedule_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Schedule::default();
        assert!(
            s.commit(
                &dir.path().join("missing/config.json"),
                Change::Pause(Pause::Indefinite),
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

    fn local(day: u32, hour: u32, min: u32) -> SystemTime {
        use chrono::{Local, TimeZone};
        // 5 January 2026 is a Monday.
        Local
            .with_ymd_and_hms(2026, 1, day, hour, min, 0)
            .single()
            .unwrap()
            .into()
    }

    fn workday() -> Reminder {
        use crate::availability::Hours;
        use chrono::NaiveTime;
        let mut r = Reminder::new("Walk", "", 30);
        r.active.days = [true, true, true, true, true, false, false];
        r.active.hours = Some(Hours {
            start: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            end: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
        });
        r
    }

    #[test]
    fn workday_skips_weekend_and_fires_once_at_opening() {
        let mut s = Schedule::default();
        let friday = local(9, 17, 30);
        let monday = local(12, 9, 0);
        s.apply(Change::Save(None, workday()), friday);
        assert_eq!(s.reminders[0].next, Some(monday));
        assert_eq!(
            s.delay(friday),
            Some(monday.duration_since(friday).unwrap())
        );
        assert!(s.advance(local(10, 12, 0)).is_empty());
        assert_eq!(s.advance(monday).len(), 1);
        assert!(s.advance(monday).is_empty());
        assert_eq!(s.reminders[0].next, Some(local(12, 9, 30)));
    }

    #[test]
    fn snooze_and_late_delivery_cannot_escape_active_hours() {
        let mut s = Schedule::default();
        let friday = local(9, 17, 25);
        s.apply(Change::Save(None, workday()), friday);
        s.commit(Path::new("unused"), Change::Snooze(0, 5), friday)
            .unwrap();
        assert_eq!(s.reminders[0].next, Some(local(12, 9, 0)));
        let before_close = local(9, 18, 0) - Duration::from_secs(5);
        s.reminders[0].next = Some(before_close);
        assert!(s.advance(local(9, 18, 0)).is_empty());
        assert_eq!(s.reminders[0].next, Some(local(12, 9, 0)));
    }

    #[test]
    fn overnight_window_belongs_to_selected_start_day() {
        let mut r = workday();
        let hours = r.active.hours.as_mut().unwrap();
        std::mem::swap(&mut hours.start, &mut hours.end);
        assert!(r.active.allows(local(9, 18, 0)));
        assert!(r.active.allows(local(10, 8, 59)));
        assert!(!r.active.allows(local(10, 9, 0)));
        assert!(!r.active.allows(local(12, 8, 59)));
        assert_eq!(r.active.next_allowed(local(10, 9, 0)), local(12, 18, 0));
        r.active.hours = None;
        assert_eq!(r.active.next_allowed(local(10, 9, 0)), local(12, 0, 0));
    }

    #[test]
    fn old_settings_default_to_every_day_and_round_trip_new_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.json");
        fs::write(&path, r#"{"paused":false,"reminders":[{"title":"Old","message":"","minutes":1,"enabled":true}]}"#).unwrap();
        let mut s = Schedule::load(&path, START).unwrap();
        assert_eq!(s.reminders[0].active, Availability::default());
        assert_eq!(s.delay(START), Some(Duration::from_mins(1)));
        s.commit(&path, Change::Save(Some(0), workday()), START)
            .unwrap();
        assert_eq!(
            Schedule::load(&path, START).unwrap().reminders[0].active,
            workday().active
        );
        let mut invalid = workday();
        invalid.active.days.fill(false);
        assert!(
            s.commit(&path, Change::Save(Some(0), invalid), START)
                .is_err()
        );
        assert_eq!(s.reminders[0].active, workday().active);
    }

    #[test]
    fn timed_pause_survives_restart_and_resumes_without_a_backlog() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut s = Schedule::default();
        s.commit(
            &path,
            Change::Save(None, Reminder::new("Break", "", 20)),
            START,
        )
        .unwrap();
        s.commit(&path, Change::Pause(Pause::Minutes(30)), START)
            .unwrap();
        let mut reopened = Schedule::load(&path, at(10)).unwrap();
        assert_eq!(reopened.delay(at(10)), Some(Duration::from_mins(20)));
        assert!(reopened.advance(at(29)).is_empty());
        assert!(reopened.is_paused());
        assert!(reopened.advance(at(30)).is_empty());
        assert!(!reopened.is_paused());
        assert_eq!(reopened.advance(at(50)).len(), 1);
        let expired = Schedule::load(&path, at(70)).unwrap();
        assert!(!expired.is_paused());
        assert_eq!(expired.delay(at(70)), Some(Duration::from_mins(20)));
        assert!(s.advance(at(90)).is_empty());
        assert_eq!(s.delay(at(90)), Some(Duration::from_mins(20)));
    }

    #[test]
    fn pause_until_tomorrow_uses_local_midnight_and_can_end_early() {
        let mut s = Schedule::default();
        let now = local(9, 23, 50);
        s.apply(Change::Pause(Pause::Tomorrow), now);
        assert_eq!(s.delay(now), Some(Duration::from_mins(10)));
        assert!(s.advance(local(10, 0, 0)).is_empty());
        assert!(!s.is_paused());
        assert_eq!(s.delay(local(10, 0, 0)), None);
        s.apply(Change::Save(None, Reminder::new("Break", "", 20)), now);
        s.apply(Change::Pause(Pause::Minutes(60)), now);
        s.apply(Change::Pause(Pause::Resume), now);
        assert!(!s.is_paused());
        assert_eq!(s.delay(now), Some(Duration::from_mins(20)));
    }
}
