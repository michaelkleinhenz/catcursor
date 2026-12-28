//! The tray (Windows) or menu bar (macOS) icon, which holds all settings.

use catcursor::cat::{icon, Coat};
use catcursor::settings::Settings;
use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Coat(Coat),
    Size(f64),
    Distance(f64),
    RestDelay(f64),
    ReactToShake,
    HideInFullscreen,
    Autostart,
    #[cfg(windows)]
    ShowSystemPointer,
    #[cfg(windows)]
    ShowSpecialPointers,
    #[cfg(windows)]
    ShowHotspot,
}

/// What the user picked in the menu.
pub enum Event {
    Changed(Settings),
    Autostart(bool),
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    items: Vec<(Choice, CheckMenuItem)>,
    quit: MenuItem,
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

impl Tray {
    pub fn new(settings: &Settings, autostart: bool) -> Result<Self> {
        let menu = Menu::new();
        let mut items = Vec::new();
        let mut item = |choice, label: &str| {
            let item = CheckMenuItem::new(label, true, false, None);
            items.push((choice, item.clone()));
            item
        };

        let coat = [item(Choice::Coat(Coat::Black), "Black"), item(Choice::Coat(Coat::Orange), "Orange tabby")];
        let size = [(48.0, "Small"), (64.0, "Medium"), (96.0, "Large"), (128.0, "Huge")]
            .map(|(v, label)| item(Choice::Size(v), label));
        let distance = [(0.0, "None"), (20.0, "20 pixels"), (40.0, "40 pixels"), (80.0, "80 pixels"), (150.0, "150 pixels")]
            .map(|(v, label)| item(Choice::Distance(v), label));
        let rest = [(10.0, "10 seconds"), (20.0, "20 seconds"), (60.0, "1 minute"), (300.0, "5 minutes")]
            .map(|(v, label)| item(Choice::RestDelay(v), label));
        menu.append_items(&[
            &submenu("Coat", &coat)?,
            &submenu("Size", &size)?,
            &submenu("Distance to pointer", &distance)?,
            &submenu("Lie down after", &rest)?,
            &PredefinedMenuItem::separator(),
        ])?;
        #[cfg(windows)]
        menu.append_items(&[
            &item(Choice::ShowSystemPointer, "Show normal mouse pointer"),
            &item(Choice::ShowHotspot, "Mark click position"),
            &item(Choice::ShowSpecialPointers, "Keep text and resize pointers"),
        ])?;
        let quit = MenuItem::new("Quit Cat Cursor", true, None);
        menu.append_items(&[
            &item(Choice::HideInFullscreen, "Hide in fullscreen"),
            &item(Choice::ReactToShake, "React to shaking"),
            &PredefinedMenuItem::separator(),
            &item(Choice::Autostart, "Start at login"),
            &quit,
        ])?;

        let picture = icon(64, Coat::Black);
        let pixels = picture.pixels().iter().map(|p| p.demultiply());
        let rgba = pixels.flat_map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).collect();
        let icon = TrayIconBuilder::new()
            .with_tooltip("Cat Cursor")
            .with_icon(Icon::from_rgba(rgba, 64, 64)?)
            .with_menu(Box::new(menu))
            .build()?;

        let tray = Tray { _icon: icon, items, quit };
        tray.show(settings, autostart);
        Ok(tray)
    }

    /// Puts the check marks where they belong.
    pub fn show(&self, settings: &Settings, autostart: bool) {
        for (choice, item) in &self.items {
            item.set_checked(match *choice {
                Choice::Coat(coat) => settings.coat == coat,
                Choice::Size(size) => settings.size == size,
                Choice::Distance(distance) => settings.distance == distance,
                Choice::RestDelay(delay) => settings.rest_delay == delay,
                Choice::ReactToShake => settings.react_to_shake,
                Choice::HideInFullscreen => settings.hide_in_fullscreen,
                Choice::Autostart => autostart,
                #[cfg(windows)]
                Choice::ShowSystemPointer => settings.show_system_pointer,
                #[cfg(windows)]
                Choice::ShowSpecialPointers => settings.show_special_pointers,
                #[cfg(windows)]
                Choice::ShowHotspot => settings.show_hotspot,
            });
            // Both only matter while the normal pointer is hidden.
            #[cfg(windows)]
            if matches!(choice, Choice::ShowSpecialPointers | Choice::ShowHotspot) {
                item.set_enabled(!settings.show_system_pointer);
            }
        }
    }

    /// The next thing the user picked, if any.
    pub fn next(&self, settings: &Settings, autostart: bool) -> Option<Event> {
        let event = MenuEvent::receiver().try_recv().ok()?;
        if event.id == *self.quit.id() {
            return Some(Event::Quit);
        }
        let (choice, _) = self.items.iter().find(|(_, item)| *item.id() == event.id)?;
        let mut s = settings.clone();
        match *choice {
            Choice::Coat(coat) => s.coat = coat,
            Choice::Size(size) => s.size = size,
            Choice::Distance(distance) => s.distance = distance,
            Choice::RestDelay(delay) => s.rest_delay = delay,
            Choice::ReactToShake => s.react_to_shake ^= true,
            Choice::HideInFullscreen => s.hide_in_fullscreen ^= true,
            Choice::Autostart => return Some(Event::Autostart(!autostart)),
            #[cfg(windows)]
            Choice::ShowSystemPointer => s.show_system_pointer ^= true,
            #[cfg(windows)]
            Choice::ShowSpecialPointers => s.show_special_pointers ^= true,
            #[cfg(windows)]
            Choice::ShowHotspot => s.show_hotspot ^= true,
        }
        Some(Event::Changed(s))
    }
}

fn submenu(label: &str, items: &[CheckMenuItem]) -> Result<Submenu> {
    let items: Vec<&dyn IsMenuItem> = items.iter().map(|i| i as &dyn IsMenuItem).collect();
    Ok(Submenu::with_items(label, true, &items)?)
}
