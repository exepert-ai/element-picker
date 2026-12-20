//! The picking session and the hidden main window that receives the
//! hotkey, the tray icon's clicks, the hooks' events and the worker's
//! results. Tray mode and `element-picker pick` share all of it.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;
use std::time::Duration;

use element_picker_core::Pick;
use element_picker_uia::desktop::{
    self, HookEvent, MenuItem, Msg, PickHooks, Tray, Window, WindowSpec, create_window, popup_menu, style,
};

use crate::cli::Format;
use crate::config::Config;
use crate::hotkey::Hotkey;
use crate::overlay::Overlay;
use crate::panel;
use crate::worker::{Done, Job, Worker};

const HOOK_BASE: u32 = 0;
const WORKER_DONE: u32 = 20;
const TIMER_DEADLINE: usize = 1;
const TIMER_RELEASE: usize = 2;
const TIMER_SELFTEST: usize = 3;
const TIMER_WATCHDOG: usize = 4;
const TIMER_CLIPBOARD: usize = 5;
/// Another copy started: show the panel.
pub const SHOW_PANEL: u32 = 30;
/// The main window's title, by which a second copy finds the first.
pub const MAIN_TITLE: &str = "element-picker (tray)";
/// How long a UI Automation pick may take before it counts as hung.
const WATCHDOG_MS: u32 = 15_000;
/// `x,y`: in `element-picker pick`, picks that point by itself after a
/// moment, the way a click there would (for tests; no input is sent).
const SELFTEST_ENV: &str = "ELEMENT_PICKER_SELFTEST_PICK";
const HOTKEY_ID: i32 = 1;

const MENU_PICK: u16 = 1;
const MENU_PANEL: u16 = 2;
const MENU_SETTINGS: u16 = 3;
const MENU_RELOAD: u16 = 4;
const MENU_QUIT: u16 = 9;

const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Lives in the tray; picks go to the clipboard and the panel.
    Tray,
    /// One pick, printed to stdout; exit code 0, or 2 on cancel/timeout.
    Once(Format),
}

pub struct App {
    mode: Mode,
    main: Window,
    worker: Worker,
    config: Config,
    hotkey: Option<Hotkey>,
    hotkey_problem: Option<String>,
    timeout: Duration,
    hooks: Option<PickHooks>,
    overlay: Option<Overlay>,
    picking: bool,
    awaiting_pick: bool,
    pending_exit: Option<i32>,
    panel: Rc<RefCell<panel::State>>,
    panel_window: Option<Window>,
    tray: Option<Tray>,
    last_point: (i32, i32),
    /// `--hotkey` given on the command line: wins over the settings file, also on reload.
    hotkey_override: Option<String>,
    /// A copy to retry while the clipboard is busy: text and attempts left.
    clipboard_retry: Option<(String, u32)>,
}

struct MainHandler {
    app: App,
}

impl desktop::Handler for MainHandler {
    fn message(&mut self, _window: Window, msg: Msg) -> Option<isize> {
        self.app.on_message(msg)
    }
}

/// Builds the app's hidden main window and its state. For `Mode::Once` the
/// pick starts at once.
pub fn start(mode: Mode, config: Config, hotkey_text: Option<String>) -> Result<(), String> {
    let spec = WindowSpec {
        title: MAIN_TITLE,
        style: style::POPUP,
        ex_style: style::EX_TOOLWINDOW,
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };
    // The window is created first, then its handler is swapped in once the
    // worker (which needs the window's id) exists.
    let main = create_window(&spec, Box::new(Placeholder))?;
    let worker = Worker::spawn(main, WORKER_DONE);
    let hotkey_override = hotkey_text.clone();
    let hotkey_text = hotkey_text.unwrap_or_else(|| config.hotkey.clone());
    let (hotkey, mut hotkey_problem) = match Hotkey::parse(&hotkey_text) {
        Ok(k) => (Some(k), None),
        Err(e) => (None, Some(format!("hotkey {e}"))),
    };
    let shown_hotkey = hotkey.map(|k| k.display()).unwrap_or_else(|| "The hotkey".into());
    let panel = Rc::new(RefCell::new(panel::State::new(&config.theme, &shown_hotkey)));
    {
        let mut s = panel.borrow_mut();
        s.timeout_s = config.timeout_s;
        s.clipboard_history = config.clipboard_history;
    }
    let mut app = App {
        mode,
        main,
        worker,
        timeout: Duration::from_secs(config.timeout_s as u64),
        config,
        hotkey,
        hotkey_problem: None,
        hooks: None,
        overlay: None,
        picking: false,
        awaiting_pick: false,
        pending_exit: None,
        panel,
        panel_window: None,
        tray: None,
        last_point: desktop::cursor_pos(),
        hotkey_override,
        clipboard_retry: None,
    };
    match mode {
        Mode::Tray => {
            if let Some(k) = app.hotkey
                && !main.register_hotkey(HOTKEY_ID, k.mods | desktop::modifiers::NOREPEAT, k.vk)
            {
                hotkey_problem = Some(format!("{} is taken by another program", k.display()));
            }
            app.hotkey_problem = hotkey_problem;
            app.tray = Tray::add(main, &app.tray_tip());
            if app.tray.is_none() {
                return Err("could not add the tray icon".into());
            }
            if let Some(problem) = &app.hotkey_problem {
                desktop::message_box(
                    "element-picker",
                    &format!(
                        "{problem}. Pick from the tray icon, or set another hotkey in the settings file (tray menu)."
                    ),
                );
            }
        }
        Mode::Once(_) => app.start_pick(),
    }
    desktop::replace_handler(main, Box::new(MainHandler { app }));
    Ok(())
}

struct Placeholder;
impl desktop::Handler for Placeholder {
    fn message(&mut self, _w: Window, _m: Msg) -> Option<isize> {
        None
    }
}

/// Sets the timeout of `element-picker pick`.
pub fn once_config(mut config: Config, timeout_s: u32) -> Config {
    config.timeout_s = timeout_s;
    config
}

impl App {
    fn tray_tip(&self) -> String {
        match (self.hotkey, &self.hotkey_problem) {
            (Some(k), None) => format!("element-picker: {} picks an element", k.display()),
            _ => "element-picker: click to pick an element".into(),
        }
    }

    fn on_message(&mut self, msg: Msg) -> Option<isize> {
        match msg {
            Msg::Hotkey(HOTKEY_ID) => {
                self.start_pick();
                Some(0)
            }
            Msg::Tray(WM_LBUTTONUP) => {
                self.start_pick();
                Some(0)
            }
            Msg::Tray(WM_RBUTTONUP) => {
                self.tray_menu();
                Some(0)
            }
            Msg::App { n: WORKER_DONE, .. } => {
                for done in self.worker.take() {
                    self.on_done(done);
                }
                Some(0)
            }
            Msg::App { n, lparam, .. } if n < WORKER_DONE => {
                let event = self.hooks.as_ref().and_then(|h| h.decode(n, lparam));
                if let Some(e) = event {
                    self.on_hook(e);
                }
                Some(0)
            }
            Msg::Timer(TIMER_DEADLINE) => {
                self.main.kill_timer(TIMER_DEADLINE);
                if self.picking {
                    self.stop_picking();
                    self.cancelled("timed out");
                }
                Some(0)
            }
            Msg::Timer(TIMER_SELFTEST) => {
                self.main.kill_timer(TIMER_SELFTEST);
                let point = std::env::var(SELFTEST_ENV).ok().and_then(|v| {
                    let (x, y) = v.split_once(',')?;
                    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
                });
                if let (Some((x, y)), Some(h)) = (point, &self.hooks) {
                    h.post_test_pick(x, y);
                }
                Some(0)
            }
            Msg::Timer(TIMER_WATCHDOG) => {
                self.main.kill_timer(TIMER_WATCHDOG);
                if self.awaiting_pick {
                    // The UI Automation call never came back (an app that does
                    // not answer). Its thread is left behind; a new one serves
                    // the next pick.
                    self.awaiting_pick = false;
                    self.worker = Worker::spawn(self.main, WORKER_DONE);
                    self.failed(&format!("UI Automation did not answer within {} s", WATCHDOG_MS / 1000));
                    self.maybe_exit();
                }
                Some(0)
            }
            Msg::Timer(TIMER_CLIPBOARD) => {
                self.retry_clipboard();
                Some(0)
            }
            Msg::App { n: SHOW_PANEL, .. } => {
                let (x, y) = desktop::cursor_pos();
                self.show_panel(x, y);
                Some(0)
            }
            Msg::TaskbarCreated => {
                if let Some(t) = &self.tray {
                    t.readd(&self.tray_tip());
                }
                Some(0)
            }
            Msg::Timer(TIMER_RELEASE) => {
                // The release of a swallowed press never came: let go anyway.
                self.drop_hooks();
                Some(0)
            }
            // `taskkill /PID` (without /F) and a closing session end up here.
            Msg::Close => {
                self.shut_down();
                Some(0)
            }
            Msg::SettingChange => {
                if let Ok(mut s) = self.panel.try_borrow_mut() {
                    s.theme = crate::theme::resolve(&self.config.theme);
                }
                None
            }
            _ => None,
        }
    }

    fn start_pick(&mut self) {
        if self.picking || self.awaiting_pick || self.hooks.is_some() {
            return;
        }
        // The hooks expire on their own two seconds after the app's own deadline.
        match PickHooks::install(self.main, HOOK_BASE, self.timeout + Duration::from_secs(2)) {
            Ok(h) => self.hooks = Some(h),
            Err(e) => {
                self.failed(&format!("could not start picking: {e}"));
                return;
            }
        }
        self.overlay = Overlay::create().ok();
        self.picking = true;
        self.main.set_timer(TIMER_DEADLINE, self.timeout.as_millis() as u32);
        let (x, y) = desktop::cursor_pos();
        self.last_point = (x, y);
        self.worker.send(Job::Hover(x, y));
        if matches!(self.mode, Mode::Once(_)) && std::env::var_os(SELFTEST_ENV).is_some() {
            self.main.set_timer(TIMER_SELFTEST, 800);
        }
        if let Some(t) = &self.tray {
            t.set_tip("element-picker: picking (Esc cancels)");
        }
    }

    /// Ends picking: the highlight goes; the hooks stay until a swallowed
    /// press has had its release swallowed too.
    fn stop_picking(&mut self) {
        self.picking = false;
        self.main.kill_timer(TIMER_DEADLINE);
        self.overlay = None;
        if let Some(h) = &self.hooks {
            h.finish();
            if h.waiting_for_release() {
                self.main
                    .set_timer(TIMER_RELEASE, PickHooks::RELEASE_WAIT.as_millis() as u32);
            } else {
                self.drop_hooks();
            }
        }
        if let Some(t) = &self.tray {
            t.set_tip(&self.tray_tip());
        }
    }

    fn drop_hooks(&mut self) {
        self.main.kill_timer(TIMER_RELEASE);
        self.hooks = None;
        self.maybe_exit();
    }

    fn maybe_exit(&mut self) {
        if let Some(code) = self.pending_exit
            && self.hooks.is_none()
            && !self.awaiting_pick
        {
            desktop::quit(code);
        }
    }

    fn on_hook(&mut self, event: HookEvent) {
        match event {
            HookEvent::Move => {
                if self.picking
                    && let Some(h) = &self.hooks
                {
                    let p = h.pointer();
                    if p != self.last_point {
                        self.last_point = p;
                        self.worker.send(Job::Hover(p.0, p.1));
                    }
                }
            }
            HookEvent::Pick(x, y) => {
                if self.picking {
                    self.awaiting_pick = true;
                    self.stop_picking();
                    self.worker.send(Job::Pick(x, y));
                    self.main.set_timer(TIMER_WATCHDOG, WATCHDOG_MS);
                }
            }
            HookEvent::Cancel => {
                if self.picking {
                    self.stop_picking();
                    self.cancelled("cancelled");
                }
            }
            HookEvent::Expired => {
                if self.picking {
                    self.stop_picking();
                    self.cancelled("timed out");
                }
                self.drop_hooks();
            }
            HookEvent::Released => {
                if !self.picking {
                    self.drop_hooks();
                }
            }
        }
    }

    fn on_done(&mut self, done: Done) {
        match done {
            Done::Hover(hover) => {
                if !self.picking {
                    return;
                }
                let theme = self.panel.borrow().theme;
                if let Some(o) = &mut self.overlay {
                    match hover {
                        Some(h) if h.rect.2 > h.rect.0 && h.rect.3 > h.rect.1 => o.show(h.rect, &h.label, theme),
                        _ => o.hide(),
                    }
                }
            }
            Done::Pick(result) => {
                if !self.awaiting_pick {
                    // An answer that came after the watchdog gave up.
                    return;
                }
                self.main.kill_timer(TIMER_WATCHDOG);
                self.awaiting_pick = false;
                match *result {
                    Ok(pick) => self.picked(pick),
                    Err(e) => self.failed(&e),
                }
                self.maybe_exit();
            }
        }
    }

    fn picked(&mut self, pick: Pick) {
        match self.mode {
            Mode::Once(format) => {
                let text = match format {
                    Format::Markdown => pick.to_markdown(),
                    Format::Json => pick.to_json() + "\n",
                };
                let mut out = std::io::stdout();
                let _ = out.write_all(text.as_bytes());
                let _ = out.flush();
                self.pending_exit = Some(0);
            }
            Mode::Tray => {
                let markdown = pick.to_markdown();
                let copied = desktop::set_clipboard_text(self.main, &markdown, self.config.clipboard_history);
                if !copied {
                    // Another program holds the clipboard: try again shortly,
                    // from a timer (never by sleeping on this thread, which
                    // also runs the hooks).
                    self.clipboard_retry = Some((markdown, 5));
                    self.main.set_timer(TIMER_CLIPBOARD, 150);
                }
                let (x, y) = (
                    (pick.rect.left + pick.rect.width / 2.0) as i32,
                    (pick.rect.top + pick.rect.height / 2.0) as i32,
                );
                {
                    let mut s = self.panel.borrow_mut();
                    s.status = if copied {
                        "Markdown copied to the clipboard".into()
                    } else {
                        "The clipboard is busy; trying again".into()
                    };
                    s.push(pick, desktop::local_time_hms());
                }
                self.show_panel(x, y);
            }
        }
    }

    fn cancelled(&mut self, why: &str) {
        if let Mode::Once(_) = self.mode {
            eprintln!("element-picker: {why}");
            self.pending_exit = Some(2);
            self.maybe_exit();
        }
    }

    fn failed(&mut self, error: &str) {
        match self.mode {
            Mode::Once(_) => {
                eprintln!("element-picker: {error}");
                self.pending_exit = Some(1);
                self.maybe_exit();
            }
            Mode::Tray => {
                self.panel.borrow_mut().status = format!("Pick failed: {error}");
                let (x, y) = desktop::cursor_pos();
                self.show_panel(x, y);
            }
        }
    }

    fn show_panel(&mut self, x: i32, y: i32) {
        if self.panel_window.is_none() {
            self.panel_window = panel::create(self.panel.clone()).ok();
        }
        if let Some(w) = self.panel_window {
            panel::show_near(w, x, y);
        }
    }

    fn tray_menu(&mut self) {
        let pick_text = match self.hotkey {
            Some(k) if self.hotkey_problem.is_none() => format!("Pick an element\t{}", k.display()),
            _ => "Pick an element".to_string(),
        };
        let hotkey_line = match (&self.hotkey, &self.hotkey_problem) {
            (_, Some(problem)) => format!("Hotkey: {problem}"),
            (Some(k), None) => format!("Hotkey: {} (change it in the settings file)", k.display()),
            (None, None) => "No hotkey".to_string(),
        };
        let items = [
            MenuItem::Item {
                id: MENU_PICK,
                text: &pick_text,
            },
            MenuItem::Item {
                id: MENU_PANEL,
                text: "Show last picks",
            },
            MenuItem::Separator,
            MenuItem::Disabled(&hotkey_line),
            MenuItem::Item {
                id: MENU_SETTINGS,
                text: "Open the settings file",
            },
            MenuItem::Item {
                id: MENU_RELOAD,
                text: "Reload settings",
            },
            MenuItem::Separator,
            MenuItem::Item {
                id: MENU_QUIT,
                text: "Quit",
            },
        ];
        match popup_menu(self.main, &items) {
            Some(MENU_PICK) => self.start_pick(),
            Some(MENU_PANEL) => {
                let (x, y) = desktop::cursor_pos();
                self.show_panel(x, y);
            }
            Some(MENU_SETTINGS) => {
                if let Some(path) = Config::ensure_file() {
                    desktop::open_path(&path);
                }
            }
            Some(MENU_RELOAD) => self.reload(),
            Some(MENU_QUIT) => self.shut_down(),
            _ => {}
        }
    }

    /// Removes the hooks, the highlight, the tray icon and the hotkey, and quits.
    fn shut_down(&mut self) {
        self.hooks = None;
        self.overlay = None;
        self.tray = None;
        self.main.unregister_hotkey(HOTKEY_ID);
        desktop::quit(0);
    }

    fn retry_clipboard(&mut self) {
        let Some((text, left)) = self.clipboard_retry.take() else {
            self.main.kill_timer(TIMER_CLIPBOARD);
            return;
        };
        let status = if desktop::set_clipboard_text(self.main, &text, self.config.clipboard_history) {
            Some("Markdown copied to the clipboard")
        } else if left > 1 {
            self.clipboard_retry = Some((text, left - 1));
            None
        } else {
            Some("The clipboard stayed busy: use Copy Markdown")
        };
        if let Some(status) = status {
            self.main.kill_timer(TIMER_CLIPBOARD);
            self.panel.borrow_mut().status = status.into();
            if let Some(w) = self.panel_window {
                w.invalidate();
            }
        }
    }

    fn reload(&mut self) {
        let (config, problem) = Config::load();
        self.main.unregister_hotkey(HOTKEY_ID);
        self.hotkey_problem = problem;
        let hotkey_text = self.hotkey_override.clone().unwrap_or_else(|| config.hotkey.clone());
        self.hotkey = match Hotkey::parse(&hotkey_text) {
            Ok(k) => Some(k),
            Err(e) => {
                self.hotkey_problem = Some(format!("hotkey {e}"));
                None
            }
        };
        if let Some(k) = self.hotkey
            && !self
                .main
                .register_hotkey(HOTKEY_ID, k.mods | desktop::modifiers::NOREPEAT, k.vk)
        {
            self.hotkey_problem = Some(format!("{} is taken by another program", k.display()));
        }
        self.timeout = Duration::from_secs(config.timeout_s as u64);
        {
            let mut s = self.panel.borrow_mut();
            s.theme = crate::theme::resolve(&config.theme);
            s.theme_setting = config.theme.clone();
            s.hotkey = self.hotkey.map(|k| k.display()).unwrap_or_else(|| "The hotkey".into());
            s.timeout_s = config.timeout_s;
            s.clipboard_history = config.clipboard_history;
        }
        self.config = config;
        if let Some(t) = &self.tray {
            t.set_tip(&self.tray_tip());
        }
        if let Some(w) = self.panel_window {
            w.invalidate();
        }
    }
}

/// `element-picker at <x> <y> --panel`: shows one pick in the panel until it is closed.
pub fn show_one(pick: Pick, config: &Config) -> Result<(), String> {
    let state = Rc::new(RefCell::new(panel::State::new(
        &config.theme,
        &Hotkey::parse(&config.hotkey).map(|k| k.display()).unwrap_or_default(),
    )));
    let (x, y) = (
        (pick.rect.left + pick.rect.width / 2.0) as i32,
        (pick.rect.top + pick.rect.height / 2.0) as i32,
    );
    {
        let mut s = state.borrow_mut();
        s.close_quits = true;
        s.timeout_s = config.timeout_s;
        s.clipboard_history = config.clipboard_history;
        s.status = "Read with element-picker at (no interaction)".into();
        s.push(pick, desktop::local_time_hms());
    }
    let window = panel::create(state)?;
    panel::show_near(window, x, y);
    Ok(())
}
