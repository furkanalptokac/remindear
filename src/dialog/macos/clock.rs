//! A single transient time chooser shared by the start and end buttons.
use super::{RemindearEditor, rect};
use chrono::{NaiveTime, Timelike};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSCellImagePosition, NSColor, NSDatePicker,
    NSDatePickerElementFlags, NSDatePickerStyle, NSFont, NSImage, NSPopover, NSPopoverBehavior,
    NSSegmentDistribution, NSSegmentedControl, NSTextField, NSView, NSViewController,
};
use objc2_foundation::{NSDate, NSRectEdge, NSString, NSTimeZone};
use std::cell::Cell;

const LABELS: [&str; 2] = ["Start time", "End time"];

pub(super) struct Time {
    pub button: Retained<NSButton>,
    pub value: Cell<NaiveTime>,
}

impl Time {
    pub fn new(mtm: MainThreadMarker, index: usize, value: NaiveTime) -> Self {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(&NSString::from_str(""), None, None, mtm)
        };
        button.setTag(index as isize);
        if objc2::available!(macos = 11.0)
            && let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("chevron.down"),
                None,
            )
        {
            button.setImage(Some(&image));
            button.setImagePosition(NSCellImagePosition::ImageTrailing);
        }
        let time = Self {
            button,
            value: Cell::new(value),
        };
        time.set(value);
        time
    }

    pub fn set(&self, time: NaiveTime) {
        self.value.set(time);
        let text = time.format("%H:%M");
        let name = LABELS[self.button.tag() as usize];
        self.button.setTitle(&NSString::from_str(&text.to_string()));
        self.button
            .setAccessibilityLabel(Some(&NSString::from_str(&format!("{name} {text}"))));
    }
}

pub(super) struct Clock {
    pub popover: Retained<NSPopover>,
    heading: Retained<NSTextField>,
    picker: Retained<NSDatePicker>,
    rows: [Retained<NSSegmentedControl>; 6],
}

impl Clock {
    pub fn new(target: &RemindearEditor) -> Self {
        let mtm = target.mtm();
        let view = NSView::initWithFrame(mtm.alloc(), rect(0., 0., 264., 266.));
        let heading = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        heading.setFont(Some(&NSFont::boldSystemFontOfSize(13.)));
        heading.setFrame(rect(12., 227., 112., 21.));
        view.addSubview(&heading);
        let picker = NSDatePicker::new(mtm);
        picker.setDatePickerStyle(NSDatePickerStyle::TextFieldAndStepper);
        picker.setDatePickerElements(NSDatePickerElementFlags::HourMinute);
        // Store components on a fixed date and offset to avoid a daylight saving gap.
        picker.setTimeZone(Some(&NSTimeZone::timeZoneForSecondsFromGMT(0)));
        picker.setFrame(rect(132., 225., 118., 26.));
        picker.setContinuous(true);
        // The editor owns the popover, and all actions take one control as sender.
        unsafe {
            picker.setTarget(Some(target));
            picker.setAction(Some(sel!(adjustClock:)));
        }
        view.addSubview(&picker);
        for (text, y) in [("Hour", 198.), ("Minute", 70.)] {
            let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            label.setFont(Some(&NSFont::systemFontOfSize(12.)));
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
            label.setFrame(rect(12., y, 120., 18.));
            view.addSubview(&label);
        }
        let rows = std::array::from_fn(|row| {
            let group = NSSegmentedControl::new(mtm);
            let hour = row < 4;
            group.setSegmentCount(6);
            group.setSegmentDistribution(NSSegmentDistribution::FillEqually);
            group.setTag(row as isize);
            let y = if hour { 170. } else { 42. };
            group.setFrame(rect(11., y - (row % 4) as f64 * 26., 242., 26.));
            group.setAccessibilityLabel(Some(&NSString::from_str(if hour {
                "Hour"
            } else {
                "Minute"
            })));
            for col in 0..6 {
                let value = if hour {
                    row * 6 + col
                } else {
                    ((row - 4) * 6 + col) * 5
                };
                group
                    .setLabel_forSegment(&NSString::from_str(&format!("{value:02}")), col as isize);
            }
            unsafe {
                group.setTarget(Some(target));
                group.setAction(Some(sel!(pickClock:)));
            }
            view.addSubview(&group);
            group
        });
        let popover = NSPopover::new(mtm);
        let content = NSViewController::new(mtm);
        content.setView(&view);
        popover.setContentViewController(Some(&content));
        popover.setBehavior(NSPopoverBehavior::Transient);
        Self {
            popover,
            heading,
            picker,
            rows,
        }
    }

    pub fn show(&self, time: &Time) {
        if self.popover.isShown() {
            self.popover.close();
            if self.index() == time.button.tag() as usize {
                return;
            }
        }
        self.picker.setTag(time.button.tag());
        let name = NSString::from_str(LABELS[self.index()]);
        self.heading.setStringValue(&name);
        self.picker.setAccessibilityLabel(Some(&name));
        self.set(time.value.get());
        self.popover.showRelativeToRect_ofView_preferredEdge(
            time.button.bounds(),
            &time.button,
            NSRectEdge::MinY,
        );
    }

    pub fn index(&self) -> usize {
        self.picker.tag() as usize
    }

    fn highlight(&self, time: NaiveTime) {
        for (row, control) in self.rows.iter().enumerate() {
            let selected = if row < 4 {
                time.hour() as isize - row as isize * 6
            } else if time.minute().is_multiple_of(5) {
                (time.minute() / 5) as isize - (row - 4) as isize * 6
            } else {
                -1
            };
            control.setSelectedSegment(if (0..6).contains(&selected) {
                selected
            } else {
                -1
            });
        }
    }

    fn set(&self, time: NaiveTime) {
        self.picker
            .setDateValue(&NSDate::dateWithTimeIntervalSinceReferenceDate(
                time.num_seconds_from_midnight().into(),
            ));
        self.highlight(time);
    }

    pub fn adjusted(&self) -> NaiveTime {
        let secs = self
            .picker
            .dateValue()
            .timeIntervalSinceReferenceDate()
            .rem_euclid(86_400.) as u32;
        let time = NaiveTime::from_num_seconds_from_midnight_opt(secs / 60 * 60, 0).unwrap();
        self.highlight(time);
        time
    }

    pub fn pick(&self, group: &NSSegmentedControl, time: NaiveTime) -> NaiveTime {
        let row = group.tag();
        let col = group.selectedSegment();
        let updated = if row < 4 {
            time.with_hour((row * 6 + col) as u32)
        } else {
            time.with_minute(((row - 4) * 6 + col) as u32 * 5)
        }
        .unwrap_or(time);
        self.set(updated);
        if row >= 4 {
            self.popover.close();
        }
        updated
    }
}
