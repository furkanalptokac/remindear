use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::HWND, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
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

struct Form<'a> {
    caption: &'a str,
    fields: &'a mut [String; 3],
}

pub fn form(caption: &str, fields: &mut [String; 3]) -> bool {
    let mut data = Form { caption, fields };
    // DialogBoxParamW is synchronous. The dialog never outlives this stack frame.
    let result = unsafe {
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
    result == IDOK as isize
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    // The WM_INITDIALOG parameter points to the Form owned by form() above.
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam);
                let data = &*(lparam as *const Form);
                SetWindowTextW(hwnd, wide(data.caption).as_ptr());
                for (index, value) in data.fields.iter().enumerate() {
                    SetDlgItemTextW(hwnd, 101 + index as i32, wide(value).as_ptr());
                }
            }
            WM_COMMAND => {
                let command = (wparam & 0xffff) as i32;
                if command == IDOK {
                    let data = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Form);
                    for (index, value) in data.fields.iter_mut().enumerate() {
                        let mut text = [0; 512];
                        let len = GetDlgItemTextW(
                            hwnd,
                            101 + index as i32,
                            text.as_mut_ptr(),
                            text.len() as i32,
                        );
                        *value = String::from_utf16_lossy(&text[..len as usize]);
                    }
                } else if command != IDCANCEL {
                    return 0;
                }
                EndDialog(hwnd, command as isize);
            }
            _ => return 0,
        }
    }
    1
}
