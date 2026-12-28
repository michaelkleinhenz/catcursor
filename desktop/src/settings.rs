//! User settings, kept as a small `key = value` file.

use crate::cat::Coat;
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub coat: Coat,
    /// Height of the cat.
    pub size: f64,
    /// Gap between pointer and cat; 0 puts the pointer at the front of the cat.
    pub distance: f64,
    pub react_to_shake: bool,
    /// Seconds without pointer activity before the cat lies down.
    pub rest_delay: f64,
    pub hide_in_fullscreen: bool,
    // The remaining settings only exist on Windows. macOS always shows its own
    // pointer, so there is nothing to replace.
    pub show_system_pointer: bool,
    pub show_special_pointers: bool,
    pub show_hotspot: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            coat: Coat::Black,
            size: 64.0,
            distance: if cfg!(target_os = "macos") { 20.0 } else { 0.0 },
            react_to_shake: true,
            rest_delay: 20.0,
            hide_in_fullscreen: true,
            show_system_pointer: cfg!(target_os = "macos"),
            show_special_pointers: true,
            show_hotspot: true,
        }
    }
}

impl Settings {
    /// Unknown keys and unreadable values are skipped, so a damaged file never
    /// keeps the app from starting.
    pub fn parse(text: &str) -> Self {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let flag = |old: bool| value.parse().unwrap_or(old);
            let number = |old: f64, min: f64, max: f64| {
                value.parse::<f64>().ok().filter(|v| v.is_finite()).map_or(old, |v| v.clamp(min, max))
            };
            match key.trim() {
                "coat" if value == "orange" => s.coat = Coat::Orange,
                "coat" if value == "black" => s.coat = Coat::Black,
                "size" => s.size = number(s.size, 32.0, 200.0),
                "distance" => s.distance = number(s.distance, 0.0, 300.0),
                "react_to_shake" => s.react_to_shake = flag(s.react_to_shake),
                "rest_delay" => s.rest_delay = number(s.rest_delay, 5.0, 600.0),
                "hide_in_fullscreen" => s.hide_in_fullscreen = flag(s.hide_in_fullscreen),
                "show_system_pointer" if cfg!(not(target_os = "macos")) => {
                    s.show_system_pointer = flag(s.show_system_pointer)
                }
                "show_special_pointers" => s.show_special_pointers = flag(s.show_special_pointers),
                "show_hotspot" => s.show_hotspot = flag(s.show_hotspot),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let coat = match self.coat {
            Coat::Black => "black",
            Coat::Orange => "orange",
        };
        let mut text = format!(
            "coat = {coat}\nsize = {}\ndistance = {}\nreact_to_shake = {}\nrest_delay = {}\nhide_in_fullscreen = {}\n",
            self.size, self.distance, self.react_to_shake, self.rest_delay, self.hide_in_fullscreen);
        if cfg!(not(target_os = "macos")) {
            text += &format!(
                "show_system_pointer = {}\nshow_special_pointers = {}\nshow_hotspot = {}\n",
                self.show_system_pointer, self.show_special_pointers, self.show_hotspot);
        }
        text
    }

    /// %APPDATA%\CatCursor on Windows, ~/Library/Application Support/CatCursor
    /// on macOS.
    pub fn path() -> Option<PathBuf> {
        let base = if cfg!(windows) {
            PathBuf::from(std::env::var_os("APPDATA")?)
        } else {
            Path::new(&std::env::var_os("HOME")?).join("Library/Application Support")
        };
        Some(base.join("CatCursor").join("settings.txt"))
    }

    pub fn load() -> Self {
        Self::path().and_then(|p| fs::read_to_string(p).ok()).map_or_else(Self::default, |t| Self::parse(&t))
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::path().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(path.parent().expect("the path has a folder"))?;
        fs::write(path, self.to_text())
    }
}
