use gtk::{
    ButtonsType, Dialog, DialogFlags, Entry, Label, MessageDialog, MessageType, ResponseType,
    Window, prelude::*,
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

pub fn form(caption: &str, fields: &mut [String; 3]) -> bool {
    let dialog = Dialog::with_buttons(
        Some(caption),
        None::<&Window>,
        DialogFlags::MODAL,
        &[
            ("Cancel", ResponseType::Cancel),
            ("Save", ResponseType::Accept),
        ],
    );
    dialog.set_default_response(ResponseType::Accept);
    let area = dialog.content_area();
    area.set_border_width(16);
    area.set_spacing(6);
    let entries = ["Title", "Message (optional)", "Repeat every (minutes)"]
        .into_iter()
        .zip(fields.iter())
        .map(|(label, value)| {
            let label = Label::new(Some(label));
            label.set_xalign(0.);
            area.add(&label);
            let entry = Entry::new();
            entry.set_text(value);
            entry.set_activates_default(true);
            entry.set_width_chars(36);
            entry.set_margin_bottom(6);
            area.add(&entry);
            entry
        })
        .collect::<Vec<_>>();
    dialog.show_all();
    entries[0].grab_focus();
    let accepted = dialog.run() == ResponseType::Accept;
    for (field, entry) in fields.iter_mut().zip(entries) {
        *field = entry.text().into();
    }
    dialog.close();
    accepted
}
