// SPDX-FileCopyrightText: 2011 John Stowers <john.stowers@gmail.com>
// SPDX-FileCopyrightText: 2011 Giovanni Campagna <gcampagna@src.gnome.org>
// SPDX-FileCopyrightText: 2011 Elad Alfassa <el.il@doom.co.il>
// SPDX-FileCopyrightText: 2014 Florian Müllner <fmuellner@gnome.org>
//
// SPDX-License-Identifier: GPL-2.0-or-later

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {MenuLeave} from './menu_leave.js';
import {OverviewGestures} from './overview_gestures.js';
import {getThemeDirs, getModeThemeDirs} from './util.js';

const SETTINGS_KEY = 'name';

export default class ThemeManager extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._settings.connectObject(`changed::${SETTINGS_KEY}`,
            this._changeTheme.bind(this), this);
        this._changeTheme();

        this._enabled = true;
        this._initCursorFix();
        this._initRoundedCorners();
        this._gestures = new OverviewGestures();
        this._menuLeave = new MenuLeave();
        import(`${this.dir.get_child('macos_unifier.js').get_uri()}?t=${Date.now()}`)
            .then(mod => {
                if (!this._enabled)
                    return;
                this._macosUnifier = new mod.MacOSWindowUnifier();
                this._macosUnifier.enable();
            })
            .catch(err => console.error('MacOSWindowUnifier load error:', err));
    }

    disable() {
        this._enabled = false;
        this._gestures?.destroy();
        this._gestures = null;
        this._menuLeave?.destroy();
        this._menuLeave = null;
        this._destroyRoundedCorners();
        this._destroyCursorFix();
        this._macosUnifier?.disable();
        this._macosUnifier = null;

        this._settings?.disconnectObject();
        this._settings = null;

        Main.setThemeStylesheet(null);
        Main.loadTheme();
    }

    _changeTheme() {
        let stylesheet = null;
        const themeName = this._settings.get_string(SETTINGS_KEY);

        if (themeName) {
            const stylesheetPaths = getThemeDirs()
                .map(dir => `${dir}/${themeName}/gnome-shell/gnome-shell.css`);

            stylesheetPaths.push(...getModeThemeDirs()
                .map(dir => `${dir}/${themeName}.css`));

            stylesheet = stylesheetPaths.find(path => {
                const file = Gio.file_new_for_path(path);
                return file.query_exists(null);
            });
        }

        if (stylesheet)
            log(`loading user theme: ${stylesheet}`);
        else
            log('loading default theme (Adwaita)');
        Main.setThemeStylesheet(stylesheet);
        Main.loadTheme();
    }

    /** Kết thúc ngay con trỏ chuột xoay vòng khi cửa sổ ứng dụng đã mở/focus (hoặc tối đa 1.2 giây cho app chạy nền). */
    _initCursorFix() {
        this._cursorTimer = 0;
        this._winCreatedId = 0;
        this._focusWinId = 0;
        this._startupChangedId = 0;

        const clearLoadingCursor = () => {
            try {
                const sn = global.display.get_startup_notification();
                const seqs = sn?.get_sequences?.() ?? [];
                for (const seq of seqs) {
                    try {
                        seq.complete();
                    } catch (_e) {
                        // Ignore
                    }
                }
                if (typeof global.display.set_cursor === 'function')
                    global.display.set_cursor(Meta.Cursor.DEFAULT);
            } catch (_e) {
                // Ignore
            }
        };

        this._winCreatedId = global.display.connect('window-created', () => {
            clearLoadingCursor();
        });
        this._focusWinId = global.display.connect('notify::focus-window', () => {
            clearLoadingCursor();
        });

        try {
            const sn = global.display.get_startup_notification();
            if (sn) {
                this._startupChangedId = sn.connect('changed', () => {
                    const seqs = sn.get_sequences?.() ?? [];
                    if (seqs.length === 0) {
                        if (typeof global.display.set_cursor === 'function')
                            global.display.set_cursor(Meta.Cursor.DEFAULT);
                        return;
                    }
                    if (this._cursorTimer) {
                        GLib.Source.remove(this._cursorTimer);
                        this._cursorTimer = 0;
                    }
                    this._cursorTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1200, () => {
                        this._cursorTimer = 0;
                        clearLoadingCursor();
                        return GLib.SOURCE_REMOVE;
                    });
                });
            }
        } catch (_e) {
            // Ignore
        }
    }

    _destroyCursorFix() {
        if (this._cursorTimer) {
            GLib.Source.remove(this._cursorTimer);
            this._cursorTimer = 0;
        }
        if (this._winCreatedId) {
            global.display.disconnect(this._winCreatedId);
            this._winCreatedId = 0;
        }
        if (this._focusWinId) {
            global.display.disconnect(this._focusWinId);
            this._focusWinId = 0;
        }
        if (this._startupChangedId) {
            try {
                global.display.get_startup_notification()?.disconnect(this._startupChangedId);
            } catch (_e) {
                // Ignore
            }
            this._startupChangedId = 0;
        }
    }

    /** Bo tròn cả 4 góc màn hình (2 góc trên logo/pin + 2 góc dưới) chuẩn MacBook, hiện cả khi chụp toàn màn hình. */
    _initRoundedCorners() {
        this._corners = [];
        this._monitorsChangedId = 0;
        const R = 14;

        const buildCorners = () => {
            for (const c of this._corners)
                c.destroy();
            this._corners = [];

            const mon = Main.layoutManager.primaryMonitor;
            if (!mon)
                return;

            // 4 corners: [x, y, cx, cy, startAngle, endAngle, cornerX, cornerY]
            const specs = [
                [mon.x, mon.y, R, R, Math.PI, 1.5 * Math.PI, 0, 0],                                         // top-left (logo)
                [mon.x + mon.width - R, mon.y, 0, R, 1.5 * Math.PI, 2 * Math.PI, R, 0],                     // top-right (pin)
                [mon.x, mon.y + mon.height - R, R, 0, 0.5 * Math.PI, Math.PI, 0, R],                        // bottom-left
                [mon.x + mon.width - R, mon.y + mon.height - R, 0, 0, 0, 0.5 * Math.PI, R, R],              // bottom-right
            ];

            for (const [x, y, cx, cy, a0, a1, kx, ky] of specs) {
                const area = new St.DrawingArea({
                    width: R,
                    height: R,
                    x,
                    y,
                    reactive: false,
                });
                area.connect('repaint', actor => {
                    const cr = actor.get_context();
                    cr.setSourceRGBA(0, 0, 0, 1);
                    cr.moveTo(kx, ky);
                    cr.arc(cx, cy, R, a0, a1);
                    cr.closePath();
                    cr.fill();
                    cr.$dispose();
                });
                Main.layoutManager.uiGroup.add_child(area);
                area.queue_repaint();
                this._corners.push(area);
            }
        };

        buildCorners();
        this._monitorsChangedId = Main.layoutManager.connect('monitors-changed', buildCorners);
    }

    _destroyRoundedCorners() {
        if (this._monitorsChangedId) {
            Main.layoutManager.disconnect(this._monitorsChangedId);
            this._monitorsChangedId = 0;
        }
        if (this._corners) {
            for (const c of this._corners)
                c.destroy();
            this._corners = [];
        }
    }
}
