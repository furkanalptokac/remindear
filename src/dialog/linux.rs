use super::{Custom, DAYS, Editor, Fields, LABELS, UNITS, menus};
use crate::availability::Hours;
use chrono::{NaiveTime, Timelike};
use gtk::{
    Align, ButtonsType, ComboBoxText, Dialog, DialogFlags, Entry, Label, MessageDialog,
    MessageType, Orientation, ResponseType, SpinButton, ToggleButton, Window, glib, pango,
    prelude::*,
};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, SystemTime},
};

pub fn error(message: &str) {
    let dialog = MessageDialog::new(
        None::<&Window>,
        DialogFlags::MODAL,
        MessageType::Error,
        ButtonsType::Close,
        message,
    );
    dialog.run();
    dialog.close();
}

pub fn confirm(title: &str) -> bool {
    let dialog = MessageDialog::new(
        None::<&Window>,
        DialogFlags::MODAL,
        MessageType::Question,
        ButtonsType::None,
        &format!("Delete “{title}”?"),
    );
    dialog.add_buttons(&[
        ("Cancel", ResponseType::Cancel),
        ("Delete", ResponseType::Accept),
    ]);
    dialog.set_default_response(ResponseType::Cancel);
    let accepted = dialog.run() == ResponseType::Accept;
    dialog.close();
    accepted
}

fn combo(label: &str, items: &[impl AsRef<str>], index: usize) -> ComboBoxText {
    let menu = ComboBoxText::new();
    if let Some(accessible) = menu.accessible() {
        accessible.set_name(label);
    }
    for item in items {
        menu.append_text(item.as_ref());
    }
    menu.set_active(Some(index as u32));
    menu
}

fn entry(placeholder: &str, value: &str) -> Entry {
    let entry = Entry::new();
    entry.set_text(value);
    entry.set_placeholder_text(Some(placeholder));
    entry.set_activates_default(true);
    entry.set_has_frame(false);
    if let Some(accessible) = entry.accessible() {
        accessible.set_name(placeholder);
    }
    entry
}

// GTK 3 has no time picker. Wrap each menu into a grid so all 60 minutes
// remain directly selectable without typing or scrolling a long list.
fn clock(row: &gtk::Box, label: &str, time: NaiveTime) -> [ComboBoxText; 2] {
    let part = |name: &str, count, columns, initial| {
        let values = (0..count).map(|n| format!("{n:02}")).collect::<Vec<_>>();
        let menu = combo(&format!("{label} {name}"), &values, initial);
        menu.set_wrap_width(columns);
        menu
    };
    let hour = part("hour", 24, 4, time.hour() as usize);
    let minute = part("minute", 60, 6, time.minute() as usize);
    row.add(&hour);
    row.add(&Label::new(Some(":")));
    row.add(&minute);
    [hour, minute]
}

struct Controls {
    editor: Editor,
    dialog: Dialog,
    title: Entry,
    message: Entry,
    menus: [ComboBoxText; 3],
    details: [gtk::Box; 3],
    amount: SpinButton,
    unit: ComboBoxText,
    days: [ToggleButton; 7],
    start: [ComboBoxText; 2],
    end: [ComboBoxText; 2],
    overnight: Label,
    status: Label,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Controls {
    fn new(editor: Editor) -> Self {
        let dialog = Dialog::with_buttons(
            Some(editor.caption()),
            None::<&Window>,
            DialogFlags::MODAL | DialogFlags::USE_HEADER_BAR,
            &[
                ("Cancel", ResponseType::Cancel),
                (editor.action(), ResponseType::Accept),
            ],
        );
        dialog.set_resizable(false);
        dialog.set_default_response(ResponseType::Accept);
        if let Some(button) = dialog.widget_for_response(ResponseType::Accept) {
            button.style_context().add_class("suggested-action");
        }

        let initial = &editor.initial;
        let area = dialog.content_area();
        area.set_border_width(14);
        area.set_spacing(6);
        area.set_size_request(360, -1);
        let title = entry("Reminder title", &initial.title);
        let style = pango::AttrList::new();
        style.insert(pango::AttrInt::new_weight(pango::Weight::Semibold));
        style.insert(pango::AttrFloat::new_scale(1.25));
        title.set_attributes(&style);
        let message = entry("Message (optional)", &initial.message);
        let text = gtk::Box::new(Orientation::Vertical, 0);
        text.add(&title);
        text.add(&message);
        area.add(&text);
        area.add(&gtk::Separator::new(Orientation::Horizontal));

        let details = std::array::from_fn(|_| gtk::Box::new(Orientation::Horizontal, 6));
        let choices = menus();
        let menus = std::array::from_fn(|i| {
            let row = gtk::Box::new(Orientation::Horizontal, 12);
            let label = Label::new(Some(LABELS[i]));
            label.set_xalign(0.);
            let menu = combo(LABELS[i], &choices[i], initial.selected[i]);
            menu.set_size_request(165, -1);
            label.set_mnemonic_widget(Some(&menu));
            row.pack_start(&label, true, true, 0);
            row.add(&menu);
            area.add(&row);
            area.add(&details[i]);
            menu
        });
        let [repeat, week, hours] = &details;
        repeat.set_halign(Align::End);
        let amount = SpinButton::with_range(1., 10080., 1.);
        amount.set_numeric(true);
        amount.set_width_chars(5);
        amount.set_activates_default(true);
        amount.set_value(initial.amount.into());
        if let Some(accessible) = amount.accessible() {
            accessible.set_name("Interval");
        }
        let unit = combo("Unit", &UNITS, initial.unit);
        repeat.add(&amount);
        repeat.add(&unit);

        week.set_spacing(0);
        week.set_homogeneous(true);
        week.style_context().add_class("linked");
        let days = std::array::from_fn(|i| {
            let day = ToggleButton::with_label(DAYS[i]);
            day.set_active(initial.days[i]);
            week.pack_start(&day, true, true, 0);
            day
        });

        hours.set_spacing(3);
        let overnight = Label::new(Some("+1 day"));
        overnight.style_context().add_class("dim-label");
        hours.pack_start(&overnight, true, true, 0);
        let start = clock(hours, "Start", initial.times.start);
        hours.add(&Label::new(Some(" to ")));
        let end = clock(hours, "End", initial.times.end);

        let status = Label::new(None);
        status.set_xalign(0.);
        status.set_margin_top(4);
        area.add(&status);
        Self {
            editor,
            dialog,
            title,
            message,
            menus,
            details,
            amount,
            unit,
            days,
            start,
            end,
            overnight,
            status,
            timer: RefCell::new(None),
        }
    }

    fn fields(&self) -> Fields {
        let index = |menu: &ComboBoxText| menu.active().unwrap_or(0) as usize;
        let time = |[h, m]: &[ComboBoxText; 2]| {
            NaiveTime::from_hms_opt(index(h) as u32, index(m) as u32, 0).unwrap()
        };
        Fields {
            title: self.title.text().into(),
            message: self.message.text().into(),
            selected: self.menus.each_ref().map(index),
            amount: self.amount.text().trim().parse().unwrap_or(0),
            unit: index(&self.unit),
            days: self.days.each_ref().map(|day| day.is_active()),
            times: Hours {
                start: time(&self.start),
                end: time(&self.end),
            },
        }
    }

    fn select_schedule(&self) {
        if let Some(custom) = self.editor.customize(&self.fields()) {
            match custom {
                Custom::Interval(amount, unit) => {
                    self.amount.set_value(amount.into());
                    self.unit.set_active(Some(unit as u32));
                }
                Custom::Days(days) => {
                    for (day, active) in self.days.iter().zip(days) {
                        day.set_active(active);
                    }
                }
                Custom::Hours(hours) => {
                    for (clock, time) in [(&self.start, hours.start), (&self.end, hours.end)] {
                        clock[0].set_active(Some(time.hour()));
                        clock[1].set_active(Some(time.minute()));
                    }
                }
            }
        }
        self.refresh();
    }

    fn refresh(&self) {
        let f = self.fields();
        for (row, open) in self.details.iter().zip(f.expanded()) {
            row.set_visible(open);
        }
        self.overnight.set_visible(f.times.start > f.times.end);
        let feedback = self.editor.feedback(&f, SystemTime::now());
        self.dialog
            .set_response_sensitive(ResponseType::Accept, feedback.can_save);
        self.status.set_text(&feedback.text);
        let style = self.status.style_context();
        if feedback.error {
            style.remove_class("dim-label");
            style.add_class("error");
        } else {
            style.remove_class("error");
            style.add_class("dim-label");
        }
    }

    fn bind(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let update = move || {
            if let Some(c) = weak.upgrade() {
                c.refresh();
            }
        };
        for field in [&self.title, &self.message, self.amount.upcast_ref()] {
            let update = update.clone();
            field.connect_changed(move |_| update());
        }
        for menu in &self.menus {
            let weak = Rc::downgrade(self);
            menu.connect_changed(move |_| {
                if let Some(c) = weak.upgrade() {
                    c.select_schedule();
                }
            });
        }
        for menu in [&self.unit].into_iter().chain(&self.start).chain(&self.end) {
            let update = update.clone();
            menu.connect_changed(move |_| update());
        }
        for day in &self.days {
            let update = update.clone();
            day.connect_toggled(move |_| update());
        }
    }

    fn tick(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let delay = Duration::from_millis(super::until_next_minute().into());
        self.timer
            .replace(Some(glib::timeout_add_local_once(delay, move || {
                if let Some(c) = weak.upgrade() {
                    c.refresh();
                    c.tick();
                }
            })));
    }
}

pub(super) fn form(editor: Editor) -> Option<Fields> {
    let c = Rc::new(Controls::new(editor));
    c.bind();
    c.dialog.content_area().show_all();
    c.refresh();
    c.title.grab_focus();
    c.tick();
    let result = (c.dialog.run() == ResponseType::Accept).then(|| c.fields());
    if let Some(timer) = c.timer.take() {
        timer.remove();
    }
    c.dialog.close();
    result
}
