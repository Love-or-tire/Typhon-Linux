// SPDX-License-Identifier: GPL-3.0-or-later
// Face ID authentication glyph for the island: corner brackets scan, close into a circle, a check is drawn.

import Cairo from 'cairo';
import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {onUiScale} from './compat.js';

export const FACEID_TOTAL_MS = 1500;

const clamp01 = v => Math.min(1, Math.max(0, v));
const easeOutCubic = t => 1 - Math.pow(1 - clamp01(t), 3);
const easeInOutCubic = t => {
    const c = clamp01(t);
    return c < 0.5 ? 4 * c * c * c : 1 - Math.pow(-2 * c + 2, 3) / 2;
};
const easeOutBack = t => {
    const c = clamp01(t) - 1;
    return 1 + 2.2 * c * c * c + 1.2 * c * c;
};

// Timeline (ms): brackets appear + scan, close into a circle, check drawn, a small bounce.
const CYAN = [0x32 / 255, 0xD7 / 255, 0xF5 / 255], GREEN = [0x34 / 255, 0xC7 / 255, 0x59 / 255];
const T_IN = 170, T_SCAN_END = 560, T_CLOSE_END = 950, T_CHECK_START = 880, T_CHECK_END = 1300, T_BOUNCE_END = 1500;

/** Draws one frame at `elapsed` ms onto cairo context `cr` of size w x h; `rgb` = [r, g, b] 0..1. */
export function drawFaceId(cr, w, h, elapsed, rgb) {
    const cx = w / 2, cy = h / 2;
    const half = Math.min(w, h) * 0.40;       // half side of the bracket square / circle radius at the end
    const lw = Math.max(1.6, Math.min(w, h) * 0.075);

    const appear = clamp01(elapsed / T_IN);
    const scale = easeOutBack(appear) * (1 + (elapsed > T_CHECK_END
        ? 0.07 * Math.sin(clamp01((elapsed - T_CHECK_END) / (T_BOUNCE_END - T_CHECK_END)) * Math.PI) : 0));
    const close = easeInOutCubic((elapsed - T_SCAN_END) / (T_CLOSE_END - T_SCAN_END));
    const checkP = easeOutCubic((elapsed - T_CHECK_START) / (T_CHECK_END - T_CHECK_START));

    // Cyan while scanning and closing, turning iOS green as the check is drawn (the tone colour is not used).
    const mix = easeInOutCubic((elapsed - T_CHECK_START) / (T_CHECK_END - T_CHECK_START));
    rgb = CYAN.map((c, i) => c + (GREEN[i] - c) * mix);

    cr.save();
    cr.translate(cx, cy);
    cr.scale(scale, scale);
    cr.setLineCap(Cairo.LineCap.ROUND);
    cr.setLineJoin(Cairo.LineJoin.ROUND);
    cr.setLineWidth(lw);

    // Brackets -> circle: corner radius grows to `half`, arms shrink as the corners join.
    const rc = half * (0.30 + 0.70 * close);
    const side = half;                           // distance from centre to each edge
    const run = side - rc;                       // straight part available on each side of a corner
    const arm = run * 0.62 * (1 - close);
    const alpha = clamp01(appear * 1.4) * 1;
    cr.setSourceRGBA(rgb[0], rgb[1], rgb[2], alpha);
    for (const [sx, sy] of [[1, 1], [-1, 1], [-1, -1], [1, -1]]) {
        const ccx = sx * run, ccy = sy * run;    // centre of this corner's arc
        const a1 = sy > 0 ? Math.PI / 2 : -Math.PI / 2;
        const a2 = sx > 0 ? 0 : (sy > 0 ? Math.PI : -Math.PI);
        cr.newPath();
        cr.moveTo(ccx - sx * arm, sy * side);    // arm along the top/bottom edge, towards the middle
        cr.lineTo(ccx, sy * side);
        if (sx * sy > 0)
            cr.arcNegative(ccx, ccy, rc, a1, a2);
        else
            cr.arc(ccx, ccy, rc, a1, a2);
        cr.lineTo(sx * side, ccy - sy * arm);    // arm down the side edge
        cr.stroke();
    }

    // Scan line: a soft horizontal sweep inside the brackets while they wait.
    if (elapsed > T_IN && elapsed < T_SCAN_END + 40) {
        const sp = clamp01((elapsed - T_IN) / (T_SCAN_END - T_IN));
        const y = Math.sin(sp * Math.PI * 2) * half * 0.55;
        const fade = Math.sin(sp * Math.PI);
        cr.setSourceRGBA(rgb[0], rgb[1], rgb[2], 0.55 * fade);
        cr.setLineWidth(lw * 0.7);
        cr.moveTo(-half * 0.45, y);
        cr.lineTo(half * 0.45, y);
        cr.stroke();
        cr.setLineWidth(lw);
    }

    // Check, drawn along its path by length.
    if (checkP > 0) {
        const p0 = [-half * 0.40, half * 0.02], p1 = [-half * 0.08, half * 0.34], p2 = [half * 0.46, -half * 0.30];
        const l1 = Math.hypot(p1[0] - p0[0], p1[1] - p0[1]);
        const l2 = Math.hypot(p2[0] - p1[0], p2[1] - p1[1]);
        const drawn = checkP * (l1 + l2);
        cr.setSourceRGBA(GREEN[0], GREEN[1], GREEN[2], 1);
        cr.setLineWidth(lw * 1.15);
        cr.moveTo(p0[0], p0[1]);
        if (drawn <= l1) {
            const f = drawn / l1;
            cr.lineTo(p0[0] + (p1[0] - p0[0]) * f, p0[1] + (p1[1] - p0[1]) * f);
        } else {
            const f = (drawn - l1) / l2;
            cr.lineTo(p1[0], p1[1]);
            cr.lineTo(p1[0] + (p2[0] - p1[0]) * f, p1[1] + (p2[1] - p1[1]) * f);
        }
        cr.stroke();
    }
    cr.restore();
}

export const FaceIdGlyph = GObject.registerClass({
    Properties: {
        'progress': GObject.ParamSpec.double('progress', '', '', GObject.ParamFlags.READWRITE, 0, 1, 0),
    },
}, class FaceIdGlyph extends St.Widget {
    _init({size = 32, color = [0.04, 0.52, 1.0]} = {}) {
        super._init({layout_manager: new Clutter.BinLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._size = size;
        this._color = color;
        this._progress = 0;
        this._pending = false;
        this._area = new St.DrawingArea({x_expand: true, y_expand: true});
        this._area.connect('repaint', area => {
            const cr = area.get_context();
            const [w, h] = area.get_surface_size();
            try {
                drawFaceId(cr, w, h, this._progress * FACEID_TOTAL_MS, this._color);
            } finally {
                cr.$dispose();
            }
        });
        this.add_child(this._area);
        this._area.connect('notify::mapped', () => {
            if (this._area.mapped && this._pending)
                this._run();
        });
        onUiScale(this, scale => this.set_size(this._size * scale, this._size * scale));
    }

    set color(rgb) {
        this._color = rgb;
        this._area.queue_repaint();
    }

    get progress() {
        return this._progress;
    }

    set progress(v) {
        const c = clamp01(v);
        if (Math.abs(c - this._progress) < 0.0002)
            return;
        this._progress = c;
        this.notify('progress');
        this._area.queue_repaint();
    }

    play() {
        this.remove_all_transitions();
        const st = St.Settings.get();
        if (!st.enable_animations || (St.ReducedMotion && st.reducedMotion === St.ReducedMotion.REDUCE)) {
            this._pending = false;
            this.progress = 0.9;
            return;
        }
        this._progress = 0;
        this._area.queue_repaint();
        this._pending = true;
        if (this._area.mapped)
            this._run();
    }

    _run() {
        this._pending = false;
        this.ease_property('progress', 1, {
            delay: 40,
            duration: FACEID_TOTAL_MS,
            mode: Clutter.AnimationMode.LINEAR,
        });
    }
});
