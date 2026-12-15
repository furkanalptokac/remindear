use super::{Custom, Editor, Fields, UNITS, menus};
use crate::availability::Hours;
use chrono::{NaiveTime, Timelike};
use std::{cell::Cell, ptr::null_mut, time::SystemTime};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, RECT, SYSTEMTIME},
        Graphics::Gdi::MapWindowPoints,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                BST_CHECKED, BST_UNCHECKED, CheckDlgButton, DTM_GETSYSTEMTIME, DTM_SETFORMATW,
                DTM_SETSYSTEMTIME, DTN_DATETIMECHANGE, EM_SETCUEBANNER, GDT_VALID,
                ICC_DATE_CLASSES, ICC_UPDOWN_CLASS, INITCOMMONCONTROLSEX, InitCommonControlsEx,
                IsDlgButtonChecked, NMHDR, UDM_SETPOS32, UDM_SETRANGE32,
            },
            Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub fn error(message: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            w!("Remindear"),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn confirm(title: &str) -> bool {
    let message = wide(&format!("Delete “{title}”?"));
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            w!("Remindear"),
            MB_YESNO | MB_DEFBUTTON2,
        ) == IDYES
    }
}

// Control IDs and the vertical distance between rows come from build/windows.rc.
const TITLE: i32 = 101;
const MESSAGE: i32 = 102;
const AMOUNT: i32 = 104;
const STEPPER: i32 = 105;
const UNIT: i32 = 106;
const MENUS: [i32; 3] = [103, 108, 118];
const MONDAY: i32 = 110;
const OVERNIGHT: i32 = 119;
const START: i32 = 120;
const END: i32 = 122;
const STATUS: i32 = 123;
const CLOCK: usize = 1;

#[derive(Default)]
struct Layout {
    frame: RECT,
    row_height: i32,
    positions: Vec<(i32, POINT)>,
}

impl Layout {
    fn measure(hwnd: HWND) -> Self {
        let mut layout = Self::default();
        unsafe {
            GetWindowRect(hwnd, &mut layout.frame);
            let mut row = RECT {
                bottom: 22,
                ..Default::default()
            };
            MapDialogRect(hwnd, &mut row);
            layout.row_height = row.bottom;
            for id in (AMOUNT..=STATUS).chain([IDOK, IDCANCEL]) {
                let child = GetDlgItem(hwnd, id);
                if !child.is_null() {
                    let mut bounds = RECT::default();
                    GetWindowRect(child, &mut bounds);
                    let mut p = POINT {
                        x: bounds.left,
                        y: bounds.top,
                    };
                    MapWindowPoints(null_mut(), hwnd, &mut p, 1);
                    layout.positions.push((id, p));
                }
            }
        }
        layout
    }

    fn arrange(&self, hwnd: HWND, expanded: [bool; 3], first: bool) {
        let [repeat, days, hours] = expanded;
        let gaps = [repeat, days, hours].map(|visible| if visible { 0 } else { self.row_height });
        let height = self.frame.bottom - self.frame.top;
        let hidden = gaps.iter().sum::<i32>();
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            for &(id, p) in &self.positions {
                let (offset, visible) = match id {
                    AMOUNT..=UNIT => (0, repeat),
                    107..=108 => (gaps[0], true),
                    MONDAY..=116 => (gaps[0], days),
                    117..=118 => (gaps[0] + gaps[1], true),
                    OVERNIGHT..=END => (gaps[0] + gaps[1], hours),
                    _ => (hidden, true),
                };
                let child = GetDlgItem(hwnd, id);
                SetWindowPos(
                    child,
                    null_mut(),
                    p.x,
                    p.y - offset,
                    0,
                    0,
                    flags
                        | SWP_NOSIZE
                        | if visible {
                            SWP_SHOWWINDOW
                        } else {
                            SWP_HIDEWINDOW
                        },
                );
            }
            SetWindowPos(
                hwnd,
                null_mut(),
                self.frame.left,
                self.frame.top + hidden / 2,
                self.frame.right - self.frame.left,
                height - hidden,
                flags | if first { 0 } else { SWP_NOMOVE },
            );
        }
    }
}

struct Form {
    editor: Editor,
    layout: Layout,
    result: Cell<Option<Fields>>,
}

fn fill_menu(hwnd: HWND, id: i32, items: &[impl AsRef<str>], index: usize) {
    unsafe {
        for item in items {
            SendDlgItemMessageW(
                hwnd,
                id,
                CB_ADDSTRING,
                0,
                wide(item.as_ref()).as_ptr() as isize,
            );
        }
        SendDlgItemMessageW(hwnd, id, CB_SETCURSEL, index, 0);
    }
}

fn initialize(hwnd: HWND, editor: &Editor) {
    let fields = &editor.initial;
    unsafe {
        SetWindowTextW(hwnd, wide(editor.caption()).as_ptr());
        SetDlgItemTextW(hwnd, IDOK, wide(editor.action()).as_ptr());
        SetDlgItemTextW(hwnd, TITLE, wide(&fields.title).as_ptr());
        SetDlgItemTextW(hwnd, MESSAGE, wide(&fields.message).as_ptr());
        SendDlgItemMessageW(hwnd, MESSAGE, EM_SETCUEBANNER, 1, w!("Optional") as isize);
        for ((id, values), index) in MENUS.into_iter().zip(menus()).zip(fields.selected) {
            fill_menu(hwnd, id, &values, index);
        }
        SendDlgItemMessageW(hwnd, STEPPER, UDM_SETRANGE32, 1, 10080);
        fill_menu(hwnd, UNIT, &UNITS, fields.unit);
        set_custom(hwnd, Custom::Interval(fields.amount, fields.unit));
        set_custom(hwnd, Custom::Days(fields.days));
        set_custom(hwnd, Custom::Hours(fields.times));
        SetTimer(hwnd, CLOCK, super::until_next_minute(), None);
    }
}

fn set_custom(hwnd: HWND, choice: Custom) {
    unsafe {
        match choice {
            Custom::Interval(amount, unit) => {
                SendDlgItemMessageW(hwnd, STEPPER, UDM_SETPOS32, 0, amount as isize);
                SendDlgItemMessageW(hwnd, UNIT, CB_SETCURSEL, unit, 0);
            }
            Custom::Days(days) => {
                for (i, checked) in days.iter().enumerate() {
                    CheckDlgButton(
                        hwnd,
                        MONDAY + i as i32,
                        if *checked { BST_CHECKED } else { BST_UNCHECKED },
                    );
                }
            }
            Custom::Hours(hours) => {
                for (id, time) in [(START, hours.start), (END, hours.end)] {
                    let value = SYSTEMTIME {
                        wYear: 2000,
                        wMonth: 1,
                        wDay: 1,
                        wHour: time.hour() as u16,
                        wMinute: time.minute() as u16,
                        ..Default::default()
                    };
                    SendDlgItemMessageW(hwnd, id, DTM_SETFORMATW, 0, w!("HH':'mm") as isize);
                    SendDlgItemMessageW(
                        hwnd,
                        id,
                        DTM_SETSYSTEMTIME,
                        GDT_VALID as usize,
                        (&value as *const SYSTEMTIME) as isize,
                    );
                }
            }
        }
    }
}

fn read_fields(hwnd: HWND) -> Fields {
    let text = |id| {
        let mut buf = [0u16; 512];
        let len = unsafe { GetDlgItemTextW(hwnd, id, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..len as usize])
    };
    let index = |id| unsafe { SendDlgItemMessageW(hwnd, id, CB_GETCURSEL, 0, 0).max(0) as usize };
    let time = |id| {
        let mut t = SYSTEMTIME::default();
        unsafe {
            SendDlgItemMessageW(
                hwnd,
                id,
                DTM_GETSYSTEMTIME,
                0,
                (&mut t as *mut SYSTEMTIME) as isize,
            )
        };
        NaiveTime::from_hms_opt(t.wHour.into(), t.wMinute.into(), 0).unwrap()
    };
    Fields {
        title: text(TITLE),
        message: text(MESSAGE),
        selected: MENUS.map(index),
        amount: text(AMOUNT).parse().unwrap_or(0),
        unit: index(UNIT),
        days: std::array::from_fn(|i| unsafe {
            IsDlgButtonChecked(hwnd, MONDAY + i as i32) == BST_CHECKED
        }),
        times: Hours {
            start: time(START),
            end: time(END),
        },
    }
}

fn refresh(hwnd: HWND, form: &Form, fields: &Fields) -> bool {
    let feedback = form.editor.feedback(fields, SystemTime::now());
    let overnight = fields.expanded()[super::HOURS] && fields.times.start > fields.times.end;
    let message = if feedback.error {
        format!("! {}", feedback.text)
    } else {
        feedback.text
    };
    unsafe {
        ShowWindow(
            GetDlgItem(hwnd, OVERNIGHT),
            if overnight { SW_SHOWNA } else { SW_HIDE },
        );
        SetDlgItemTextW(hwnd, STATUS, wide(&message).as_ptr());
        EnableWindow(GetDlgItem(hwnd, IDOK), feedback.can_save.into());
    }
    feedback.can_save
}

pub(super) fn form(editor: Editor) -> Option<Fields> {
    let mut data = Form {
        editor,
        layout: Layout::default(),
        result: Cell::new(None),
    };
    // DialogBoxParamW is synchronous. The dialog never outlives this stack frame.
    let result = unsafe {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES | ICC_UPDOWN_CLASS,
        };
        if InitCommonControlsEx(&controls) == 0 {
            error("Cannot initialize the time controls.");
            return None;
        }
        DialogBoxParamW(
            GetModuleHandleW(std::ptr::null()),
            100 as *const u16,
            null_mut(),
            Some(dialog_proc),
            (&mut data as *mut Form) as isize,
        )
    };
    if result == -1 {
        error(&std::io::Error::last_os_error().to_string());
    }
    data.result.take()
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            let form = &mut *(lparam as *mut Form);
            initialize(hwnd, &form.editor);
            form.layout = Layout::measure(hwnd);
            form.layout
                .arrange(hwnd, form.editor.initial.expanded(), true);
            refresh(hwnd, form, &form.editor.initial);
            // Ignore synchronous change notifications until the form is fully populated.
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam);
            return 1;
        }
        let Some(form) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Form).as_ref() else {
            return 0;
        };
        match msg {
            WM_COMMAND => {
                let id = (wparam & 0xffff) as i32;
                let event = (wparam >> 16) as u32;
                if id == IDCANCEL {
                    EndDialog(hwnd, IDCANCEL as isize);
                    return 1;
                }
                if !matches!(event, BN_CLICKED | CBN_SELCHANGE | EN_CHANGE) {
                    return 0;
                }
                let mut fields = read_fields(hwnd);
                if MENUS.contains(&id) && event == CBN_SELCHANGE {
                    if let Some(custom) = form.editor.customize(&fields) {
                        set_custom(hwnd, custom);
                        fields = read_fields(hwnd);
                    }
                    form.layout.arrange(hwnd, fields.expanded(), false);
                }
                if refresh(hwnd, form, &fields) && id == IDOK {
                    form.result.set(Some(fields));
                    EndDialog(hwnd, IDOK as isize);
                }
            }
            WM_NOTIFY if lparam != 0 && (*(lparam as *const NMHDR)).code == DTN_DATETIMECHANGE => {
                refresh(hwnd, form, &read_fields(hwnd));
            }
            WM_TIMER if wparam == CLOCK => {
                refresh(hwnd, form, &read_fields(hwnd));
                SetTimer(hwnd, CLOCK, super::until_next_minute(), None);
            }
            _ => return 0,
        }
        1
    }
}
