use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication, NSModalResponse,
    NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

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

pub fn form(caption: &str, fields: &mut [String; 3]) -> bool {
    let mtm = MainThreadMarker::new().unwrap();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(caption));
    alert.addButtonWithTitle(&NSString::from_str("Save"));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    let panel = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., 310., 162.));
    let entries = ["Title", "Message (optional)", "Repeat every (minutes)"]
        .into_iter()
        .zip(fields.iter())
        .enumerate()
        .map(|(index, (label, value))| {
            let y = 114. - index as f64 * 55.;
            let label = NSTextField::labelWithString(&NSString::from_str(label), mtm);
            label.setFrame(rect(0., y + 25., 310., 19.));
            panel.addSubview(&label);
            let entry = NSTextField::textFieldWithString(&NSString::from_str(value), mtm);
            entry.setFrame(rect(0., y, 310., 24.));
            panel.addSubview(&entry);
            entry
        })
        .collect::<Vec<_>>();
    alert.setAccessoryView(Some(&panel));
    alert.window().setInitialFirstResponder(Some(&entries[0]));
    if show(&alert) != NSAlertFirstButtonReturn {
        return false;
    }
    for (field, entry) in fields.iter_mut().zip(entries) {
        *field = entry.stringValue().to_string();
    }
    true
}
