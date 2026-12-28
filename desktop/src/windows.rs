//! Windows: a click-through layered window for the cat, a mouse hook for input
//! and blank system cursors in place of the arrow.

use crate::log::Log;
use crate::menu::{Event, Tray};
use catcursor::canvas::{pt, Point};
use catcursor::engine::{Button, Engine, Input, LIVE_INTERVAL};
use catcursor::leash::Rect;
use catcursor::settings::Settings;
use std::cell::RefCell;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tiny_skia::{Color, Pixmap};
use windows::core::{w, Error, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSE_INPUT: u32 = WM_APP + 1;
const TIMER: usize = 1;
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("CatCursor");

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, pid] = &args[..] {
        if flag == "--watchdog" {
            watch(pid.parse().unwrap_or(0));
            return;
        }
    }
    unsafe {
        // Only one cat at a time.
        let _single = CreateMutexW(None, true, w!("CatCursor.Single"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    restore_cursors(); // in case an earlier run ended badly
    std::thread::spawn(watch_volume);

    let app = App::new().expect("the overlay windows can be created");
    let timer_window = app.cat.window;
    APP.set(Some(app));
    unsafe {
        SetTimer(Some(timer_window), TIMER, LIVE_INTERVAL, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    APP.set(None);
    restore_cursors();
}

/* ------------------------------------------------------------ mouse input */

// Written by the hook, read by the next step.
static INPUT_PENDING: AtomicBool = AtomicBool::new(false);
static HOOK_CALLS: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicU32 = AtomicU32::new(0);
static SCROLLED: AtomicI32 = AtomicI32::new(0);
static TARGET: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        HOOK_CALLS.fetch_add(1, Relaxed);
        match wparam.0 as u32 {
            WM_LBUTTONDOWN => PRESSED.store(1, Relaxed),
            WM_RBUTTONDOWN => PRESSED.store(2, Relaxed),
            WM_MBUTTONDOWN => PRESSED.store(3, Relaxed),
            // Wheel up is positive here, but the cat counts downwards.
            WM_MOUSEWHEEL => SCROLLED.store(if (info.mouseData >> 16) as i16 > 0 { -1 } else { 1 }, Relaxed),
            WM_MOUSEHWHEEL => SCROLLED.store(if (info.mouseData >> 16) as i16 > 0 { 1 } else { -1 }, Relaxed),
            _ => {}
        }
        // Keep the hook quick: the window does the work, once per batch.
        if !INPUT_PENDING.swap(true, Relaxed) {
            let window = HWND(TARGET.load(Relaxed) as isize as *mut c_void);
            let _ = unsafe { PostMessageW(Some(window), WM_MOUSE_INPUT, WPARAM(0), LPARAM(0)) };
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

struct MouseHook {
    hook: Option<HHOOK>,
    calls: u32,
    last_alive: Instant,
}

impl MouseHook {
    fn install() -> Self {
        let hook = unsafe {
            GetModuleHandleW(None)
                .and_then(|module| SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(module.into()), 0))
                .ok()
        };
        MouseHook { hook, calls: HOOK_CALLS.load(Relaxed), last_alive: Instant::now() }
    }

    /// Windows silently drops hooks that once answered too slowly, for example
    /// after sleep. Sets it up again if the mouse moves without any calls.
    fn check(&mut self, moved: bool) {
        let calls = HOOK_CALLS.load(Relaxed);
        if calls != self.calls || !moved {
            if calls != self.calls {
                self.last_alive = Instant::now();
            }
            self.calls = calls;
        } else if self.last_alive.elapsed() > Duration::from_secs(5) {
            *self = Self::install();
        }
    }
}

impl Drop for MouseHook {
    fn drop(&mut self) {
        if let Some(hook) = self.hook {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
    }
}

fn buttons_held() -> [bool; 3] {
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    // This reports physical buttons, everything else logical ones.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (left, right) = if swapped { (VK_RBUTTON, VK_LBUTTON) } else { (VK_LBUTTON, VK_RBUTTON) };
    [down(left), down(right), down(VK_MBUTTON)]
}

/* --------------------------------------------------------- system pointers */

/// Pointers that only say "here is the mouse"; the cat can stand in for them.
const PLAIN: [PCWSTR; 3] = [IDC_ARROW, IDC_HAND, IDC_APPSTARTING];
/// Pointers whose shape carries information.
const SPECIAL: [PCWSTR; 11] = [
    IDC_IBEAM, IDC_WAIT, IDC_CROSS, IDC_UPARROW, IDC_SIZENWSE, IDC_SIZENESW, IDC_SIZEWE, IDC_SIZENS,
    IDC_SIZEALL, IDC_NO, IDC_HELP,
];

#[derive(Clone, Copy, PartialEq)]
enum Hidden {
    None,
    Plain,
    All,
}

impl Hidden {
    fn pointers(self) -> impl Iterator<Item = PCWSTR> {
        let (plain, special) = match self {
            Hidden::None => (0, 0),
            Hidden::Plain => (PLAIN.len(), 0),
            Hidden::All => (PLAIN.len(), SPECIAL.len()),
        };
        PLAIN.into_iter().take(plain).chain(SPECIAL.into_iter().take(special))
    }
}

fn restore_cursors() {
    let _ = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
}

/// Replaces system pointers with blank ones. That affects the whole session and
/// outlives this process, so a second process undoes it if this one dies.
struct Pointers {
    hidden: Hidden,
    watchdog: bool,
}

impl Pointers {
    fn hide(&mut self, wanted: Hidden) {
        if wanted == self.hidden {
            return;
        }
        if wanted != Hidden::None && !self.watchdog {
            // Without the safety net the pointer rather stays visible.
            if start_watchdog().is_err() {
                return;
            }
            self.watchdog = true;
        }
        restore_cursors();
        self.hidden = wanted;
        self.apply();
    }

    fn apply(&self) {
        for id in self.hidden.pointers() {
            let (and, xor) = ([0xFFu8; 128], [0u8; 128]);
            unsafe {
                if let Ok(blank) = CreateCursor(None, 0, 0, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast()) {
                    // The identifiers of both functions are the same numbers.
                    let _ = SetSystemCursor(blank, SYSTEM_CURSOR_ID(id.0 as usize as u32));
                }
            }
        }
    }

    fn look(&self) -> Look {
        let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        if unsafe { GetCursorInfo(&mut info) }.is_err() {
            return Look { visible: true, blank: self.hidden != Hidden::None, busy: false };
        }
        let is = |id| unsafe { LoadCursorW(None, id) }.is_ok_and(|cursor| cursor == info.hCursor);
        Look {
            // Also false while the user touches the screen instead.
            visible: info.flags == CURSOR_SHOWING,
            blank: self.hidden.pointers().any(is),
            busy: is(IDC_APPSTARTING) || is(IDC_WAIT),
        }
    }
}

struct Look {
    visible: bool, // the app under the mouse wants a pointer
    blank: bool,   // it asked for one that is replaced
    busy: bool,
}

fn start_watchdog() -> std::io::Result<()> {
    Command::new(std::env::current_exe()?)
        .args(["--watchdog", &std::process::id().to_string()])
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map(drop)
}

fn watch(pid: u32) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, INFINITE);
        }
    }
    restore_cursors();
}

/* ---------------------------------------------------------------- windows */

/// A window that shows a picture with transparency and ignores the mouse.
struct Overlay {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u8,
    picture: Pixmap,
    position: (i32, i32),
    shown: bool,
}

impl Overlay {
    fn new() -> Result<Self> {
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_procedure),
                hInstance: module,
                lpszClassName: w!("CatCursor"),
                ..Default::default()
            };
            RegisterClassW(&class); // fails harmlessly for the second window
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let window = CreateWindowExW(
                style, class.lpszClassName, w!("Cat Cursor"), WS_POPUP, 0, 0, 1, 1, None, None, Some(module), None)?;
            Ok(Overlay {
                window,
                dc: CreateCompatibleDC(None),
                bitmap: HBITMAP::default(),
                pixels: std::ptr::null_mut(),
                picture: Pixmap::new(1, 1).expect("the size is valid"),
                position: (0, 0),
                shown: false,
            })
        }
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if !self.pixels.is_null() && (self.picture.width(), self.picture.height()) == (width, height) {
            return Ok(());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top row first
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            SelectObject(self.dc, bitmap.into());
            let _ = DeleteObject(self.bitmap.into());
            self.bitmap = bitmap;
            self.pixels = pixels.cast();
        }
        self.picture = Pixmap::new(width, height).expect("the size is valid");
        Ok(())
    }

    /// Draws a new picture and puts it on the screen.
    fn draw(&mut self, (width, height): (u32, u32), paint: impl FnOnce(&mut Pixmap)) -> Result<()> {
        self.resize(width, height)?;
        self.picture.fill(Color::TRANSPARENT);
        paint(&mut self.picture);
        let source = self.picture.data();
        // Both sides hold premultiplied colours, in RGBA and BGRA order.
        let target = unsafe { std::slice::from_raw_parts_mut(self.pixels, source.len()) };
        for (to, from) in target.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
            to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let position = POINT { x: self.position.0, y: self.position.1 };
        let size = SIZE { cx: width as i32, cy: height as i32 };
        unsafe {
            UpdateLayeredWindow(
                self.window, None, Some(&position), Some(&size), Some(self.dc), Some(&POINT::default()),
                COLORREF(0), Some(&blend), ULW_ALPHA)
        }
    }

    fn move_to(&mut self, x: i32, y: i32) {
        if self.position == (x, y) {
            return;
        }
        self.position = (x, y);
        // Going to the top every time keeps the cat above new menus.
        let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING;
        let _ = unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), x, y, 0, 0, flags) };
    }

    fn show(&mut self, shown: bool) {
        if self.shown != shown {
            self.shown = shown;
            let _ = unsafe { ShowWindow(self.window, if shown { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

unsafe extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = match message {
        WM_TIMER => with_app(App::step),
        WM_MOUSE_INPUT => {
            INPUT_PENDING.store(false, Relaxed);
            with_app(App::on_mouse_input)
        }
        // Something reloaded the system pointers, for example a new theme.
        WM_SETTINGCHANGE => with_app(|app| app.pointers.apply()),
        WM_ENDSESSION => {
            restore_cursors();
            true
        }
        _ => false,
    };
    if handled {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/* -------------------------------------------------------------------- app */

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Skips the call if the app is busy, which happens when Windows sends a
/// message in the middle of another one.
fn with_app(action: impl FnOnce(&mut App)) -> bool {
    APP.with(|app| match app.try_borrow_mut().as_deref_mut() {
        Ok(Some(app)) => {
            action(app);
            true
        }
        _ => false,
    })
}

struct App {
    started: Instant,
    engine: Engine,
    cat: Overlay,
    dot: Overlay,
    dot_size: i32,
    pointers: Pointers,
    hook: MouseHook,
    tray: Option<Tray>,
    autostart: bool,
    held: [bool; 3],
    last_press: Instant,
    pointer: Point,
    interval: u32,
    restyled: bool, // the settings changed
    log: Log,
}

impl App {
    fn new() -> Result<Self> {
        let settings = Settings::load();
        let autostart = autostart_enabled();
        let mut log = Log::from_args();
        let tray = Tray::new(&settings, autostart).map_err(|e| log.error(&format!("tray icon: {e}"))).ok();
        let pointer = pointer_position().unwrap_or_default();
        let mut engine = Engine::new(settings, 0.0, pointer);
        engine.german = sys_locale::get_locale().is_some_and(|l| l.starts_with("de"));
        let cat = Overlay::new()?;
        let dot = Overlay::new()?;
        TARGET.store(cat.window.0 as isize as i32, Relaxed); // window handles fit in 32 bits
        Ok(App {
            started: Instant::now(),
            engine,
            cat,
            dot,
            dot_size: 0,
            pointers: Pointers { hidden: Hidden::None, watchdog: false },
            hook: MouseHook::install(),
            tray,
            autostart,
            held: [false; 3],
            last_press: Instant::now(),
            pointer,
            interval: LIVE_INTERVAL,
            restyled: false,
            log,
        })
    }

    /// Follows every mouse event directly, independent of the timer.
    fn on_mouse_input(&mut self) {
        if self.interval != LIVE_INTERVAL {
            self.step();
        }
        if let Some(pointer) = pointer_position() {
            self.place(pointer);
        }
    }

    fn step(&mut self) {
        self.handle_menu();
        // Not available while the lock screen or a UAC prompt is up.
        let Some(pointer) = pointer_position() else {
            self.cat.show(false);
            self.dot.show(false);
            return;
        };
        let moved = pointer != self.pointer;
        self.pointer = pointer;
        self.hook.check(moved);

        let (monitor, frame) = monitor_at(pointer);
        let scale = scale_of(monitor);
        let rescaled = scale != self.engine.scale;
        self.engine.scale = scale;
        let look = self.pointers.look();

        let pressed = self.take_press();
        let restyled = std::mem::take(&mut self.restyled);
        let changed = self.engine.step(self.started.elapsed().as_secs_f64(), Input {
            pointer,
            pressed,
            held: self.held,
            scroll: match SCROLLED.swap(0, Relaxed) {
                0 => None,
                direction => Some(direction as f64),
            },
            monitor: frame,
            volume: system_volume(),
            loading: look.busy,
        });

        let settings = &self.engine.settings;
        let visible = look.visible && !(settings.hide_in_fullscreen && is_fullscreen(monitor));
        self.pointers.hide(match settings {
            _ if !visible => Hidden::None,
            s if s.show_system_pointer => Hidden::None,
            s if s.show_special_pointers => Hidden::Plain,
            _ => Hidden::All,
        });
        let pointer_shown = !look.blank;
        let dot_visible = visible && settings.show_hotspot && !pointer_shown;

        if visible && (changed || rescaled || restyled || !self.cat.shown) {
            self.draw_cat();
        }
        if dot_visible && self.dot_size != self.engine.hotspot_size() {
            self.draw_dot();
        }
        let front = self.place(pointer);
        self.cat.show(visible);
        self.dot.show(dot_visible);
        self.log.note(self.engine.action(), visible, pointer_shown, pointer, front);

        if self.interval != self.engine.interval() {
            self.interval = self.engine.interval();
            unsafe { SetTimer(Some(self.cat.window), TIMER, self.interval, None) };
        }
    }

    /// Clicks come from the hook. Polling fills in for windows it can't see,
    /// such as those of programs that run as administrator.
    fn take_press(&mut self) -> Option<Button> {
        let before = std::mem::replace(&mut self.held, buttons_held());
        let all = [Button::Left, Button::Right, Button::Middle];
        let hooked = match PRESSED.swap(0, Relaxed) {
            0 => None,
            n => Some(all[n as usize - 1]),
        };
        let polled = (0..3).find(|&i| self.held[i] && !before[i]).map(|i| all[i]);
        let recent = self.last_press.elapsed() < Duration::from_millis(100);
        let press = hooked.or(polled.filter(|_| !recent));
        if press.is_some() {
            self.last_press = Instant::now();
        }
        press
    }

    fn place(&mut self, pointer: Point) -> Point {
        let front = self.engine.place(pointer);
        let (x, y) = self.engine.canvas(1.0).origin;
        self.cat.move_to(front.x.round() as i32 - x, front.y.round() as i32 - y);
        self.dot.move_to(pointer.x as i32 - self.dot_size, pointer.y as i32 - self.dot_size);
        front
    }

    fn draw_cat(&mut self) {
        let canvas = self.engine.canvas(1.0);
        let engine = &mut self.engine;
        let result = self.cat.draw((canvas.width, canvas.height), |p| engine.paint(&mut p.as_mut(), 1.0));
        if let Err(e) = result {
            self.log.error(&format!("drawing the cat: {e}"));
        }
    }

    fn draw_dot(&mut self) {
        self.dot_size = self.engine.hotspot_size();
        let size = 2 * self.dot_size as u32;
        let engine = &self.engine;
        if let Err(e) = self.dot.draw((size, size), |p| engine.paint_hotspot(&mut p.as_mut())) {
            self.log.error(&format!("drawing the marker: {e}"));
        }
    }

    fn handle_menu(&mut self) {
        while let Some(event) = self.tray.as_ref().and_then(|t| t.next(&self.engine.settings, self.autostart)) {
            match event {
                Event::Changed(settings) => {
                    self.engine.settings = settings;
                    if let Err(e) = self.engine.settings.save() {
                        self.log.error(&format!("saving settings: {e}"));
                    }
                    self.restyled = true;
                }
                Event::Autostart(on) => {
                    if let Err(e) = set_autostart(on) {
                        self.log.error(&format!("start at login: {e}"));
                    }
                    self.autostart = autostart_enabled();
                }
                Event::Quit => unsafe { PostQuitMessage(0) },
            }
            if let Some(tray) = &self.tray {
                tray.show(&self.engine.settings, self.autostart);
            }
        }
    }
}

/* ---------------------------------------------------------- surroundings */

fn pointer_position() -> Option<Point> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some(pt(p.x as f64, p.y as f64))
}

fn monitor_at(p: Point) -> (HMONITOR, Option<Rect>) {
    let monitor = unsafe { MonitorFromPoint(POINT { x: p.x as i32, y: p.y as i32 }, MONITOR_DEFAULTTONEAREST) };
    (monitor, monitor_rect(monitor).map(|r| Rect {
        left: r.left as f64,
        top: r.top as f64,
        right: r.right as f64,
        bottom: r.bottom as f64,
    }))
}

fn monitor_rect(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(info.rcMonitor)
}

fn scale_of(monitor: HMONITOR) -> f64 {
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x.max(48) as f64 / 96.0
}

/// Whether the active window fills this monitor completely. Maximised windows
/// can do that too if the taskbar hides itself, but they have a title bar.
fn is_fullscreen(monitor: HMONITOR) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || MonitorFromWindow(window, MONITOR_DEFAULTTONULL) != monitor {
            return false;
        }
        let mut class = [0u16; 32];
        let length = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        if class == "Progman" || class == "WorkerW" {
            return false; // the desktop itself
        }
        if GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
            return false;
        }
        let mut r = RECT::default();
        let Some(m) = monitor_rect(monitor) else { return false };
        GetWindowRect(window, &mut r).is_ok()
            && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

const UNKNOWN: u32 = u32::MAX;
static VOLUME: AtomicU32 = AtomicU32::new(UNKNOWN);

fn system_volume() -> Option<f64> {
    match VOLUME.load(Relaxed) {
        UNKNOWN => None,
        thousandths => Some(thousandths as f64 / 1000.0),
    }
}

/// Runs in its own thread, because sound drivers sometimes take their time.
fn watch_volume() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        loop {
            // Looks up the output device again regularly; it may have changed.
            if let Ok(endpoint) = volume_control() {
                for _ in 0..20 {
                    let level = endpoint.GetMasterVolumeLevelScalar();
                    let muted = endpoint.GetMute().is_ok_and(|m| m.as_bool());
                    let Ok(level) = level else { break };
                    VOLUME.store(if muted { 0 } else { (level * 1000.0).round() as u32 }, Relaxed);
                    std::thread::sleep(Duration::from_millis(150));
                }
            } else {
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    }
}

fn volume_control() -> Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}

fn autostart_enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

fn set_autostart(on: bool) -> Result<()> {
    unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|_| Error::from(E_FAIL))?;
            let command = HSTRING::from(format!("\"{}\"", exe.display()));
            let bytes = (command.len() as u32 + 1) * 2;
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ.0, Some(command.as_ptr().cast()), bytes).ok()
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME).ok()
        }
    }
}
