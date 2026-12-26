// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Love-or-tire

// The login screen's Dynamic Island: the day and the time in the pill of the desktop's island. GDM runs as its own
// user, without the island's services and settings, so this one is only a clock. It stands in the top bar, in the
// place gnome-shell keeps for the island (dateMenu.js, 'typhon-island-slot'). Nothing here may stop a login:
// whatever fails leaves the screen as it was.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GnomeDesktop from 'gi://GnomeDesktop';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const SLOT = 'typhon-island-slot';

export default class GreeterIsland {
    enable() {
        try {
            this._build();
        } catch (e) {
            console.warn(`typhon-greeter-island: ${e.message}`);
            this.disable();
        }
    }

    _build() {
        this._button = Main.panel.statusArea.dateMenu;
        const slot = this._button.get_children().find(c => c.name === SLOT) ?? this._button;
        const row = new St.BoxLayout({
            style_class: 'typhon-greeter-row', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER,
        });
        this._date = new St.Label({style_class: 'typhon-greeter-date'});
        this._time = new St.Label({style_class: 'typhon-greeter-time'});
        row.add_child(this._date);
        row.add_child(this._time);
        this._pill = new St.Bin({name: 'typhonGreeterIsland', y_align: Clutter.ActorAlign.CENTER, child: row});
        slot.add_child(this._pill);
        // The bar's button behind it would light up under the pointer and open an empty calendar.
        this._was = [this._button.reactive, this._button.can_focus];
        this._button.reactive = false;
        this._button.can_focus = false;
        this._button.add_style_class_name('typhon-greeter-slot');

        // GNOME's own clock: each minute, after waking up, and when the time zone or the 12/24-hour setting changes.
        this._clock = new GnomeDesktop.WallClock({time_only: true});
        this._clockId = this._clock.connect('notify::clock', () => this._sync());
        this._sync();
    }

    _sync() {
        // GNOME's colon is a ratio sign, which stands higher than the island's.
        this._time.text = this._clock.clock.replace('\u2236', ':');
        this._date.text = GLib.DateTime.new_now_local().format('%a %-d');
    }

    disable() {
        if (this._clockId)
            this._clock.disconnect(this._clockId);
        this._clockId = 0;
        this._clock = null;
        this._pill?.destroy();
        this._pill = null;
        if (this._was) {
            [this._button.reactive, this._button.can_focus] = this._was;
            this._button.remove_style_class_name('typhon-greeter-slot');
        }
        this._was = null;
        this._button = null;
    }
}
