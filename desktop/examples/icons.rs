//! Writes the app icons: cargo run --example icons -- FOLDER
//!
//! `icon.ico` is for Windows, `CatCursor.iconset` is what macOS's `iconutil`
//! turns into an .icns file.

use catcursor::cat::{icon, Coat};
use std::path::PathBuf;
use std::{env, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(env::args().nth(1).unwrap_or_else(|| "assets".into()));
    let png = |size| icon(size, Coat::Black).encode_png();

    // An .ico file is a small table of contents followed by PNG files.
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let pictures = sizes.iter().map(|&s| png(s)).collect::<Result<Vec<_>, _>>()?;
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len();
    for (size, picture) in sizes.iter().zip(&pictures) {
        let side = if *size == 256 { 0 } else { *size as u8 }; // 0 stands for 256
        ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend((picture.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += picture.len();
    }
    pictures.iter().for_each(|p| ico.extend(p));
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("icon.ico"), ico)?;

    let set = folder.join("CatCursor.iconset");
    fs::create_dir_all(&set)?;
    for size in [16, 32, 128, 256, 512] {
        fs::write(set.join(format!("icon_{size}x{size}.png")), png(size)?)?;
        fs::write(set.join(format!("icon_{size}x{size}@2x.png")), png(size * 2)?)?;
    }
    Ok(())
}
