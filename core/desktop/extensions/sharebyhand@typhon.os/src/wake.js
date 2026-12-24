// SPDX-License-Identifier: GPL-3.0-or-later
// Opening the lid: the screen is lit and the fingerprint sensor listens straight away.
//
// Left alone, GNOME shows a clock and starts the sensor only after a key or a click. The panel can also stay
// off with the session running behind it: a "screen off" that was waiting when the computer went to sleep is
// carried out after it wakes, and GNOME skips its own wake-up when the lock had not finished before the sleep.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {getLoginManager} from 'resource:///org/gnome/shell/misc/loginManager.js';

// After waking, the screen is looked at again at these times: a late "screen off" comes within seconds.
const CHECKS_MS = [0, 400, 1200, 2500, 4500, 7000, 10000, 14000];
const DISPLAY = ['org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig'];

export class WakeUp {
    constructor({shield = Main.screenShield, loginManager = getLoginManager()} = {}) {
        this._shield = shield;
        this._loginManager = loginManager;
        this._timers = new Set();
        this._cancellable = new Gio.Cancellable();
        this._sleepId = loginManager.connect('prepare-for-sleep', (_manager, aboutToSuspend) => {
            this._stop();
            if (!aboutToSuspend)
                this._woke();
        });
    }

    _woke() {
        this._asked = false;
        this._unlocked = false;
        for (const ms of CHECKS_MS) {
            const id = GLib.timeout_add(GLib.PRIORITY_HIGH, ms, () => {
                this._timers.delete(id);
                this._check(ms).catch(e => {
                    if (!e.matches?.(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED))
                        console.warn(`[sharebyhand] wake: ${e.message}`);
                });
                return GLib.SOURCE_REMOVE;
            });
            this._timers.add(id);
        }
    }

    async _check(ms) {
        const shield = this._shield;
        if (!shield?.locked) {
            this._unlocked = true;
        } else if (this._unlocked) {
            // Locked again on purpose: the screen may go off now.
            this._stop();
            return;
        } else {
            // The black cover GNOME puts over the lock screen, still up when its own wake-up was skipped.
            if (shield._becameActiveId)
                shield._onUserBecameActive();
            // Asks for the password and starts the sensor, once: Esc still goes back to the clock.
            if (!this._asked && shield._dialog) {
                this._asked = true;
                if (!shield._dialog._authPrompt)
                    shield._dialog.activate();
            }
        }
        const [mode] = (await this._display('Get', new GLib.Variant('(ss)', [DISPLAY[0], 'PowerSaveMode'])))
            .recursiveUnpack();
        if (mode > 0) {
            console.log(`[sharebyhand] wake: the screen was off (mode ${mode}) ${ms} ms after waking; turned on`);
            await this._display('Set', new GLib.Variant('(ssv)',
                [DISPLAY[0], 'PowerSaveMode', new GLib.Variant('i', 0)]));
        }
    }

    _display(method, args) {
        return new Promise((resolve, reject) => {
            Gio.DBus.session.call(...DISPLAY, 'org.freedesktop.DBus.Properties', method, args, null,
                Gio.DBusCallFlags.NONE, 2000, this._cancellable, (bus, result) => {
                    try {
                        resolve(bus.call_finish(result));
                    } catch (e) {
                        reject(e);
                    }
                });
        });
    }

    _stop() {
        for (const id of this._timers)
            GLib.source_remove(id);
        this._timers.clear();
    }

    destroy() {
        this._stop();
        this._cancellable.cancel();
        this._loginManager.disconnect(this._sleepId);
    }
}
