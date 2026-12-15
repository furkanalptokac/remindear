#![cfg_attr(windows, windows_subsystem = "windows")]

mod availability;
mod dialog;
#[cfg(target_os = "linux")]
mod linux_notifications;
mod menu;
mod schedule;
#[cfg(windows)]
mod windows_notifications;

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use menu::{Action, Actions};
use schedule::{Change, Schedule};
use std::{
    fs::{self, File},
    io::Cursor,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    time::SystemTime,
};
use tao::{
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, menu::MenuEvent};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

enum Message {
    Menu(MenuEvent),
    Refresh,
    Resumed,
    Error(String),
}

struct Timer {
    schedule: Mutex<Schedule>,
    changed: Condvar,
}

impl Timer {
    // Editing opens a modal dialog. Keep the timer independent of the UI event loop.
    fn run(&self, proxy: EventLoopProxy<Message>) {
        let mut schedule = self.schedule.lock().unwrap();
        let mut reported_error = false;
        loop {
            let now = SystemTime::now();
            match schedule.delay(now) {
                None => schedule = self.changed.wait(schedule).unwrap(),
                Some(delay) if !delay.is_zero() => {
                    schedule = self.changed.wait_timeout(schedule, delay).unwrap().0;
                }
                _ => {
                    let resumed = schedule.is_paused();
                    let due = schedule.advance(now);
                    drop(schedule);
                    let _ = proxy.send_event(if resumed {
                        Message::Resumed
                    } else {
                        Message::Refresh
                    });
                    for (title, message) in due {
                        match notify(&title, &message) {
                            Ok(()) => reported_error = false,
                            Err(e) if !reported_error => {
                                let _ = proxy.send_event(Message::Error(e.to_string()));
                                reported_error = true;
                            }
                            Err(_) => {}
                        }
                    }
                    schedule = self.schedule.lock().unwrap();
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn notify(title: &str, body: &str) -> Result<()> {
    use mac_usernotifications::{Notification, blocking};

    if !blocking::request_auth()? {
        return Err("Allow notifications for Remindear in System Settings.".into());
    }
    // Both callers run on workers. Wait only for submission, since the response
    // API can mistake a busy AppKit run loop for a stopped main thread.
    blocking::send(Notification::new().title(title).message(body))?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn notify(title: &str, body: &str) -> Result<()> {
    let mut notification = notify_rust::Notification::new();
    #[cfg(target_os = "linux")]
    linux_notifications::configure(&mut notification);
    // On Windows appname alone leaves notify-rust using PowerShell's identity.
    #[cfg(windows)]
    notification.app_id(windows_notifications::APP_ID);
    notification
        .appname("Remindear")
        .summary(title)
        .body(body)
        .show()?;
    Ok(())
}

struct App {
    _lock: File,
    path: PathBuf,
    timer: Arc<Timer>,
    startup: AutoLaunch,
    proxy: EventLoopProxy<Message>,
    tray: TrayIcon,
    actions: Actions,
    #[cfg(target_os = "macos")]
    _shortcuts: tray_icon::menu::Menu,
}

impl App {
    fn start(proxy: EventLoopProxy<Message>) -> Result<Option<Self>> {
        let dir = dirs::config_dir()
            .ok_or("Missing configuration directory")?
            .join("Remindear");
        fs::create_dir_all(&dir)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("remindear.lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let path = dir.join("reminders.json");
        let schedule = Schedule::load(&path, SystemTime::now())
            .map_err(|e| format!("Cannot load {}. {e}", path.display()))?;
        #[cfg(windows)]
        windows_notifications::register()
            .map_err(|e| format!("Cannot register Remindear for Windows notifications. {e}"))?;
        let executable = std::env::current_exe()?;
        // The AppImage mount disappears on exit. Register the outer file for login.
        #[cfg(target_os = "linux")]
        let executable = match (std::env::var_os("APPDIR"), std::env::var_os("APPIMAGE")) {
            (Some(dir), Some(image)) if executable.starts_with(&dir) => PathBuf::from(image),
            _ => executable,
        };
        let startup = AutoLaunchBuilder::new()
            .set_app_name("Remindear")
            .set_app_path(executable.to_str().ok_or("Invalid application path")?)
            .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
            .build()?;
        let (menu, actions) = Actions::build(&schedule, startup.is_enabled().unwrap_or(false))?;
        let builder = TrayIconBuilder::new()
            .with_tooltip("Remindear")
            .with_menu(Box::new(menu));
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(icon()?);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon()?);
        let tray = builder.build()?;
        let events = proxy.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = events.send_event(Message::Menu(event));
        })));
        let timer = Arc::new(Timer {
            schedule: Mutex::new(schedule),
            changed: Condvar::new(),
        });
        let worker = timer.clone();
        let events = proxy.clone();
        std::thread::Builder::new()
            .name("reminders".into())
            .spawn(move || worker.run(events))?;
        Ok(Some(Self {
            _lock: lock,
            path,
            timer,
            startup,
            proxy,
            tray,
            actions,
            #[cfg(target_os = "macos")]
            _shortcuts: menu::editing_shortcuts()?,
        }))
    }

    fn perform(&self, action: Action) -> Result<()> {
        let change = match action {
            Action::Edit(index) => {
                let editor = {
                    let schedule = self.timer.schedule.lock().unwrap();
                    dialog::Editor::from_schedule(&schedule, index)
                };
                let Some(r) = editor.run() else {
                    return Ok(());
                };
                Change::Save(index, r)
            }
            Action::Delete(i) => {
                let title = self.timer.schedule.lock().unwrap().reminders[i]
                    .title
                    .clone();
                if !dialog::confirm(&title) {
                    return Ok(());
                }
                Change::Delete(i)
            }
            Action::Toggle(i) => Change::Toggle(i),
            Action::Pause(mode) => Change::Pause(mode),
            Action::Snooze(i, mins) => Change::Snooze(i, mins),
            Action::Startup => {
                if self.startup.is_enabled()? {
                    self.startup.disable()?;
                } else {
                    self.startup.enable()?;
                }
                return Ok(());
            }
            Action::Test => {
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    if let Err(e) = notify("Remindear", "Your reminders will appear here.") {
                        let _ = proxy.send_event(Message::Error(e.to_string()));
                    }
                });
                return Ok(());
            }
            Action::Quit => unreachable!(),
        };
        self.timer
            .schedule
            .lock()
            .unwrap()
            .commit(&self.path, change, SystemTime::now())?;
        self.timer.changed.notify_one();
        Ok(())
    }

    fn rebuild(&mut self) -> Result<()> {
        let (menu, actions) = Actions::build(
            &self.timer.schedule.lock().unwrap(),
            self.startup.is_enabled().unwrap_or(false),
        )?;
        self.tray.set_menu(Some(Box::new(menu)));
        self.actions = actions;
        Ok(())
    }
}

fn icon() -> Result<Icon> {
    #[cfg(target_os = "macos")]
    let bytes = include_bytes!("../build/tray-template.png");
    #[cfg(not(target_os = "macos"))]
    let bytes = include_bytes!("../build/tray.png");

    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info()?;
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data)?;
    Ok(Icon::from_rgba(data, info.width, info.height)?)
}

fn main() {
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let event_loop = {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        let mut event_loop = event_loop;
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
        event_loop.set_dock_visibility(false);
        event_loop.set_activate_ignoring_other_apps(false);
        event_loop
    };
    let proxy = event_loop.create_proxy();
    let mut app = None;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        if let Event::NewEvents(StartCause::Init) = event {
            match App::start(proxy.clone()) {
                Ok(Some(started)) => app = Some(started),
                Ok(None) => *flow = ControlFlow::Exit,
                Err(e) => {
                    dialog::error(&e.to_string());
                    *flow = ControlFlow::ExitWithCode(1);
                }
            }
        }
        let Some(app) = app.as_mut() else {
            return;
        };
        match event {
            Event::UserEvent(Message::Menu(event)) => {
                let Some(&action) = app.actions.commands.get(&event.id) else {
                    return;
                };
                if matches!(action, Action::Quit) {
                    *flow = ControlFlow::Exit;
                    return;
                }
                if let Err(e) = app.perform(action) {
                    dialog::error(&e.to_string());
                }
                if let Err(e) = app.rebuild() {
                    dialog::error(&e.to_string());
                    *flow = ControlFlow::ExitWithCode(1);
                }
            }
            Event::UserEvent(Message::Resumed) => {
                if let Err(e) = app.rebuild() {
                    dialog::error(&e.to_string());
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Message::Refresh) => {
                app.actions
                    .update_times(&app.timer.schedule.lock().unwrap());
            }
            Event::UserEvent(Message::Error(reason)) => dialog::error(&reason),
            _ => {}
        }
    });
}
