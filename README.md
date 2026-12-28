# Cat Cursor

A GNOME Shell extension that replaces the mouse pointer with a small animated cat. Works on Wayland.

![All animations in both coats](docs/preview.gif)

## Install

```sh
git clone https://github.com/michaelkleinhenz/catcursor
cd catcursor
./install.sh
```

Log out and back in once; a running Wayland session can't load new extensions. Remove it with `./install.sh --uninstall`.

If `glib-compile-schemas` is missing: `sudo dnf install glib2-devel` on Fedora, `sudo apt install libglib2.0-bin` on Debian or Ubuntu.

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

By default, the click position is at the front of the cat, so it never covers what you point at. Set a distance and the cat trails behind the pointer instead. Over text fields and window edges the system pointer stays visible next to the cat. In fullscreen windows and the screenshot tool, the normal pointer takes over.

## Settings

```sh
gnome-extensions prefs catcursor@michaelkleinhenz.github.io
```

- **Cat:** coat (black or orange tabby) and size.
- **Pointing:** show the normal mouse pointer together with the cat, distance between pointer and cat, click marker, text and resize pointers, fullscreen behaviour.
- **Behaviour:** reaction to shaking, delay before the cat lies down.

## Compatibility

Tested in headless Wayland sessions of GNOME 46 and 50. 45, 47, 48 and 49 are enabled but untested.

## How it works

- `cat.js` draws the cat: a small 3D skeleton, projected and painted with Cairo for every frame. There are no image files, so it turns in any direction and stays sharp at any scale.
- `extension.js` decides what the cat does.
- `system.js` reads the pointer and hides the native one.
- `gestures.js` recognises shaking.
- `leash.js` keeps the cat at its distance from the pointer.

Mutter doesn't pass scroll events over Wayland windows to extensions. The cat infers them: a mouse or touchpad was used, but neither the position nor a button changed. The scroll direction is therefore only known over the shell itself.

`gjs -m tools/render-preview.js DIR` renders the animations without GNOME Shell.

## License

[MIT](LICENSE)
