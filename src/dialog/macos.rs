use super::{Custom, DAYS, Editor, Fields, LABELS, MINUTES, UNITS, menus};
use crate::availability::Hours;
#[path = "macos/clock.rs"]
mod clock;
use clock::{Clock, Time};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertSecondButtonReturn, NSApplication, NSBackingStoreType, NSBox,
    NSBoxType, NSButton, NSColor, NSControl, NSControlTextEditingDelegate, NSFocusRingType, NSFont,
    NSImage, NSImageView, NSModalPanelRunLoopMode, NSModalResponse, NSModalResponseCancel,
    NSModalResponseOK, NSPanel, NSPopUpButton, NSSegmentDistribution, NSSegmentSwitchTracking,
    NSSegmentedControl, NSStepper, NSTextField, NSTextFieldDelegate, NSView, NSWindow,
    NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    NSDate, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSRunLoop, NSSize,
    NSString, NSTimer,
};
use std::cell::OnceCell;
use std::time::SystemTime;

fn show(alert: &NSAlert) -> NSModalResponse {
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    alert.runModal()
}

pub fn error(message: &str) {
    let alert = NSAlert::new(MainThreadMarker::new().unwrap());
    alert.setMessageText(&NSString::from_str("Remindear"));
    alert.setInformativeText(&NSString::from_str(message));
    show(&alert);
}

pub fn confirm(title: &str) -> bool {
    let alert = NSAlert::new(MainThreadMarker::new().unwrap());
    alert.setMessageText(&NSString::from_str(&format!("Delete “{title}”?")));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    alert.addButtonWithTitle(&NSString::from_str("Delete"));
    show(&alert) == NSAlertSecondButtonReturn
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

const WIDTH: f64 = 380.;
const INSET: f64 = 20.;
const INNER: f64 = WIDTH - 2. * INSET;
const ROW: f64 = 36.;
const HEIGHT: f64 = 246.;

fn popup(
    mtm: MainThreadMarker,
    label: &str,
    items: &[impl AsRef<str>],
    index: usize,
) -> Retained<NSPopUpButton> {
    let menu = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), NSRect::ZERO, false);
    menu.setAccessibilityLabel(Some(&NSString::from_str(label)));
    for item in items {
        menu.addItemWithTitle(&NSString::from_str(item.as_ref()));
    }
    menu.selectItemAtIndex(index as isize);
    menu
}

fn entry(mtm: MainThreadMarker, label: &str, value: &str) -> Retained<NSTextField> {
    let field = NSTextField::textFieldWithString(&NSString::from_str(value), mtm);
    field.setAccessibilityLabel(Some(&NSString::from_str(label)));
    field.setPlaceholderString(Some(&NSString::from_str(label)));
    field.setUsesSingleLineMode(true);
    // Return submits. Tab and clicks into another control only move focus.
    if let Some(cell) = field.cell() {
        cell.setSendsActionOnEndEditing(false);
    }
    field
}

struct Row {
    group: Retained<NSView>,
    menu: Retained<NSPopUpButton>,
    detail: Retained<NSView>,
}

impl Row {
    fn new(mtm: MainThreadMarker, label: &str, icon: &str, items: &[String], index: usize) -> Self {
        let group = NSView::initWithFrame(mtm.alloc(), rect(0., 0., INNER, ROW));
        let menu = popup(mtm, label, items, index);
        menu.setFrame(rect(INNER - 160., 4., 164., 28.));
        let text = NSTextField::labelWithString(&NSString::from_str(label), mtm);
        let mut x = -2.;
        if objc2::available!(macos = 11.0)
            && let Some(symbol) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(icon),
                None,
            )
        {
            let image = NSImageView::imageViewWithImage(&symbol, mtm);
            image.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
            image.setFrame(rect(0., 8., 20., 20.));
            group.addSubview(&image);
            x += 28.;
        }
        text.setFrame(rect(x, 8., 144., 19.));
        group.addSubview(&text);
        group.addSubview(&menu);
        let detail = NSView::initWithFrame(mtm.alloc(), rect(0., 0., INNER, ROW));
        Self {
            group,
            menu,
            detail,
        }
    }
}

struct Controls {
    editor: Editor,
    panel: Retained<NSPanel>,
    title: Retained<NSTextField>,
    message: Retained<NSTextField>,
    rule: Retained<NSBox>,
    rows: [Row; 3],
    amount: Retained<NSTextField>,
    step: Retained<NSStepper>,
    unit: Retained<NSPopUpButton>,
    days: Retained<NSSegmentedControl>,
    times: [Time; 2],
    clock: OnceCell<Clock>,
    overnight: Retained<NSTextField>,
    status: Retained<NSTextField>,
    cancel: Retained<NSButton>,
    save: Retained<NSButton>,
}

impl Controls {
    fn new(mtm: MainThreadMarker, editor: Editor) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            mtm.alloc(),
            rect(0., 0., WIDTH, HEIGHT),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            false,
        );
        // A retained owner manages this panel for the duration of the modal session.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setTitle(&NSString::from_str(editor.caption()));
        panel.setTitlebarAppearsTransparent(true);
        panel.setHidesOnDeactivate(false);
        panel.setMovableByWindowBackground(true);
        let body = panel.contentView().unwrap();
        let fields = &editor.initial;
        let title = entry(mtm, "Reminder title", &fields.title);
        let message = entry(mtm, "Message (optional)", &fields.message);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(18.)));
        message.setTextColor(Some(&NSColor::secondaryLabelColor()));
        for field in [&title, &message] {
            field.setBezeled(false);
            field.setBordered(false);
            field.setDrawsBackground(false);
            field.setFocusRingType(NSFocusRingType::None);
            body.addSubview(field);
        }
        let rule = NSBox::new(mtm);
        rule.setBoxType(NSBoxType::Separator);
        body.addSubview(&rule);
        let choices = menus();
        let rows = std::array::from_fn(|i| {
            let icon = ["repeat", "calendar", "clock"][i];
            let row = Row::new(mtm, LABELS[i], icon, &choices[i], fields.selected[i]);
            body.addSubview(&row.group);
            body.addSubview(&row.detail);
            row
        });
        let [interval, week, hours] = &rows;

        let amount = entry(mtm, "Interval", &fields.amount.to_string());
        amount.setFrame(rect(INNER - 208., 6., 70., 24.));
        let step = NSStepper::new(mtm);
        step.setMinValue(1.);
        step.setValueWraps(false);
        step.setAccessibilityLabel(Some(&NSString::from_str("Interval")));
        step.setFrame(rect(INNER - 136., 4., 20., 28.));
        let unit = popup(mtm, "Unit", &UNITS, fields.unit);
        unit.setFrame(rect(INNER - 108., 4., 112., 28.));
        interval.detail.addSubview(&amount);
        interval.detail.addSubview(&step);
        interval.detail.addSubview(&unit);

        let days = NSSegmentedControl::new(mtm);
        days.setAccessibilityLabel(Some(&NSString::from_str("Active days")));
        days.setTrackingMode(NSSegmentSwitchTracking::SelectAny);
        days.setSegmentCount(7);
        for (i, label) in DAYS.iter().enumerate() {
            days.setLabel_forSegment(&NSString::from_str(label), i as isize);
            days.setSelected_forSegment(fields.days[i], i as isize);
        }
        days.setSegmentDistribution(NSSegmentDistribution::FillEqually);
        days.setFrame(rect(-3., 4., INNER + 6., 28.));
        week.detail.addSubview(&days);

        let times = [
            Time::new(mtm, 0, fields.times.start),
            Time::new(mtm, 1, fields.times.end),
        ];
        let to = NSTextField::labelWithString(&NSString::from_str("to"), mtm);
        let width = 93.;
        let x = INNER - 2. * width - 24.;
        times[0].button.setFrame(rect(x, 3., width, 30.));
        to.setFrame(rect(x + width + 5., 8., 22., 20.));
        times[1]
            .button
            .setFrame(rect(INNER - width + 4., 3., width, 30.));
        let overnight = NSTextField::labelWithString(&NSString::from_str("Ends next day"), mtm);
        overnight.setFont(Some(&NSFont::systemFontOfSize(11.)));
        overnight.setTextColor(Some(&NSColor::secondaryLabelColor()));
        overnight.setFrame(rect(-2., 9., x, 16.));
        hours.detail.addSubview(&times[0].button);
        hours.detail.addSubview(&to);
        hours.detail.addSubview(&times[1].button);
        hours.detail.addSubview(&overnight);

        let status = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        status.setFont(Some(&NSFont::systemFontOfSize(12.)));
        status.setFrame(rect(INSET - 2., 21., 184., 18.));
        body.addSubview(&status);
        let button = |label, key, x| {
            // The controller sets the target and selector below, once initialized.
            let b = unsafe {
                NSButton::buttonWithTitle_target_action(&NSString::from_str(label), None, None, mtm)
            };
            b.setKeyEquivalent(&NSString::from_str(key));
            b.setFrame(rect(x, 14., 80., 32.));
            body.addSubview(&b);
            b
        };
        let cancel = button("Cancel", "\u{1b}", WIDTH - INSET - 160.);
        let save = button(editor.action(), "\r", WIDTH - INSET - 76.);
        panel.setInitialFirstResponder(Some(&title));
        Self {
            editor,
            panel,
            title,
            message,
            rule,
            rows,
            amount,
            step,
            unit,
            days,
            times,
            clock: OnceCell::new(),
            overnight,
            status,
            cancel,
            save,
        }
    }

    fn fields(&self) -> Fields {
        Fields {
            title: self.title.stringValue().to_string(),
            message: self.message.stringValue().to_string(),
            selected: self
                .rows
                .each_ref()
                .map(|r| r.menu.indexOfSelectedItem() as usize),
            amount: self
                .amount
                .stringValue()
                .to_string()
                .trim()
                .parse()
                .unwrap_or(0),
            unit: self.unit.indexOfSelectedItem() as usize,
            days: std::array::from_fn(|i| self.days.isSelectedForSegment(i as isize)),
            times: Hours {
                start: self.times[0].value.get(),
                end: self.times[1].value.get(),
            },
        }
    }

    // Anchor the title and the menu being used. Only the rows below it move.
    fn layout(&self, expanded: [bool; 3]) {
        let height = HEIGHT + ROW * expanded.iter().filter(|&&open| open).count() as f64;
        let mut frame = self.panel.frame();
        let delta = height - self.panel.contentView().unwrap().frame().size.height;
        frame.origin.y -= delta;
        frame.size.height += delta;
        self.panel.setFrame_display(frame, false);
        self.title
            .setFrame(rect(INSET - 2., height - 35., INNER + 4., 26.));
        self.message
            .setFrame(rect(INSET - 2., height - 59., INNER + 4., 21.));
        self.rule.setFrame(rect(INSET, height - 72., INNER, 1.));
        let mut y = height - 80.;
        for (row, open) in self.rows.iter().zip(expanded) {
            y -= ROW;
            row.group.setFrameOrigin(NSPoint::new(INSET, y));
            row.detail.setHidden(!open);
            if open {
                y -= ROW;
                row.detail.setFrameOrigin(NSPoint::new(INSET, y));
            }
        }
        self.panel.contentView().unwrap().setNeedsDisplay(true);
        self.panel.recalculateKeyViewLoop();
    }

    fn refresh(&self) {
        let f = self.fields();
        let status = self.editor.feedback(&f, SystemTime::now());
        self.step.setMaxValue((10080 / MINUTES[f.unit]) as f64);
        self.step.setDoubleValue(f.amount.into());
        self.overnight.setHidden(f.times.start <= f.times.end);
        self.save.setEnabled(status.can_save);
        let color = if status.error {
            NSColor::systemRedColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.status.setTextColor(Some(&color));
        self.status
            .setStringValue(&NSString::from_str(&status.text));
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Controls]
    struct RemindearEditor;

    unsafe impl NSObjectProtocol for RemindearEditor {}

    unsafe impl NSWindowDelegate for RemindearEditor {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _: &NSWindow) -> bool {
            NSApplication::sharedApplication(self.mtm()).stopModalWithCode(NSModalResponseCancel);
            false
        }
    }

    unsafe impl NSControlTextEditingDelegate for RemindearEditor {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _: &NSNotification) {
            self.ivars().refresh();
        }
    }
    unsafe impl NSTextFieldDelegate for RemindearEditor {}

    impl RemindearEditor {
        #[unsafe(method(updateSchedule:))]
        fn update_schedule(&self, _: &AnyObject) {
            let c = self.ivars();
            let fields = c.fields();
            match c.editor.customize(&fields) {
                Some(Custom::Interval(amount, unit)) => {
                    c.amount.setIntegerValue(amount as isize);
                    c.unit.selectItemAtIndex(unit as isize);
                }
                Some(Custom::Days(days)) => {
                    for (i, active) in days.into_iter().enumerate() {
                        c.days.setSelected_forSegment(active, i as isize);
                    }
                }
                Some(Custom::Hours(hours)) => {
                    c.times[0].set(hours.start);
                    c.times[1].set(hours.end);
                }
                None => {}
            }
            c.layout(fields.expanded());
            c.refresh();
        }

        #[unsafe(method(updatePreview:))]
        fn update_preview(&self, _: &AnyObject) {
            self.ivars().refresh();
        }

        #[unsafe(method(showClock:))]
        fn show_clock(&self, sender: &NSButton) {
            let c = self.ivars();
            let clock = c.clock.get_or_init(|| Clock::new(self));
            clock.show(&c.times[sender.tag() as usize]);
        }

        #[unsafe(method(pickClock:))]
        fn pick_clock(&self, sender: &NSSegmentedControl) {
            let c = self.ivars();
            if let Some(clock) = c.clock.get() {
                let time = &c.times[clock.index()];
                time.set(clock.pick(sender, time.value.get()));
                c.refresh();
            }
        }

        #[unsafe(method(adjustClock:))]
        fn adjust_clock(&self, _: &AnyObject) {
            let c = self.ivars();
            if let Some(clock) = c.clock.get() {
                c.times[clock.index()].set(clock.adjusted());
                c.refresh();
            }
        }

        #[unsafe(method(stepInterval:))]
        fn step_interval(&self, _: &AnyObject) {
            let c = self.ivars();
            c.amount.setIntegerValue(c.step.integerValue());
            c.refresh();
        }

        #[unsafe(method(saveReminder:))]
        fn save(&self, _: Option<&AnyObject>) {
            let c = self.ivars();
            if !c.save.isEnabled() {
                return;
            }
            c.panel.makeFirstResponder(None);
            c.refresh();
            if c.save.isEnabled() {
                NSApplication::sharedApplication(self.mtm()).stopModalWithCode(NSModalResponseOK);
            }
        }

        #[unsafe(method(cancelReminder:))]
        fn cancel(&self, _: Option<&AnyObject>) {
            NSApplication::sharedApplication(self.mtm()).stopModalWithCode(NSModalResponseCancel);
        }
    }
);

impl RemindearEditor {
    fn new(mtm: MainThreadMarker, editor: Editor) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(Controls::new(mtm, editor));
        // NSObject has no other initialization requirements.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let c = this.ivars();
        c.panel.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        // All selectors below take one sender. The controller is retained through runModal.
        let bind = |control: &NSControl, action| unsafe {
            control.setTarget(Some(&this));
            control.setAction(Some(action));
        };
        for field in [&c.title, &c.message, &c.amount] {
            unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*this))) };
            bind(field, sel!(saveReminder:));
        }
        for row in &c.rows {
            bind(&row.menu, sel!(updateSchedule:));
        }
        bind(&c.unit, sel!(updatePreview:));
        bind(&c.days, sel!(updatePreview:));
        for time in &c.times {
            bind(&time.button, sel!(showClock:));
        }
        bind(&c.step, sel!(stepInterval:));
        bind(&c.cancel, sel!(cancelReminder:));
        bind(&c.save, sel!(saveReminder:));
        c.layout(c.editor.initial.expanded());
        c.refresh();
        this
    }
}

pub(super) fn form(editor: Editor) -> Option<Fields> {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    let controller = RemindearEditor::new(mtm, editor);
    let c = controller.ivars();
    c.panel.center();
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    // Update the preview at minute boundaries only while the editor is open.
    let timer = unsafe {
        let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            60.,
            &controller,
            sel!(updatePreview:),
            None,
            true,
        );
        let now = NSDate::timeIntervalSinceReferenceDate_class();
        timer.setFireDate(&NSDate::dateWithTimeIntervalSinceReferenceDate(
            now - now % 60. + 60.,
        ));
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSModalPanelRunLoopMode);
        timer
    };
    let response = app.runModalForWindow(&c.panel);
    timer.invalidate();
    if let Some(clock) = c.clock.get() {
        clock.popover.close();
    }
    c.panel.orderOut(None);
    (response == NSModalResponseOK).then(|| c.fields())
}
