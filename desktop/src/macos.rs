//! macOS: a click-through panel for the cat next to the normal mouse pointer.
//! Nothing here needs special permissions.

use crate::log::Log;
use crate::menu::{Event, Tray};
use block2::RcBlock;
use catcursor::canvas::{pt, Point};
use catcursor::engine::{Button, Engine, Input, LIVE_INTERVAL};
use catcursor::leash::Rect;
use catcursor::settings::Settings;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::*;
use objc2_foundation::*;
use objc2_quartz_core::{CALayer, CATransaction};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::time::{Duration, Instant};
use std::{fs, io};
use tiny_skia::{Color, Pixmap};

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main() runs on the main thread");
    let application = NSApplication::sharedApplication(mtm);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    // Otherwise macOS slows the timer down, because no window ever gets focus.
    let _activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("Animating the cat"));

    APP.set(Some(App::new(mtm)));
    let _monitors = watch_mouse();
    set_timer(LIVE_INTERVAL);
    application.run();
}

/* ------------------------------------------------------------ mouse input */

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    static PRESSED: Cell<Option<Button>> = const { Cell::new(None) };
    static SCROLLED: Cell<Option<f64>> = const { Cell::new(None) };
}

fn with_app(action: impl FnOnce(&mut App)) {
    APP.with(|app| {
        if let Ok(Some(app)) = app.try_borrow_mut().as_deref_mut() {
            autoreleasepool(|_| action(app));
        }
    });
}

fn set_timer(milliseconds: u32) {
    let seconds = milliseconds as f64 / 1000.0;
    let block = RcBlock::new(|_: NonNull<NSTimer>| with_app(App::step));
    let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(seconds, true, &block) };
    timer.setTolerance(seconds / 10.0);
    // The common modes keep the cat moving while a menu is open.
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    if let Some(old) = TIMER.replace(Some(timer)) {
        old.invalidate();
    }
}

/// Listens to mouse events of all apps. Keep the results alive.
fn watch_mouse() -> [Option<Retained<AnyObject>>; 2] {
    let mask = NSEventMask::MouseMoved
        | NSEventMask::LeftMouseDragged
        | NSEventMask::RightMouseDragged
        | NSEventMask::OtherMouseDragged
        | NSEventMask::LeftMouseDown
        | NSEventMask::RightMouseDown
        | NSEventMask::OtherMouseDown
        | NSEventMask::ScrollWheel;
    let everywhere = RcBlock::new(|event: NonNull<NSEvent>| on_mouse_event(unsafe { event.as_ref() }));
    // The one above leaves out this app's own menu.
    let here = RcBlock::new(|event: NonNull<NSEvent>| {
        on_mouse_event(unsafe { event.as_ref() });
        event.as_ptr()
    });
    [
        NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &everywhere),
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &here) },
    ]
}

fn on_mouse_event(event: &NSEvent) {
    match event.r#type() {
        NSEventType::LeftMouseDown => PRESSED.set(Some(Button::Left)),
        NSEventType::RightMouseDown => PRESSED.set(Some(Button::Right)),
        NSEventType::OtherMouseDown if event.buttonNumber() == 2 => PRESSED.set(Some(Button::Middle)),
        NSEventType::ScrollWheel => {
            let (x, y) = (event.scrollingDeltaX(), event.scrollingDeltaY());
            let delta = if y != 0.0 { y } else { x };
            if delta != 0.0 {
                SCROLLED.set(Some(-delta)); // up is positive here, but the cat counts downwards
            }
        }
        _ => {}
    }
    with_app(App::on_mouse_input);
}

/* ----------------------------------------------------------------- window */

/// A window that shows a picture with transparency and ignores the mouse.
struct Overlay {
    panel: Retained<NSPanel>,
    layer: Retained<CALayer>,
    picture: Pixmap,
    origin: (f64, f64),
}

impl Overlay {
    fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSScreenSaverWindowLevel); // above menus and the Dock
        unsafe { panel.setReleasedWhenClosed(false) };

        let layer = CALayer::new();
        let view = panel.contentView().expect("a new window has a content view");
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        Overlay { panel, layer, picture: Pixmap::new(1, 1).expect("the size is valid"), origin: (0.0, 0.0) }
    }

    /// Draws a new picture, `density` pixels per point.
    fn draw(&mut self, (width, height): (u32, u32), density: f64, paint: impl FnOnce(&mut Pixmap)) {
        if (self.picture.width(), self.picture.height()) != (width, height) {
            self.picture = Pixmap::new(width, height).expect("the size is valid");
            self.panel.setContentSize(NSSize::new(width as f64 / density, height as f64 / density));
        }
        self.picture.fill(Color::TRANSPARENT);
        paint(&mut self.picture);
        let Some(image) = to_image(&self.picture) else { return };
        // Without this, the layer fades from one picture to the next.
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setContentsScale(density);
        let image: &AnyObject = image.as_ref();
        unsafe { self.layer.setContents(Some(image)) };
        CATransaction::commit();
    }

    /// The top left corner, counted down from the top of the main screen.
    fn move_to(&mut self, x: f64, y: f64, main_height: f64) {
        let origin = (x, main_height - y - self.panel.frame().size.height);
        if self.origin != origin {
            self.origin = origin;
            self.panel.setFrameOrigin(NSPoint::new(origin.0, origin.1));
        }
    }
}

fn to_image(picture: &Pixmap) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(picture.data());
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let colours = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    unsafe {
        CGImage::new(
            width, height, 8, 32, width * 4, Some(&colours),
            CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0), Some(&provider),
            std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault)
    }
}

/* -------------------------------------------------------------------- app */

struct App {
    mtm: MainThreadMarker,
    started: Instant,
    engine: Engine,
    cat: Overlay,
    tray: Option<Tray>,
    tray_tried: bool,
    autostart: bool,
    interval: u32,
    restyled: bool, // the settings changed
    density: f64,
    volume: Option<f64>,
    loading: bool,
    checked: Option<Instant>, // when volume and starting apps were last looked up
    log: Log,
}

impl App {
    fn new(mtm: MainThreadMarker) -> Self {
        let mut engine = Engine::new(Settings::load(), 0.0, pointer_position(main_height(mtm)));
        engine.german = sys_locale::get_locale().is_some_and(|l| l.starts_with("de"));
        let app = App {
            mtm,
            started: Instant::now(),
            engine,
            cat: Overlay::new(mtm),
            tray: None,
            tray_tried: false,
            autostart: autostart_file().is_some_and(|f| f.exists()),
            interval: LIVE_INTERVAL,
            restyled: true,
            density: 0.0,
            volume: None,
            loading: false,
            checked: None,
            log: Log::from_args(),
        };
        app.apply_fullscreen_setting();
        app
    }

    /// Follows every mouse event directly, independent of the timer.
    fn on_mouse_input(&mut self) {
        if self.interval != LIVE_INTERVAL {
            self.step();
        }
        self.place();
    }

    fn step(&mut self) {
        // The menu bar only accepts icons once the app is running.
        if !std::mem::replace(&mut self.tray_tried, true) {
            self.tray = Tray::new(&self.engine.settings, self.autostart)
                .map_err(|e| self.log.error(&format!("menu bar icon: {e}")))
                .ok();
        }
        self.handle_menu();
        self.look_around();

        let height = main_height(self.mtm);
        let pointer = pointer_position(height);
        let screen = screen_at(self.mtm, pointer, height);
        let held = NSEvent::pressedMouseButtons();
        let changed = self.engine.step(self.started.elapsed().as_secs_f64(), Input {
            pointer,
            pressed: PRESSED.take(),
            held: [0, 1, 2].map(|i| held & (1 << i) != 0),
            scroll: SCROLLED.take(),
            monitor: screen.map(|(frame, _)| frame),
            volume: self.volume,
            loading: self.loading,
        });

        let density = screen.map_or(self.density.max(1.0), |(_, density)| density);
        if changed || self.restyled || density != self.density {
            self.restyled = false;
            self.density = density;
            let canvas = self.engine.canvas(density);
            let engine = &mut self.engine;
            self.cat.draw((canvas.width, canvas.height), density, |p| engine.paint(&mut p.as_mut(), density));
        }
        let front = self.place();
        if !self.cat.panel.isVisible() {
            self.cat.panel.orderFrontRegardless();
        }
        self.log.note(self.engine.action(), true, true, pointer, front);

        if self.interval != self.engine.interval() {
            self.interval = self.engine.interval();
            set_timer(self.interval);
        }
    }

    fn place(&mut self) -> Point {
        let height = main_height(self.mtm);
        let front = self.engine.place(pointer_position(height));
        let density = self.density.max(1.0);
        let (x, y) = self.engine.canvas(density).origin;
        self.cat.move_to(front.x - x as f64 / density, front.y - y as f64 / density, height);
        front
    }

    /// Volume and starting apps, a few times per second.
    fn look_around(&mut self) {
        if self.checked.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
            return;
        }
        self.checked = Some(Instant::now());
        self.volume = sound::volume();
        self.loading = NSWorkspace::sharedWorkspace().runningApplications().iter().any(|app| {
            !app.isFinishedLaunching() && app.activationPolicy() == NSApplicationActivationPolicy::Regular
        });
    }

    fn handle_menu(&mut self) {
        while let Some(event) = self.tray.as_ref().and_then(|t| t.next(&self.engine.settings, self.autostart)) {
            match event {
                Event::Changed(settings) => {
                    self.engine.settings = settings;
                    self.restyled = true;
                    self.apply_fullscreen_setting();
                    if let Err(e) = self.engine.settings.save() {
                        self.log.error(&format!("saving settings: {e}"));
                    }
                }
                Event::Autostart(on) => {
                    if let Err(e) = set_autostart(on) {
                        self.log.error(&format!("start at login: {e}"));
                    }
                    self.autostart = autostart_file().is_some_and(|f| f.exists());
                }
                Event::Quit => NSApplication::sharedApplication(self.mtm).terminate(None),
            }
            if let Some(tray) = &self.tray {
                tray.show(&self.engine.settings, self.autostart);
            }
        }
    }

    /// Fullscreen apps live in a space of their own. macOS keeps other windows
    /// out of it unless they ask to come along.
    fn apply_fullscreen_setting(&self) {
        let mut behaviour = NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle;
        if !self.engine.settings.hide_in_fullscreen {
            behaviour |= NSWindowCollectionBehavior::FullScreenAuxiliary;
        }
        self.cat.panel.setCollectionBehavior(behaviour);
    }
}

/* ---------------------------------------------------------- surroundings */

/// AppKit counts upwards from the bottom of the main screen, the cat downwards
/// from its top.
fn main_height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}

fn pointer_position(main_height: f64) -> Point {
    let p = NSEvent::mouseLocation();
    pt(p.x, main_height - p.y)
}

/// The screen the pointer is on, and its pixels per point.
fn screen_at(mtm: MainThreadMarker, p: Point, main_height: f64) -> Option<(Rect, f64)> {
    NSScreen::screens(mtm).iter().find_map(|screen| {
        let f = screen.frame();
        let top = main_height - f.origin.y - f.size.height;
        let rect = Rect { left: f.origin.x, top, right: f.origin.x + f.size.width, bottom: top + f.size.height };
        rect.contains(p).then(|| (rect, screen.backingScaleFactor()))
    })
}

/// A LaunchAgent, the plain-file way of starting something at login.
fn autostart_file() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join("Library/LaunchAgents/io.github.michaelkleinhenz.catcursor.plist"))
}

fn set_autostart(on: bool) -> io::Result<()> {
    let file = autostart_file().ok_or(io::ErrorKind::NotFound)?;
    if !on {
        return fs::remove_file(file);
    }
    let exe = std::env::current_exe()?.display().to_string();
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
    fs::create_dir_all(file.parent().expect("the path has a folder"))?;
    fs::write(file, format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>io.github.michaelkleinhenz.catcursor</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#))
}

/// The output volume, through Core Audio's C interface.
mod sound {
    use std::ffi::c_void;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectGetPropertyData(
            object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void,
            size: *mut u32, data: *mut c_void) -> i32;
    }

    const fn code(name: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*name)
    }

    /// `T` must be the plain number type that Core Audio defines for `selector`.
    unsafe fn get<T: Default>(object: u32, selector: &[u8; 4], scope: &[u8; 4]) -> Option<T> {
        let address = Address { selector: code(selector), scope: code(scope), element: 0 };
        let mut value = T::default();
        let mut size = size_of::<T>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(object, &address, 0, std::ptr::null(), &mut size, (&raw mut value).cast())
        };
        (status == 0).then_some(value)
    }

    pub fn volume() -> Option<f64> {
        const SYSTEM: u32 = 1;
        unsafe {
            let device: u32 = get(SYSTEM, b"dOut", b"glob")?;
            if get::<u32>(device, b"mute", b"outp") == Some(1) {
                return Some(0.0);
            }
            get::<f32>(device, b"vmvc", b"outp").map(|v| v as f64)
        }
    }
}
