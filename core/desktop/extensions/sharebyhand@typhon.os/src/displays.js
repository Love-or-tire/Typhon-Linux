// SPDX-License-Identifier: GPL-3.0-or-later
// Presenting on a TV or projector: a display that is plugged in mirrors the laptop and takes the sound,
// and unplugging it gives both back.
//
// Left alone, GNOME extends the desktop, so the TV shows an empty wallpaper, and WirePlumber keeps the sound
// on the output chosen last (the laptop speaker). Super+P switches between mirror, extend and one display.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';
import {getMixerControl} from 'resource:///org/gnome/shell/ui/status/volume.js';

// The sound arrives after the picture: the TV reports its audio formats once the link is up.
const AUDIO_WINDOW_MS = 15000;
// GNOME is still applying its own layout when it says the monitors changed.
const SETTLE_MS = 600;

const isHdmiPort = device => /hdmi|displayport/i.test(`${device?.get_port() ?? ''} ${device?.get_description() ?? ''}`);

/** Signals: `alert` (alert) with something for the island to show. */
export class ExternalDisplays extends Signals.EventEmitter {
    constructor() {
        super();
        this._manager = global.backend.get_monitor_manager();
        this._mixer = getMixerControl();
        this._known = new Set(this._external().map(m => m.get_connector()));
        this._settleId = 0;
        this._audioUntil = 0;
        this._previousOutput = null;
        this._monitorsId = Main.layoutManager.connect('monitors-changed', () => this._changed());
        this._mixerIds = [
            this._mixer.connect('output-added', (_m, id) => this._outputAdded(id)),
            this._mixer.connect('output-removed', (_m, id) => this._outputRemoved(id)),
        ];
        // Plugged in before login: treated the same, unless Super+P already chose (this also runs after a reload).
        const [first] = this._external();
        if (first && this._manager.get_switch_config() === Meta.MonitorSwitchConfigType.UNKNOWN) {
            this._audioUntil = Date.now() + AUDIO_WINDOW_MS;
            this._later(() => this._present(first));
        }
    }

    _external() {
        return this._manager.get_monitors().filter(m => !m.is_builtin());
    }

    _changed() {
        const now = this._external();
        const added = now.filter(m => !this._known.has(m.get_connector()));
        const removed = this._known.size > 0 && now.length === 0;
        this._known = new Set(now.map(m => m.get_connector()));
        if (added.length) {
            this._audioUntil = Date.now() + AUDIO_WINDOW_MS;
            this._later(() => this._present(added[0]));
        } else if (removed) {
            this._cancel();
            this.emit('alert', this._alert('Đã ngắt màn hình ngoài', 'Hình và tiếng về lại máy'));
        }
    }

    /** Mirrors onto `monitor`, unless a layout for it was saved in Settings. */
    _present(monitor) {
        // With no other screen (a desktop computer with its one monitor) there is nothing to mirror or announce.
        if (!this._known.has(monitor.get_connector()) || this._manager.get_monitors().length < 2)
            return;
        const name = monitor.get_display_name() || monitor.get_connector();
        const saved = this._hasSavedLayout(monitor);
        const mirror = !saved && this._manager.can_switch_config();
        if (mirror)
            this._manager.switch_config(Meta.MonitorSwitchConfigType.ALL_MIRROR);
        log(`[sharebyhand] display ${monitor.get_connector()} connected: ${saved ? 'saved layout' : mirror ? 'mirror' : 'left as is'}`);
        this.emit('alert', this._alert(name, mirror ? 'Đang phản chiếu · Super+P để đổi' : 'Đã kết nối · Super+P để đổi'));
        this._takeSound();
    }

    _hasSavedLayout(monitor) {
        try {
            const path = GLib.build_filenamev([GLib.get_user_config_dir(), 'monitors.xml']);
            const [, bytes] = Gio.File.new_for_path(path).load_contents(null);
            const text = new TextDecoder().decode(bytes);
            const esc = GLib.markup_escape_text(monitor.get_product() ?? '', -1);
            return text.includes(`<connector>${monitor.get_connector()}</connector>`) &&
                text.includes(`<product>${esc}</product>`);
        } catch {
            return false; // no layout was ever saved
        }
    }

    // Sound

    /** The TV may have been ready before the picture: look for an output that is already there. */
    _takeSound() {
        for (let id = 0; id < 256; id++) {
            const device = this._mixer.lookup_output_id(id);
            // The mixer also knows the ports with nothing plugged in.
            if (device?.port_available && isHdmiPort(device) && this._useOutput(id, device))
                return;
        }
    }

    _outputAdded(id) {
        const device = this._mixer.lookup_output_id(id);
        if (Date.now() < this._audioUntil && isHdmiPort(device))
            this._useOutput(id, device);
    }

    _useOutput(id, device) {
        if (this._hdmiOutput === id)
            return true;
        const sink = this._mixer.get_default_sink();
        const before = sink ? this._mixer.lookup_device_from_stream(sink) : null;
        if (before && !isHdmiPort(before))
            this._previousOutput = before.get_id();
        this._hdmiOutput = id;
        this._mixer.change_output(device);
        log(`[sharebyhand] sound to ${device.get_description()}`);
        return true;
    }

    _outputRemoved(id) {
        if (id !== this._hdmiOutput)
            return;
        this._hdmiOutput = undefined;
        const back = this._previousOutput === null ? null : this._mixer.lookup_output_id(this._previousOutput);
        this._previousOutput = null;
        if (back)
            this._mixer.change_output(back);
    }

    _alert(title, subtitle) {
        return {key: 'external-display', priority: 'instant', icon: 'isle-display-symbolic', tone: 'neutral', title, subtitle, duration: 3500};
    }

    _later(fn) {
        this._cancel();
        this._settleId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SETTLE_MS, () => {
            this._settleId = 0;
            fn();
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancel() {
        if (this._settleId)
            GLib.source_remove(this._settleId);
        this._settleId = 0;
    }

    destroy() {
        this._cancel();
        Main.layoutManager.disconnect(this._monitorsId);
        this._mixerIds.forEach(id => this._mixer.disconnect(id));
    }
}
