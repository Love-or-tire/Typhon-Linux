// SPDX-License-Identifier: GPL-3.0-or-later
// The battery / volume / network panel goes away once the pointer has left it, without a click elsewhere.
// Opened by keyboard, it stays until the pointer has been in it.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import {PopupAnimation} from 'resource:///org/gnome/shell/ui/boxpointer.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const POLL_MS = 80;
const LEAVE_MS = 350;   // out for this long: crossing a corner is no leaving
const MARGIN = 14;      // also covers the gap between the button and its panel
const BUTTONS = Clutter.ModifierType.BUTTON1_MASK | Clutter.ModifierType.BUTTON2_MASK | Clutter.ModifierType.BUTTON3_MASK;

export class MenuLeave {
    constructor() {
        this._poll = 0;
        // Quick Settings is there from the start; its menu is one object for good.
        this._button = Main.panel.statusArea.quickSettings ?? null;
        this._menu = this._button?.menu ?? null;
        this._openId = this._menu?.connect('open-state-changed', (_menu, open) => open ? this._start() : this._stop());
    }

    _contains(actor, x, y) {
        if (!actor?.mapped)
            return false;
        const [ax, ay] = actor.get_transformed_position();
        const [w, h] = actor.get_transformed_size();
        return x >= ax - MARGIN && x <= ax + w + MARGIN && y >= ay - MARGIN && y <= ay + h + MARGIN;
    }

    _start() {
        this._stop();
        let been = false;
        let since = 0;
        this._poll = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POLL_MS, () => {
            const [x, y, mods] = global.get_pointer();
            // a slider can be dragged from outside its panel
            // (menu.actor is an empty stand-in; a tile's own list, Wi-Fi say, can reach past the panel)
            const inside = [this._menu.box, this._menu._activeMenu?.box, this._button].some(a => this._contains(a, x, y)) ||
                Boolean(mods & BUTTONS);
            been ||= inside;
            if (inside || !been) {
                since = 0;
                return GLib.SOURCE_CONTINUE;
            }
            const now = GLib.get_monotonic_time() / 1000;
            since ||= now;
            if (now - since < LEAVE_MS)
                return GLib.SOURCE_CONTINUE;
            this._poll = 0;
            this._menu.close(PopupAnimation.FULL);
            return GLib.SOURCE_REMOVE;
        });
    }

    _stop() {
        if (this._poll)
            GLib.source_remove(this._poll);
        this._poll = 0;
    }

    destroy() {
        this._stop();
        if (this._openId)
            this._menu.disconnect(this._openId);
    }
}
