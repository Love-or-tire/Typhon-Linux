// SPDX-License-Identifier: GPL-3.0-or-later
// Typhon system monitor: symbolic icons for CPU, RAM and temperature in the top bar (no text prefixes).
// Built into the Typhon shell (/usr/share/gnome-shell/typhon), not an extension the user switches.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

import {systemStats} from './systemStats.js';

const ROLE = 'typhon-system-monitor';
const HOT_C = 85;

const METRICS = [
    ['cpu', 'typhon-cpu-symbolic.svg', 'CPU'],
    ['memory', 'typhon-ram-symbolic.svg', 'RAM'],
    ['temperature', 'typhon-temp-symbolic.svg', 'Temperature'],
];

const Indicator = GObject.registerClass(
class TyphonSystemMonitor extends PanelMenu.Button {
    _init(extensionDir) {
        super._init(0.5, 'System monitor', true);
        this.add_style_class_name('typhon-sysmon');
        this.reactive = false;
        this.can_focus = false;
        const row = new St.BoxLayout({style_class: 'typhon-sysmon-row', y_align: Clutter.ActorAlign.CENTER});
        this._labels = {};
        this._items = {};
        const iconsDir = extensionDir.get_child('icons');
        for (const [key, iconFile, a11yName] of METRICS) {
            const item = new St.BoxLayout({
                style_class: 'typhon-sysmon-item',
                y_align: Clutter.ActorAlign.CENTER,
                accessible_name: a11yName,
            });
            const file = iconsDir.get_child(iconFile);
            const icon = new St.Icon({
                gicon: new Gio.FileIcon({file}),
                style_class: 'system-status-icon typhon-sysmon-icon',
                icon_size: 14,
                y_align: Clutter.ActorAlign.CENTER,
            });
            const label = new St.Label({
                style_class: 'typhon-sysmon-label',
                y_align: Clutter.ActorAlign.CENTER,
                text: '–',
            });
            item.add_child(icon);
            item.add_child(label);
            row.add_child(item);
            this._labels[key] = label;
            this._items[key] = item;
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
        set('cpu', cpu === null ? '–%' : `${cpu}%`);
        set('memory', memory === null ? '–%' : `${memory}%`);
        set('temperature', temperature === null ? '–°' : `${temperature}°`);
        const hot = temperature !== null && temperature >= HOT_C;
        const tempItem = this._items.temperature;
        if (hot !== tempItem.has_style_class_name('typhon-sysmon-hot')) {
            (hot ? tempItem.add_style_class_name : tempItem.remove_style_class_name)
                .call(tempItem, 'typhon-sysmon-hot');
        }
    }
});

export default class TyphonSystemMonitorExtension extends Extension {
    enable() {
        this._indicator = new Indicator(this.dir);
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
