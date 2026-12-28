//! The platform-independent part of Cat Cursor: what the cat looks like and
//! what it does. `main.rs` adds the windows, input and menus of each system.
//!
//! The drawing and behaviour mirror the GNOME extension in this repository, so
//! a change to one usually belongs in the other as well.

pub mod canvas;
pub mod cat;
pub mod engine;
pub mod gestures;
pub mod leash;
pub mod settings;
