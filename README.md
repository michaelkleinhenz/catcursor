# Cat Cursor

A small animated cat as your mouse pointer, for GNOME (Wayland), Windows and macOS.

![All animations in both coats](docs/preview.gif)

## Install

- [GNOME](#gnome): an extension for GNOME Shell 45 to 50
- [Windows](#windows): one `.exe`, no installation
- [macOS](#macos): a menu bar app; the cat accompanies the normal pointer

### GNOME

```sh
git clone https://github.com/michaelkleinhenz/catcursor
cd catcursor
./install.sh
```

Log out and back in once; a running Wayland session can't load new extensions. Remove it with `./install.sh --uninstall`.

If `glib-compile-schemas` is missing: `sudo dnf install glib2-devel` on Fedora, `sudo apt install libglib2.0-bin` on Debian or Ubuntu.

### Windows

Get `CatCursor-Windows` from the newest run under [Actions](https://github.com/michaelkleinhenz/catcursor/actions/workflows/desktop.yml) (needs a GitHub account), or build it with [Rust](https://rustup.rs):

```sh
cd desktop
cargo build --release   # creates target/release/catcursor.exe
```

Start `catcursor.exe`. The settings are in the menu of the cat icon in the notification area. The program isn't signed, so Windows may warn you the first time: choose *More info*, then *Run anyway*.

The cat replaces the system's arrow while it runs. A second `catcursor.exe` process brings the arrow back if the first one crashes.

### macOS

Get `CatCursor-macOS` from the newest run under [Actions](https://github.com/michaelkleinhenz/catcursor/actions/workflows/desktop.yml) (needs a GitHub account), or build it on a Mac with [Rust](https://rustup.rs):

```sh
desktop/packaging/macos.sh   # creates "desktop/target/Cat Cursor.app"
```

Move *Cat Cursor* to your Applications folder and open it. The app isn't notarized by Apple, so macOS blocks it the first time: open *System Settings > Privacy & Security* and choose *Open Anyway*. The settings are in the menu of the cat icon in the menu bar.

macOS doesn't let background apps replace the pointer, so the cat walks next to it. The app needs no special permissions.

## What the cat does

| You | The cat |
| --- | --- |
| move the pointer | walks or runs in that direction |
| left, right, middle click | taps, waves, jumps with both paws |
| drag | stretches out and pulls |
| scroll | curls up and rolls |
| change the volume | meows, louder means bigger |
| start an app | sits and waits under a spinner |
| shake gently, shake hard | purrs with hearts, chases its tail and falls over |
| pause | sits, lies down, sleeps |

On GNOME and Windows, the click position is at the front of the cat by default, so it never covers what you point at. Set a distance and the cat trails behind the pointer instead. Over text fields and window edges the system pointer stays visible next to the cat. In fullscreen windows, the normal pointer takes over, on GNOME also in the screenshot tool.

## Settings on GNOME

```sh
gnome-extensions prefs catcursor@michaelkleinhenz.github.io
```

- **Cat:** coat (black or orange tabby) and size.
- **Pointing:** show the normal mouse pointer together with the cat, distance between pointer and cat, click marker, text and resize pointers, fullscreen behaviour.
- **Behaviour:** reaction to shaking, delay before the cat lies down.

On Windows and macOS, the same settings are in the menu of the cat icon.

## Compatibility

- **GNOME:** tested in headless Wayland sessions of GNOME 46 and 50. 45, 47, 48 and 49 are enabled but untested.
- **Windows and macOS:** every change is tested on GitHub's Windows Server and macOS 26 machines. The app should run on Windows 10 and 11, and on macOS 11 or newer, on Apple and Intel chips.

On Windows, the cat doesn't notice scrolling over programs that run as administrator, and it can't appear on top of the Start menu or UAC prompts.

## How it works

### GNOME extension

- `cat.js` draws the cat: a small 3D skeleton, projected and painted with Cairo for every frame. There are no image files, so it turns in any direction and stays sharp at any scale.
- `extension.js` decides what the cat does.
- `system.js` reads the pointer and hides the native one.
- `gestures.js` recognises shaking.
- `leash.js` keeps the cat at its distance from the pointer.

Mutter doesn't pass scroll events over Wayland windows to extensions. The cat infers them: a mouse or touchpad was used, but neither the position nor a button changed. The scroll direction is therefore only known over the shell itself.

`gjs -m tools/render-preview.js DIR` renders the animations without GNOME Shell.

### Windows and macOS app

The app in `desktop/` is written in Rust and mirrors the extension: `cat.rs` draws, `engine.rs` decides, `windows.rs` and `macos.rs` talk to the system. Changes to the cat itself belong in both `cat.js` and `cat.rs`.

```sh
cd desktop
cargo test                                        # plays mouse input to the cat, on any system
cargo run --example preview -- preview.png        # draws all animations
catcursor --log log.txt                           # writes down what the cat does
```

`packaging/test-windows.ps1` and `packaging/test-macos.sh` run the real app and move the real mouse.

## License

[MIT](LICENSE)
