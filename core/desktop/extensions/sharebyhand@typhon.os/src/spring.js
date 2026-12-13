// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Damped springs drive every island animation: unlike fixed-duration easing, a spring can be
// retargeted mid-flight and keeps its velocity, so the island never jolts.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';

/** iPhone Dynamic Island tuned spring: crisp, fluid 120Hz response (~2.5% organic bounce, settles in ~0.32 s). */
const ISLAND = {stiffness: 320, damping: 29.0};
/** Critically-damped companion without overshoot, for corner and shoulder radii. */
export const GENTLE = {stiffness: 320, damping: 36.0};

const MAX_STEP = 1 / 240;
const MAX_FRAME = 0.1;
/** At rest within 0.45 px, slower than 3.5 px/s: eliminates invisible tail-spin GPU repaints. */
const REST_DISTANCE = 0.45;
const REST_SPEED = 3.5;

/** One animated value pulled toward its target by a damped spring. */
export class Spring {
    /** Starts at rest on `value`; `config` sets stiffness and damping. */
    constructor(value, config = ISLAND) {
        this.value = value;
        this.target = value;
        this.velocity = 0;
        this.config = config;
    }

    /** Retargets mid-flight, keeping the current velocity. */
    setTarget(target, config = this.config) {
        this.target = target;
        this.config = config;
    }

    /** Jumps straight to `value` with no motion. */
    reset(value) {
        this.value = this.target = value;
        this.velocity = 0;
    }

    /** Whether it is close and slow enough to count as at rest. */
    get settled() {
        return Math.abs(this.value - this.target) < REST_DISTANCE &&
            Math.abs(this.velocity) < REST_SPEED;
    }

    /** Advances by `dt` seconds; returns whether the spring is at rest. */
    step(dt) {
        // Analytical exact damped harmonic oscillator step: O(1) per frame (no inner 240Hz loop!),
        // 100% energy-accurate at 60Hz/90Hz/120Hz with zero Euler jitter!
        const t = Math.min(Math.max(dt, 0), MAX_FRAME);
        if (t > 0 && !this.settled) {
            const {stiffness: k, damping: c} = this.config;
            const x0 = this.value - this.target;
            const v0 = this.velocity;
            const w0 = Math.sqrt(k);
            const zeta = c / (2 * w0);

            if (zeta < 0.9999) {
                const wd = w0 * Math.sqrt(1 - zeta * zeta);
                const env = Math.exp(-zeta * w0 * t);
                const cosT = Math.cos(wd * t);
                const sinT = Math.sin(wd * t);
                const B = (v0 + zeta * w0 * x0) / wd;
                this.value = this.target + env * (x0 * cosT + B * sinT);
                this.velocity = env * ((B * wd - zeta * w0 * x0) * cosT - (x0 * wd + zeta * w0 * B) * sinT);
            } else {
                const env = Math.exp(-w0 * t);
                const B = v0 + w0 * x0;
                this.value = this.target + env * (x0 + B * t);
                this.velocity = env * (v0 - w0 * B * t);
            }
        }
        if (this.settled) {
            this.value = this.target;
            this.velocity = 0;
            return true;
        }
        return false;
    }
}

/** Steps springs once per frame of `actor`'s stage view, calling `onFrame` each step, until all rest. */
export class SpringDriver {
    /** Ties a frame clock to `actor`; nothing runs until start(). */
    constructor(actor, springs, onFrame) {
        this._springs = springs;
        this._onFrame = onFrame;
        this._lastFrame = 0;
        // A looping timeline is just a frame clock tied to the actor.
        this._timeline = new Clutter.Timeline({actor, duration: 1000, repeat_count: -1});
        this._timeline.connect('new-frame', () => this._tick());
    }

    /** Whether the springs are still moving. */
    get running() {
        return this._timeline?.is_playing() ?? false;
    }

    /** Starts stepping on the next frame, if not running already. */
    start() {
        if (this._timeline.is_playing())
            return;
        this._lastFrame = GLib.get_monotonic_time();
        this._timeline.start();
    }

    /** Steps every spring by the real time since the last frame; stops once all rest. */
    _tick() {
        const now = GLib.get_monotonic_time();
        const dt = (now - this._lastFrame) / 1e6;
        this._lastFrame = now;

        let settled = true;
        for (const spring of this._springs)
            settled = spring.step(dt) && settled;
        this._onFrame();
        if (settled)
            this._timeline.stop();
    }

    /** Stops and frees the frame clock. */
    destroy() {
        this._timeline.stop();
        this._timeline.run_dispose();
        this._timeline = null;
    }
}
