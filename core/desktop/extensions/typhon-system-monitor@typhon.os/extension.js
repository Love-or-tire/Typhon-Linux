// SPDX-License-Identifier: GPL-3.0-or-later
// Typhon system monitor: "CPU 15%  RAM 28%  68°" in the top bar, just before the input source (vi/en).
// Built into the Typhon shell (/usr/share/gnome-shell/typhon), not an extension the user switches.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

import {systemStats} from './systemStats.js';

const ROLE = 'typhon-system-monitor';
const HOT_C = 85;

const Indicator = GObject.registerClass(
class TyphonSystemMonitor extends PanelMenu.Button {
    _init() {
        super._init(0.5, 'System monitor', true);
        this.add_style_class_name('typhon-sysmon');
        this.reactive = false;
        this.can_focus = false;
        const row = new St.BoxLayout({style_class: 'typhon-sysmon-row', y_align: Clutter.ActorAlign.CENTER});
        this._labels = {};
        for (const key of ['cpu', 'memory', 'temperature']) {
            const label = new St.Label({style_class: 'typhon-sysmon-label', y_align: Clutter.ActorAlign.CENTER, text: '–'});
            this._labels[key] = label;
            row.add_child(label);
        }
        this.add_child(row);
        this._unwatch = systemStats().watch(state => this._update(state));
        this.connect('destroy', () => {
            this._unwatch?.();
            this._unwatch = null;
        });
    }

    _update({cpu, memory, temperature}) {
        const set = (key, text) => {
            if (this._labels[key].text !== text)
                this._labels[key].text = text;
        };
        set('cpu', cpu === null ? 'CPU –' : `CPU ${cpu}%`);
        set('memory', memory === null ? 'RAM –' : `RAM ${memory}%`);
        set('temperature', temperature === null ? '–°' : `${temperature}°`);
        const hot = temperature !== null && temperature >= HOT_C;
        if (hot !== this._labels.temperature.has_style_class_name('typhon-sysmon-hot'))
            (hot ? this._labels.temperature.add_style_class_name : this._labels.temperature.remove_style_class_name)
                .call(this._labels.temperature, 'typhon-sysmon-hot');
    }
});

export default class TyphonSystemMonitorExtension extends Extension {
    enable() {
        this._indicator = new Indicator();
        Main.panel.addToStatusArea(ROLE, this._indicator, this._indexBeforeInputSource(), 'right');
    }

    /** Where the input source indicator (vi/en) sits in the right box: the monitor goes just before it. */
    _indexBeforeInputSource() {
        const box = Main.panel._rightBox;
        const keyboard = Main.panel.statusArea.keyboard?.container;
        const index = keyboard ? box.get_children().indexOf(keyboard) : -1;
        return index >= 0 ? index : 0;
    }

    disable() {
        this._indicator?.destroy();
        this._indicator = null;
    }
}
