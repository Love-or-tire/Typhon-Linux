// A fullscreen window's own space, as on macOS: a workspace right of the one it was on, so three fingers sideways go
// between the desktop and the app. Out of fullscreen it returns to its desktop, and GNOME removes the empty space.

import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const now = () => global.get_current_time();

/** Whether `workspace` still exists. */
const exists = workspace => Boolean(workspace) && workspace.index() >= 0 &&
    global.workspace_manager.get_workspace_by_index(workspace.index()) === workspace;

/** Ordinary windows on `workspace`, but for `w` and what belongs to it. */
const others = (workspace, w) => workspace.list_windows().filter(o => {
    let top = o;
    while (top.get_transient_for())
        top = top.get_transient_for();
    return top !== w && !o.on_all_workspaces && !o.skip_taskbar;
});

export class Spaces {
    constructor() {
        /** Each window with a space of its own: that space, and the desktop it came from. */
        this._spaces = new Map();
    }

    get(w) {
        return this._spaces.get(w) ?? null;
    }

    /** Alone on its desktop, a window already has that to itself. */
    enter(w) {
        const home = w.get_workspace();
        if (this._spaces.has(w) || w.on_all_workspaces || !home?.active || !Meta.prefs_get_dynamic_workspaces() ||
            Main.overview.visible || !others(home, w).length)
            return;
        const index = home.index() + 1;
        const manager = global.workspace_manager;
        // GNOME makes room by moving the windows of every later workspace one on: the records go with them.
        const moved = ws => exists(ws) && ws.index() >= index ? ws.index() + 1 : null;
        const later = [...this._spaces.values()].map(own => [own, moved(own.space), moved(own.home)]);
        this._busy = true;
        try {
            Main.wm.insertWorkspace(index);
            for (const [own, space, desktop] of later) {
                if (space !== null)
                    own.space = manager.get_workspace_by_index(space);
                if (desktop !== null)
                    own.home = manager.get_workspace_by_index(desktop);
            }
            const space = manager.get_workspace_by_index(index);
            if (!space)
                return;
            this._spaces.set(w, {space, home});
            this._go(w, space);
        } finally {
            this._busy = false;
        }
    }

    /** Taken to another workspace or display by hand, its space is no longer its own. */
    sync() {
        if (this._busy)
            return;
        for (const [w, {space, home}] of this._spaces) {
            if (!w.on_all_workspaces && w.get_workspace() === space)
                continue;
            this._spaces.delete(w);
            this._showDesktop(w, space, home);
        }
    }

    /** The view goes from `space` to the desktop if nothing but `w` is, or was, there. */
    _showDesktop(w, space, home) {
        if (space.active && exists(home) && !Main.overview.visible && !others(space, w).length)
            home.activate(now());
    }

    /** Minimized, the window leaves its space empty. It returns there with the window. */
    minimized(w) {
        const own = this._spaces.get(w);
        if (own)
            this._showDesktop(w, own.space, own.home);
    }

    /** While the screen is locked this is taken down: the windows keep their records for the next one. */
    save() {
        for (const [w, own] of this._spaces)
            w._typhonSpace = own;
    }

    restore(w) {
        const own = w._typhonSpace;
        delete w._typhonSpace;
        if (own && exists(own.space) && w.get_workspace() === own.space)
            this._spaces.set(w, own);
    }

    /** The shell takes the top bar's room from every workspace alike. In the space of a covering window that is only
     * right while it is another window's turn there; seen from the desktop it would shrink, and grow on the way in. */
    keepWhole(covers) {
        for (const [w, {space}] of this._spaces) {
            if (space.active || !exists(space) || !covers?.has(w))
                continue;
            const {y} = space.get_work_area_for_monitor(w.get_monitor());
            if (y !== global.display.get_monitor_geometry(w.get_monitor()).y)
                space.set_builtin_struts([]);
        }
    }

    /** Out of fullscreen: back to the desktop, unless the user has moved it elsewhere meanwhile. */
    leave(w) {
        const own = this._spaces.get(w);
        if (!own)
            return;
        this._spaces.delete(w);
        const {space, home} = own;
        if (w.get_workspace() !== space || !exists(home))
            return;
        // what was opened meanwhile comes along
        others(space, w).forEach(o => o.get_transient_for() || o.change_workspace(home));
        for (const other of this._spaces.values()) {
            if (other.home === space)
                other.home = home;
        }
        if (space.active)
            this._go(w, home);
        else
            w.change_workspace(home);
    }

    /** `w` is being closed: its space goes, so the desktop slides back in. */
    closed(w) {
        const own = this._spaces.get(w);
        if (!own)
            return;
        this._spaces.delete(w);
        this._showDesktop(w, own.space, own.home);
    }

    /** Takes `w` and the view to `workspace` with nothing sliding: the window stays where it is on the screen. */
    _go(w, workspace) {
        const {wm} = Main;
        const own = Object.hasOwn(wm, '_shouldAnimate') ? wm._shouldAnimate : null;
        wm._shouldAnimate = () => false;
        try {
            w.change_workspace(workspace);
            workspace.activate_with_focus(w, now());
        } finally {
            if (own)
                wm._shouldAnimate = own;
            else
                delete wm._shouldAnimate;
        }
    }

    destroy() {
        this._spaces.clear();
    }
}
