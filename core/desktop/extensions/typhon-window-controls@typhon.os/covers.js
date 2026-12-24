// Fullscreen that keeps the app's own title bar or tabs, as on macOS. Told that it is fullscreen, an app such as
// Chrome or Terminal hides them, so it is not told: its window is made as large as the display, and the shell
// takes that display as fullscreen (no top bar, no dock) while such a window is the one on top there.
// F11 and videos still are the app's own fullscreen.

import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

export class Covers {
    constructor() {
        /** Each window that covers its display: its frame before, and whether it was maximized then. */
        this._windows = new Map();
        this._monitors = new Map();
        const {display} = global;
        // Everything that gives way to a fullscreen window (top bar, dock, island) asks this.
        display.get_monitor_in_fullscreen = index => this._monitors.has(index) ||
            Meta.Display.prototype.get_monitor_in_fullscreen.call(display, index);
    }

    has(w) {
        return this._windows.has(w);
    }

    get(w) {
        return this._windows.get(w) ?? null;
    }

    add(w, before) {
        this._windows.set(w, before);
        this.sync();
    }

    remove(w) {
        if (this._windows.delete(w))
            this.sync();
    }

    /** Each covered display's index, and the window on top that covers it. */
    get displays() {
        return this._monitors;
    }

    /** The window that covers display `index`, if it is the one on top there. */
    on(index) {
        return this._monitors.get(index) ?? null;
    }

    _onTop(index, stack) {
        for (const w of stack) {
            if (w.get_monitor() !== index || w.minimized || !w.showing_on_its_workspace() || w.is_above() ||
                w.get_window_type() !== Meta.WindowType.NORMAL)
                continue;
            if (this._windows.has(w))
                return w;
            // a window of the app's own, over the one that covers
            let parent = w.get_transient_for();
            while (parent && !this._windows.has(parent))
                parent = parent.get_transient_for();
            if (!parent)
                return null;
        }
        return null;
    }

    /** Looks again which displays are covered, and tells the shell if that changed. */
    sync() {
        const now = new Map();
        if (this._windows.size) {
            const workspace = global.workspace_manager.get_active_workspace();
            const stack = global.display.sort_windows_by_stacking(workspace.list_windows()).reverse();
            for (const {index} of Main.layoutManager.monitors) {
                const w = this._onTop(index, stack);
                if (w)
                    now.set(index, w);
            }
        }
        const same = now.size === this._monitors.size && [...now.keys()].every(index => this._monitors.has(index));
        this._monitors = now;
        if (!same)
            global.display.emit('in-fullscreen-changed');
    }

    destroy() {
        this._windows.clear();
        this.sync();
        delete global.display.get_monitor_in_fullscreen;
    }
}
