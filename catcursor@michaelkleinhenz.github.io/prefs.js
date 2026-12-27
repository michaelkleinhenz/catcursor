import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import Gtk from 'gi://Gtk';

import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

const COATS = [['black', 'Black'], ['orange', 'Orange tabby']];

export default class CatCursorPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = window._settings = this.getSettings();
        const page = new Adw.PreferencesPage();
        window.add(page);

        const group = title => {
            const g = new Adw.PreferencesGroup({title});
            page.add(g);
            return g;
        };
        const toggle = (parent, key, title, subtitle = '') => {
            const row = new Adw.SwitchRow({title, subtitle});
            settings.bind(key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
            parent.add(row);
        };
        const number = (parent, key, title, subtitle, lower, upper, step) => {
            const row = new Adw.SpinRow({
                title, subtitle,
                adjustment: new Gtk.Adjustment({lower, upper, step_increment: step, page_increment: step * 5}),
            });
            settings.bind(key, row, 'value', Gio.SettingsBindFlags.DEFAULT);
            parent.add(row);
        };

        const look = group('Cat');
        const coat = new Adw.ComboRow({
            title: 'Coat',
            model: Gtk.StringList.new(COATS.map(([, label]) => label)),
            selected: settings.get_enum('coat'),
        });
        coat.connect('notify::selected', () => settings.set_enum('coat', coat.selected));
        settings.connect('changed::coat', () => (coat.selected = settings.get_enum('coat')));
        look.add(coat);
        number(look, 'size', 'Size', 'Height in pixels', 32, 200, 4);

        const pointing = group('Pointing');
        toggle(pointing, 'show-hotspot', 'Mark click position', 'A small dot in front of the cat');
        toggle(pointing, 'show-special-pointers', 'Keep text and resize pointers',
            'Shows the system pointer next to the cat when its shape matters');
        toggle(pointing, 'hide-in-fullscreen', 'Normal pointer in fullscreen', 'For games and videos');

        const behaviour = group('Behaviour');
        toggle(behaviour, 'react-to-shake', 'React to shaking', 'Gently: purrs. Hard: falls over.');
        number(behaviour, 'rest-delay', 'Lie down after', 'Seconds without pointer activity', 5, 600, 5);
    }
}
