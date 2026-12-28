//! `--log FILE` writes down what the cat does, for tests and bug reports.

use catcursor::canvas::Point;
use catcursor::cat::Action;
use std::fs::File;
use std::io::Write;

pub struct Log {
    file: Option<File>,
    last: Option<(Action, bool, bool)>,
}

impl Log {
    pub fn from_args() -> Self {
        let mut args = std::env::args_os().skip_while(|a| a != "--log").skip(1);
        Log { file: args.next().and_then(|path| File::create(path).ok()), last: None }
    }

    pub fn note(&mut self, action: Action, visible: bool, pointer_shown: bool, pointer: Point, cat: Point) {
        let Some(file) = &mut self.file else { return };
        if self.last.replace((action, visible, pointer_shown)) != Some((action, visible, pointer_shown)) {
            let _ = writeln!(
                file, "{action:?} cat={visible} system_pointer={pointer_shown} pointer={:.0},{:.0} front={:.0},{:.0}",
                pointer.x, pointer.y, cat.x, cat.y);
        }
    }

    pub fn error(&mut self, text: &str) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "error: {text}");
        }
    }
}
