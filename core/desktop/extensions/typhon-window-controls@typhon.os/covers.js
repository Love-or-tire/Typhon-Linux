// Fullscreen that keeps the app's own title bar or tabs, as on macOS. Told that it is fullscreen, an app such as
// Chrome or Terminal hides them, so it is not told: its window is made as large as the display, and the shell
// takes that display as fullscreen (no top bar, no dock) while such a window is the one on top there.
// F11 and videos still are the app's own fullscreen.

import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

export class Covers {
    constructor() {
        /** Each window that covers its display: its frame before, and whether it was a tile then. */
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

    /** Dialogs and windows that are always on top never count as covering, nor as lying over one that does. */
    canCover(w) {
        return w.get_window_type() === Meta.WindowType.NORMAL && !w.is_above();
    }

    _onTop(index, stack) {
        for (const w of stack) {
            if (w.get_monitor() !== index || w.minimized || !w.showing_on_its_workspace() || !this.canCover(w))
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

    /** Whether nothing lies over `w` on its own workspace, also while that is not the one in view. */
    isOnTop(w) {
        const workspace = w.get_workspace();
        return Boolean(workspace) && this._onTop(w.get_monitor(), this._stack(workspace)) === w;
    }

    _stack(workspace) {
        return global.display.sort_windows_by_stacking(workspace.list_windows()).reverse();
    }

    /** Looks again which displays are covered, and tells the shell if that changed. */
    sync() {
        const now = new Map();
        if (this._windows.size) {
            const stack = this._stack(global.workspace_manager.get_active_workspace());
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
