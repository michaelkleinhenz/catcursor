#!/bin/sh
# Installs Cat Cursor for the current user. Remove it with: ./install.sh --uninstall
set -eu

uuid=catcursor@michaelkleinhenz.github.io
source_dir=$(cd "$(dirname "$0")" && pwd)/$uuid
target=${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$uuid

if [ "${1:-}" = --uninstall ]; then
    gnome-extensions disable "$uuid" 2>/dev/null || true
    rm -rf "$target"
    echo "Cat Cursor removed."
    exit
fi

command -v glib-compile-schemas >/dev/null || {
    echo "glib-compile-schemas is missing (Fedora: glib2-devel, Debian/Ubuntu: libglib2.0-bin)." >&2
    exit 1
}

rm -rf "$target"
mkdir -p "$target"
cp -R "$source_dir/." "$target/"
glib-compile-schemas "$target/schemas"

if gnome-extensions enable "$uuid" 2>/dev/null; then
    echo "Installed and enabled. After an update, log out and back in to load the new version."
    exit
fi

# A running Wayland session does not know new extensions yet, so mark this one
# as enabled for the next login.
enabled=$(gsettings get org.gnome.shell enabled-extensions)
case $enabled in
    *"'$uuid'"*) ;;
    *"[]") gsettings set org.gnome.shell enabled-extensions "['$uuid']" ;;
    *) gsettings set org.gnome.shell enabled-extensions "${enabled%]}, '$uuid']" ;;
esac
echo "Installed. Log out and back in to meet the cat."
