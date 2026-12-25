// Tiling by dragging, as on macOS: a window dragged to the left or right edge of the screen takes that half,
// to a corner that quarter, to the top edge the whole screen. The place it would take is shown while dragging.
// A tiled window dragged away gets its former size back.

import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Mtk from 'gi://Mtk';
import Clutter from 'gi://Clutter';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {TilePreview} from 'resource:///org/gnome/shell/ui/windowManager.js';

const POLL_MS = 25;
const EDGE_PX = 2;            // how close to the edge the pointer has to be
const CORNER_SHARE = 0.2;     // the part of the left / right edge, from its ends, that means a quarter
const DRAG_THRESHOLD = 8;     // a click on the title bar is no drag

const MOVING = [Meta.GrabOp.MOVING, Meta.GrabOp.MOVING_UNCONSTRAINED];

/** The layout for a pointer at (x, y), or null away from the edges. */
export function zoneAt(mon, x, y) {
    const left = x <= mon.x + EDGE_PX;
    const right = x >= mon.x + mon.width - 1 - EDGE_PX;
    if (left || right) {
        const side = left ? 'left' : 'right';
        const at = (y - mon.y) / mon.height;
        return at < CORNER_SHARE ? `top-${side}` : at > 1 - CORNER_SHARE ? `bottom-${side}` : side;
    }
    return y <= mon.y + EDGE_PX ? 'fill' : null;
}

export function newTilePreview() {
    const preview = new TilePreview();
    preview.set_style('background-color: rgba(255, 255, 255, 0.2); border: 1px solid rgba(255, 255, 255, 0.4); border-radius: 12px;');
    return preview;
}

export function openTilePreview(preview, w, {x, y, width, height}, monitor) {
    // still fading out from a moment ago: it would stay away
    if (!preview._showing) {
        preview.remove_all_transitions();
        preview._reset?.();
    }
    preview.open(w, new Mtk.Rectangle({x, y, width, height}), monitor);
}

export class EdgeTiling {
    /**
     * @param {object} hooks what the drag needs to know and do
     * @param {Function} hooks.canTile (window) whether it can be tiled
     * @param {Function} hooks.rectFor (window, layout, monitorIndex) where a layout puts it
     * @param {Function} hooks.tile (window, layout, monitorIndex) puts it there
     * @param {Function} hooks.formerSize (window) the size before it was tiled, or null
     * @param {Function} hooks.retiled (window, size) back in its tile after a cancelled drag
     * @param {Function} hooks.grabbed (window) the user has taken hold of it
     * @param {Function} hooks.untiled (window) it is no longer tiled
     */
    constructor(hooks) {
        this._hooks = hooks;
        this._drag = null;
        this._preview = null;
        this._sigs = [
            global.display.connect('grab-op-begin', (_d, w, op) => this._begin(w, op)),
            global.display.connect('grab-op-end', (_d, w) => this._end(w)),
        ];
    }

    _begin(w, op) {
        this._stop();
        if (!w)
            return;
        this._hooks.grabbed(w);
        if (!MOVING.includes(op)) {
            // resized by hand: this is its own size now
            if (![Meta.GrabOp.NONE, Meta.GrabOp.KEYBOARD_MOVING].includes(op))
                this._hooks.untiled(w);
            return;
        }
        const [x, y] = global.get_pointer();
        this._drag = {w, x, y, moved: false, zone: null, monitor: -1, size: null, id: 0};
        this._drag.id = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POLL_MS, () => {
            this._update();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _update() {
        const drag = this._drag;
        const [x, y] = global.get_pointer();
        if (!drag.moved) {
            if (Math.hypot(x - drag.x, y - drag.y) < DRAG_THRESHOLD)
                return;
            drag.moved = true;
            this._giveSizeBack(drag);
        }
        const monitor = Main.layoutManager.monitors.find(m =>
            x >= m.x && x < m.x + m.width && y >= m.y && y < m.y + m.height);
        const zone = monitor && this._hooks.canTile(drag.w) ? zoneAt(monitor, x, y) : null;
        if (zone === drag.zone && (!zone || monitor.index === drag.monitor))
            return;
        drag.zone = zone;
        drag.monitor = monitor?.index ?? -1;
        if (!zone) {
            this._preview?.close();
            return;
        }
        this._preview ??= newTilePreview();
        openTilePreview(this._preview, drag.w, this._hooks.rectFor(drag.w, zone, drag.monitor), drag.monitor);
    }

    _giveSizeBack(drag) {
        const size = this._hooks.formerSize(drag.w);
        if (!size)
            return;
        drag.former = size;
        const f = drag.w.get_frame_rect();
        // The drag keeps the pointer at its distance from the window's left edge. A window that would get too
        // narrow for that slips off the pointer, so it changes size on the drop.
        if (drag.x - f.x < size.width - 40) {
            this._hooks.untiled(drag.w);
            drag.w.move_resize_frame(true, f.x, f.y, size.width, size.height);
        } else {
            drag.size = {width: size.width, height: size.height};
        }
    }

    _end(w) {
        const drag = this._drag;
        this._stop();
        if (!drag || drag.w !== w || !drag.moved)
            return;
        const [x, , mods] = global.get_pointer();
        const cancelled = Boolean(mods & Clutter.ModifierType.BUTTON1_MASK); // Escape, the button still down
        if (cancelled) {
            if (drag.former)
                this._hooks.retiled(w, drag.former);
        } else if (drag.zone) {
            this._hooks.tile(w, drag.zone, drag.monitor);
        } else if (drag.size) {
            this._hooks.untiled(w);
            const f = w.get_frame_rect();
            const {width, height} = drag.size;
            const share = (x - f.x) / f.width;
            w.move_resize_frame(true, Math.round(x - share * width), f.y, width, height);
        }
    }

    _stop() {
        if (this._drag?.id)
            GLib.source_remove(this._drag.id);
        this._drag = null;
        this._preview?.close();
    }

    destroy() {
        this._stop();
        for (const id of this._sigs)
            global.display.disconnect(id);
        this._sigs = [];
        this._preview?.destroy();
        this._preview = null;
    }
}
