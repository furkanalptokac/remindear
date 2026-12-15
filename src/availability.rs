use chrono::{
    DateTime, Datelike, Days, Local, LocalResult, NaiveDateTime, NaiveTime, TimeZone, Timelike,
};
use serde::{Deserialize, Serialize};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Availability {
    // Monday first. An overnight window belongs to the day on which it starts.
    pub days: [bool; 7],
    pub hours: Option<Hours>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hours {
    pub start: NaiveTime,
    pub end: NaiveTime,
}

impl Default for Availability {
    fn default() -> Self {
        Self {
            days: [true; 7],
            hours: None,
        }
    }
}

impl Availability {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.days.contains(&true) {
            return Err("Select at least one day.");
        }
        if let Some(Hours { start, end }) = self.hours {
            if start == end {
                return Err("Start and end must differ.");
            }
            if [start, end]
                .iter()
                .any(|t| t.second() != 0 || t.nanosecond() != 0)
            {
                return Err("Active hours must use whole minutes.");
            }
        }
        Ok(())
    }

    pub fn allows(&self, time: SystemTime) -> bool {
        if self.hours.is_none() && self.days == [true; 7] {
            return true;
        }
        let local = DateTime::<Local>::from(time);
        let day = local.weekday().num_days_from_monday() as usize;
        let t = local.time();
        match self.hours {
            None => self.days[day],
            Some(Hours { start, end }) if start < end => {
                self.days[day] && (start..end).contains(&t)
            }
            Some(Hours { start, end }) => {
                (self.days[day] && t >= start) || (self.days[(day + 6) % 7] && t < end)
            }
        }
    }

    // Jump directly to an opening instead of waking the timer throughout quiet hours.
    pub fn next_allowed(&self, due: SystemTime) -> SystemTime {
        if self.allows(due) {
            return due;
        }
        let today = DateTime::<Local>::from(due).date_naive();
        let start = self.hours.map_or(NaiveTime::MIN, |h| h.start);
        // The sole active window this week could be lost to a daylight-saving gap.
        for offset in 0..=14 {
            let date = today + Days::new(offset);
            if self.days[date.weekday().num_days_from_monday() as usize]
                && let Some(open) = local_opening(date.and_time(start), due)
                && self.allows(open)
            {
                return open;
            }
        }
        // Recheck after a week if the system time zone has no usable opening.
        due + std::time::Duration::from_mins(7 * 24 * 60)
    }
}

pub fn tomorrow(now: SystemTime) -> SystemTime {
    let date = DateTime::<Local>::from(now).date_naive() + Days::new(1);
    local_opening(date.and_time(NaiveTime::MIN), now)
        .unwrap_or(now + std::time::Duration::from_mins(24 * 60))
}

// A clock change can skip a local time or make it occur twice.
fn local_opening(mut local: NaiveDateTime, earliest: SystemTime) -> Option<SystemTime> {
    // Allow for a skipped calendar date, but bound retries if the time zone is invalid.
    for _ in 0..=24 * 60 {
        match Local.from_local_datetime(&local) {
            LocalResult::None => local += chrono::Duration::minutes(1),
            LocalResult::Single(t) => return (SystemTime::from(t) >= earliest).then(|| t.into()),
            LocalResult::Ambiguous(a, b) => return next_occurrence([a.into(), b.into()], earliest),
        }
    }
    None
}

// Some platforms return the later instant first when the clock moves back.
fn next_occurrence(times: [SystemTime; 2], earliest: SystemTime) -> Option<SystemTime> {
    times.into_iter().filter(|t| *t >= earliest).min()
}

#[test]
fn repeated_hour_uses_the_first_remaining_occurrence_in_either_order() {
    use std::time::{Duration, UNIX_EPOCH};
    let first = UNIX_EPOCH + Duration::from_mins(30);
    let second = first + Duration::from_mins(60);
    for times in [[first, second], [second, first]] {
        assert_eq!(next_occurrence(times, UNIX_EPOCH), Some(first));
        assert_eq!(next_occurrence(times, first), Some(first));
        assert_eq!(
            next_occurrence(times, first + Duration::from_mins(1)),
            Some(second)
        );
        assert_eq!(
            next_occurrence(times, second + Duration::from_mins(1)),
            None
        );
    }
}
