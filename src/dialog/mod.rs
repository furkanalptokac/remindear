use crate::{
    availability::{Availability, Hours},
    schedule::{Reminder, Schedule},
};
use chrono::{DateTime, Local, NaiveTime};
use std::{cell::Cell, time::SystemTime};

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod native;

pub use native::{confirm, error};

#[cfg(not(windows))]
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const UNITS: [&str; 3] = ["minutes", "hours", "days"];
const MINUTES: [u32; 3] = [1, 60, 1440];
const INTERVALS: [u32; 14] = [1, 5, 10, 15, 20, 25, 30, 45, 60, 90, 120, 180, 240, 1440];
const DAY_SETS: [[bool; 7]; 3] = [
    [true; 7],
    [true, true, true, true, true, false, false],
    [false, false, false, false, false, true, true],
];

const fn range(start: u32, end: u32) -> Hours {
    Hours {
        start: NaiveTime::from_hms_opt(start, 0, 0).unwrap(),
        end: NaiveTime::from_hms_opt(end, 0, 0).unwrap(),
    }
}

const HOUR_SETS: [Option<Hours>; 4] = [
    None,
    Some(range(8, 17)),
    Some(range(9, 17)),
    Some(range(9, 18)),
];

const REPEAT: usize = 0;
const ON_DAYS: usize = 1;
const HOURS: usize = 2;
#[cfg(not(windows))]
const LABELS: [&str; 3] = ["Repeat every", "Days", "Active hours"];

fn menus() -> [Vec<String>; 3] {
    let mut intervals = INTERVALS
        .map(|m| match m {
            1 => "1 minute".into(),
            60 => "1 hour".into(),
            1440 => "1 day".into(),
            m if m % 60 == 0 => format!("{} hours", m / 60),
            m => format!("{m} minutes"),
        })
        .to_vec();
    intervals.push("Custom…".into());
    let days = ["Every day", "Weekdays", "Weekends", "Custom…"]
        .map(String::from)
        .to_vec();
    let mut hours = HOUR_SETS
        .map(|range| match range {
            None => "All day".into(),
            Some(h) => format!("{} – {}", h.start.format("%H:%M"), h.end.format("%H:%M")),
        })
        .to_vec();
    hours.push("Custom…".into());
    [intervals, days, hours]
}

// The three menus share a last, expandable Custom item on every platform.
// Keep the custom controls intact when a preset temporarily hides them.
#[derive(Clone)]
struct Fields {
    title: String,
    message: String,
    selected: [usize; 3],
    amount: u32,
    unit: usize,
    days: [bool; 7],
    times: Hours,
}

fn selection<T: PartialEq>(presets: &[T], value: &T) -> usize {
    presets
        .iter()
        .position(|v| v == value)
        .unwrap_or(presets.len())
}

fn interval_parts(minutes: u32) -> (u32, usize) {
    let unit = MINUTES
        .iter()
        .rposition(|u| minutes.is_multiple_of(*u))
        .unwrap_or(0);
    (minutes / MINUTES[unit], unit)
}

impl Fields {
    fn new(r: &Reminder) -> Self {
        let (amount, unit) = interval_parts(r.minutes);
        Self {
            title: r.title.clone(),
            message: r.message.clone(),
            selected: [
                selection(&INTERVALS, &r.minutes),
                selection(&DAY_SETS, &r.active.days),
                selection(&HOUR_SETS, &r.active.hours),
            ],
            amount,
            unit,
            days: r.active.days,
            times: r.active.hours.unwrap_or(range(9, 18)),
        }
    }

    fn expanded(&self) -> [bool; 3] {
        [
            self.selected[REPEAT] == INTERVALS.len(),
            self.selected[ON_DAYS] == DAY_SETS.len(),
            self.selected[HOURS] == HOUR_SETS.len(),
        ]
    }

    fn reminder(&self, enabled: bool) -> Reminder {
        let minutes = INTERVALS
            .get(self.selected[REPEAT])
            .copied()
            .unwrap_or_else(|| self.amount.saturating_mul(MINUTES[self.unit]));
        let mut r = Reminder::new(&self.title, &self.message, minutes);
        r.enabled = enabled;
        r.active = Availability {
            days: DAY_SETS
                .get(self.selected[ON_DAYS])
                .copied()
                .unwrap_or(self.days),
            hours: HOUR_SETS
                .get(self.selected[HOURS])
                .copied()
                .unwrap_or(Some(self.times)),
        };
        r
    }
}

pub struct Editor {
    initial: Fields,
    editing: bool,
    enabled: bool,
    paused: bool,
    resume_at: Option<SystemTime>,
    last_preset: Cell<[Option<usize>; 3]>,
}

#[derive(Debug, PartialEq)]
enum Custom {
    Interval(u32, usize),
    Days([bool; 7]),
    Hours(Hours),
}

struct Feedback {
    text: String,
    error: bool,
    can_save: bool,
}

impl Editor {
    pub fn from_schedule(schedule: &Schedule, index: Option<usize>) -> Self {
        let mut editor = Self::new(index.map(|i| &schedule.reminders[i]), schedule.paused);
        editor.resume_at = schedule.pause_until.map(SystemTime::from);
        editor
    }

    fn new(existing: Option<&Reminder>, paused: bool) -> Self {
        let new = Reminder::new("", "", 30);
        let r = existing.unwrap_or(&new);
        let initial = Fields::new(r);
        let expanded = initial.expanded();
        Self {
            last_preset: Cell::new(std::array::from_fn(|i| {
                (!expanded[i]).then_some(initial.selected[i])
            })),
            initial,
            editing: existing.is_some(),
            enabled: r.enabled,
            paused,
            resume_at: None,
        }
    }

    // Seed Custom from the last preset on first use (e.g. Weekdays minus Friday).
    // After that, keep the user's custom choices when switching back and forth.
    fn customize(&self, fields: &Fields) -> Option<Custom> {
        let previous = self.last_preset.get();
        let expanded = fields.expanded();
        self.last_preset.set(std::array::from_fn(|i| {
            (previous[i].is_some() && !expanded[i]).then_some(fields.selected[i])
        }));
        let i = (0..3).find(|&i| previous[i].is_some() && expanded[i])?;
        let index = previous[i]?;
        Some(match i {
            REPEAT => {
                let (amount, unit) = interval_parts(INTERVALS[index]);
                Custom::Interval(amount, unit)
            }
            ON_DAYS => Custom::Days(DAY_SETS[index]),
            _ => Custom::Hours(HOUR_SETS[index].unwrap_or(range(9, 18))),
        })
    }

    fn caption(&self) -> &'static str {
        if self.editing {
            "Edit reminder"
        } else {
            "Add reminder"
        }
    }

    fn action(&self) -> &'static str {
        if self.editing { "Save" } else { "Add" }
    }

    fn feedback(&self, fields: &Fields, now: SystemTime) -> Feedback {
        let r = fields.reminder(self.enabled);
        let has_title = !r.title.is_empty();
        // Show the schedule immediately. An untouched title isn't an error.
        if let Err(reason) = r.validate_draft() {
            return Feedback {
                text: reason.into(),
                error: true,
                can_save: false,
            };
        }
        let text = if !r.enabled {
            "Reminder is off".into()
        } else if self.paused {
            "Reminders paused".into()
        } else {
            // Timed pauses restart the interval at the deadline. A pause may
            // expire while the user is editing, so don't freeze the preview.
            let base = self.resume_at.map_or(now, |until| until.max(now));
            let next = DateTime::<Local>::from(r.next_from(base));
            let today = DateTime::<Local>::from(now).date_naive();
            let format = match (next.date_naive() - today).num_days() {
                0 => "Next at %H:%M",
                1 => "Tomorrow at %H:%M",
                _ => "%a, %b %-d at %H:%M",
            };
            next.format(format).to_string()
        };
        Feedback {
            text,
            error: false,
            can_save: has_title,
        }
    }

    pub fn run(self) -> Option<Reminder> {
        let enabled = self.enabled;
        let fields = native::form(self)?;
        let r = fields.reminder(enabled);
        if let Err(reason) = r.validate() {
            error(reason);
            return None;
        }
        Some(r)
    }
}

#[cfg(not(target_os = "macos"))]
fn until_next_minute() -> u32 {
    use chrono::Timelike;
    let now = Local::now();
    60_000 - now.second() * 1000 - now.timestamp_subsec_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn local(day: u32, hour: u32, minute: u32) -> SystemTime {
        Local
            .with_ymd_and_hms(2026, 1, day, hour, minute, 0)
            .single()
            .unwrap()
            .into()
    }

    #[test]
    fn preview_accounts_for_a_pause_that_expires_during_editing() {
        let schedule = Schedule {
            pause_until: Some(local(6, 0, 0).into()),
            ..Schedule::default()
        };
        let editor = Editor::from_schedule(&schedule, None);
        assert_eq!(
            editor.feedback(&editor.initial, local(5, 16, 0)).text,
            "Tomorrow at 00:30"
        );
        assert_eq!(
            editor.feedback(&editor.initial, local(6, 1, 0)).text,
            "Next at 01:30"
        );
    }

    #[test]
    fn title_is_the_only_required_input_for_a_new_reminder() {
        let editor = Editor::new(None, false);
        let mut fields = editor.initial.clone();
        let now = local(5, 9, 0);
        assert_eq!(fields.expanded(), [false; 3]);
        assert!(!editor.feedback(&fields, now).can_save);
        fields.title = "  ".into();
        assert!(!editor.feedback(&fields, now).can_save);
        fields.title = "  Walk  ".into();
        let feedback = editor.feedback(&fields, now);
        assert!(feedback.can_save);
        assert_eq!(feedback.text, "Next at 09:30");
        let r = fields.reminder(editor.enabled);
        assert_eq!(r.title, "Walk");
        assert!(r.enabled);
        assert_eq!(r.minutes, 30);
        assert_eq!(r.active, Availability::default());
    }

    #[test]
    fn menu_presets_match_their_schedules() {
        let mut f = Fields::new(&Reminder::new("Walk", "", 30));
        let [intervals, days, hours] = menus();
        assert_eq!(intervals.len(), INTERVALS.len() + 1);
        assert_eq!(days.len(), DAY_SETS.len() + 1);
        assert_eq!(hours.len(), HOUR_SETS.len() + 1);
        for (i, minutes) in INTERVALS.iter().enumerate() {
            f.selected[REPEAT] = i;
            assert_eq!(f.reminder(true).minutes, *minutes);
        }
        f.selected = [6, 1, 3];
        assert_eq!(days[f.selected[ON_DAYS]], "Weekdays");
        assert_eq!(hours[f.selected[HOURS]], "09:00 – 18:00");
        let r = f.reminder(true);
        assert_eq!(r.next_from(local(9, 17, 30)), local(12, 9, 0));
        let editor = Editor::new(Some(&r), false);
        assert_eq!(
            editor.feedback(&f, local(9, 17, 30)).text,
            "Mon, Jan 12 at 09:00"
        );
        f.selected[ON_DAYS] = 2;
        assert_eq!(
            f.reminder(true).next_from(local(9, 17, 30)),
            local(10, 9, 0)
        );
    }

    #[test]
    fn custom_values_survive_editing_and_switching_to_presets() {
        let mut old = Reminder::new("Walk", "Break", 37);
        old.enabled = false;
        old.active.days = [true, false, true, false, true, false, false];
        old.active.hours = Some(Hours {
            start: NaiveTime::from_hms_opt(22, 17, 0).unwrap(),
            end: NaiveTime::from_hms_opt(2, 3, 0).unwrap(),
        });
        let editor = Editor::new(Some(&old), false);
        let mut f = editor.initial.clone();
        assert_eq!(f.expanded(), [true; 3]);
        f.selected = [0; 3];
        assert_eq!(f.reminder(false).active, Availability::default());
        f.selected = editor.initial.selected;
        let saved = f.reminder(editor.enabled);
        assert_eq!(saved.active, old.active);
        assert_eq!(saved.minutes, old.minutes);
        assert_eq!(saved.message, old.message);
        assert!(!saved.enabled);
        assert_eq!(
            editor.feedback(&f, SystemTime::now()).text,
            "Reminder is off"
        );
    }

    #[test]
    fn custom_interval_supports_the_entire_range_without_rounding() {
        for minutes in 1..=10080 {
            let r = Reminder::new("Walk", "", minutes);
            let f = Fields::new(&r);
            assert_eq!(f.reminder(true).minutes, minutes);
        }
        let editor = Editor::new(Some(&Reminder::new("Walk", "", 37)), true);
        let now = SystemTime::now();
        let mut f = editor.initial.clone();
        assert_eq!(editor.feedback(&f, now).text, "Reminders paused");
        for (value, unit, valid) in [
            (0, 0, false),
            (168, 1, true),
            (7, 2, true),
            (8, 2, false),
            (u32::MAX, 2, false),
        ] {
            f.amount = value;
            f.unit = unit;
            assert_eq!(editor.feedback(&f, now).can_save, valid);
        }
    }

    #[test]
    fn custom_starts_from_the_last_preset_only_once() {
        let editor = Editor::new(None, false);
        let mut fields = editor.initial.clone();
        fields.selected = [8, 1, 1];
        assert_eq!(editor.customize(&fields), None);
        fields.selected[ON_DAYS] = DAY_SETS.len();
        assert_eq!(editor.customize(&fields), Some(Custom::Days(DAY_SETS[1])));
        fields.selected[REPEAT] = INTERVALS.len();
        assert_eq!(editor.customize(&fields), Some(Custom::Interval(1, 1)));
        fields.selected[HOURS] = HOUR_SETS.len();
        assert_eq!(editor.customize(&fields), Some(Custom::Hours(range(8, 17))));
        fields.selected[ON_DAYS] = 2;
        assert_eq!(editor.customize(&fields), None);
        fields.selected[ON_DAYS] = DAY_SETS.len();
        assert_eq!(editor.customize(&fields), None);
    }

    #[test]
    fn invalid_custom_values_block_save_only_while_visible() {
        let editor = Editor::new(Some(&Reminder::new("Walk", "", 30)), false);
        let mut f = editor.initial.clone();
        let now = SystemTime::now();
        f.selected[ON_DAYS] = DAY_SETS.len();
        f.days.fill(false);
        assert!(!editor.feedback(&f, now).can_save);
        f.selected[ON_DAYS] = 0;
        f.selected[HOURS] = HOUR_SETS.len();
        f.times.end = f.times.start;
        assert!(editor.feedback(&f, now).error);
        f.selected[HOURS] = 0;
        assert!(editor.feedback(&f, now).can_save);
        f.message = "a".repeat(501);
        assert!(!editor.feedback(&f, now).can_save);
        f.message.clear();
        f.title = "a".repeat(81);
        assert!(!editor.feedback(&f, now).can_save);
    }
}
