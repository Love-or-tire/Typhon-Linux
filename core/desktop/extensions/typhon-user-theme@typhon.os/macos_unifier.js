// SPDX-FileCopyrightText: 2026 Love-or-tire
//
// SPDX-License-Identifier: MIT
//
// Typhon's own code: dock icon zoom, rounded window corners and glass styling, loaded by
// extension.js. MIT is compatible with the GPL-2.0-or-later extension it ships in.

import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import Graphene from 'gi://Graphene';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const CORNER_RADIUS = 16.0;
const ANIMATION_SPEED_FACTOR = 0.65;

// Continuous Raised-Cosine Dock Magnification & Pill Expansion (zero-jitter, vector crisp)
const DOCK_MAX_SCALE = 1.50;
const DOCK_SIGMA_PX = 148;        // Wider raised-cosine field blends neighboring icons
const DOCK_LIFT_PX = 8;           // Keep the larger icon visually clear of the Dock rim
const DOCK_RAMP_RATE = 15;        // Softer hover envelope without a sluggish start
const DOCK_CURSOR_RATE = 30;      // Smooth cursor tracking with only a short lag
const DOCK_GLASS_STYLE_OVERRIDES = new Set([
    'background', 'background-color', 'border', 'border-color', 'border-width',
    'border-style', 'border-left', 'border-right', 'border-top', 'border-bottom',
    'border-radius', 'box-shadow',
]);

// A single deform mesh keeps the Genie shape without spawning clone actors.
const DOCK_ZOOM_MINIMIZE_MS = 380;
const DOCK_ZOOM_RESTORE_MS = 320;
const MAXIMIZE_ZOOM_REAL_MS = 200;

const isAlive = obj => {
    if (!obj)
        return false;
    if (destroyedActors.has(obj))
        return false;
    if (!(obj instanceof GObject.Object))
        return true;
    try {
        if (obj.toString().includes('FINALIZED'))
            return false;
        if (obj instanceof Clutter.Actor && !watchedActors.has(obj)) {
            watchedActors.add(obj);
            obj.connect('destroy', markActorDestroyed);
        }
        return true;
    } catch (_) {
        return false;
    }
};

const watchedActors = new WeakSet();
const destroyedActors = new WeakSet();
function markActorDestroyed(actor) {
    destroyedActors.add(actor);
}

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const lerp = (a, b, t) => a + (b - a) * t;
const smooth01 = t => t * t * (3 - 2 * t);
const smoothstep = (edge0, edge1, value) => {
    const t = clamp((value - edge0) / (edge1 - edge0), 0, 1);
    return t * t * (3 - 2 * t);
};

const FLUTTER_SNAP_WM_CLASSES = new Set([
    'snap-store',
    'firmware-updater',
    'desktop-security-center',
    'security_center',
]);

/* ============================================================================
 * 1. GPU Rounded-Corner Fragment Snippet (for floating X11/Flutter windows)
 * ============================================================================ */
const ROUND_SHADER_DECL = `
uniform float u_radius;
uniform float u_width;
uniform float u_height;
uniform float u_clip_x;
uniform float u_clip_y;
uniform float u_clip_w;
uniform float u_clip_h;
uniform float u_genie_enabled;
uniform float u_genie_progress;
uniform float u_genie_ratio;

float macos_sd_round_box(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

void macos_round_frag() {
    vec2 uv = cogl_tex_coord_in[0].xy;
    vec2 sample_uv = uv;
    float genie_cov = 1.0;
    if (u_genie_enabled > 0.5) {
        float front_start = (1.0 - uv.y) * 0.58;
        float front = smoothstep(front_start, front_start + 0.42, u_genie_progress);
        float span = mix(1.0, clamp(u_genie_ratio, 0.015, 1.0), front);
        float left = 0.5 - span * 0.5;
        float right = 0.5 + span * 0.5;
        float aa = max(fwidth(uv.x), 0.0006);
        genie_cov = smoothstep(left - aa, left + aa, uv.x) *
                    (1.0 - smoothstep(right - aa, right + aa, uv.x));
        sample_uv.x = clamp((uv.x - left) / max(span, 0.001), 0.0, 1.0);
    }
    vec4 texel = texture2D(cogl_sampler0, sample_uv);
    vec2 pos = sample_uv * vec2(max(1.0, u_width), max(1.0, u_height));
    vec2 local = pos - vec2(u_clip_x, u_clip_y);
    vec2 size = vec2(max(1.0, u_clip_w), max(1.0, u_clip_h));
    float r = min(u_radius, min(size.x, size.y) * 0.5);
    float d = macos_sd_round_box(local - size * 0.5, size * 0.5, r);
    float aa = max(fwidth(d), 0.75);
    float cov = (1.0 - smoothstep(-aa * 0.5, aa * 0.5, d)) * genie_cov;
    cogl_color_out = texel * cov;
}
`;

let sharedRoundSnippet = null;
const roundTemplates = new WeakMap();
function getRoundSnippet() {
    if (!sharedRoundSnippet) {
        sharedRoundSnippet = Cogl.Snippet.new(Cogl.SnippetHook.FRAGMENT, ROUND_SHADER_DECL, null);
        sharedRoundSnippet.set_replace('macos_round_frag(); cogl_color_out *= cogl_color_in.a;');
    }
    return sharedRoundSnippet;
}
function getRoundTemplate(context) {
    let tpl = roundTemplates.get(context);
    if (!tpl) {
        tpl = Cogl.Pipeline.new(context);
        tpl.set_layer_filters(0, Cogl.PipelineFilter.LINEAR, Cogl.PipelineFilter.LINEAR);
        tpl.set_layer_wrap_mode(0, Cogl.PipelineWrapMode.CLAMP_TO_EDGE);
        tpl.add_snippet(getRoundSnippet());
        roundTemplates.set(context, tpl);
    }
    return tpl;
}

let paintedView = null;
const boxHelper = new Clutter.ActorBox();
const colorHelper = new Cogl.Color();

function registerUniqueEffectClass(baseName, cls) {
    let gtypeName = baseName;
    let seq = 1;
    while (Boolean(GObject.type_from_name(gtypeName)))
        gtypeName = `${baseName}_${++seq}`;
    return GObject.registerClass({GTypeName: gtypeName}, cls);
}

const MacOSCornerEffect = registerUniqueEffectClass('MacOSUnifiedCornerEffectV10',
class MacOSCornerEffect extends Clutter.Effect {
    _init(metaWindow) {
        super._init();
        this._metaWindow = metaWindow;
        this._target = null;
        this._enabledCorner = true;
        this._sourceValid = false;
        this._genieProgress = null;
        this._genieRatio = 1.0;
    }

    setGenieProgress(progress, ratio) {
        this._genieProgress = clamp(progress, 0, 1);
        this._genieRatio = clamp(ratio, 0.015, 1.0);
        this.queue_repaint();
    }

    clearGenie() {
        this._genieProgress = null;
        this.queue_repaint();
    }

    setCornerEnabled(enabled) {
        if (this._enabledCorner === enabled)
            return;
        this._enabledCorner = enabled;
        this._sourceValid = false;
        this.queue_repaint();
    }

    invalidateCache() {
        this._sourceValid = false;
    }

    _ensureTarget(context, w, h) {
        const tw = Math.max(2, Number.isFinite(w) ? Math.ceil(w) : 2);
        const th = Math.max(2, Number.isFinite(h) ? Math.ceil(h) : 2);
        if (this._target && this._target.context === context &&
            this._target.tw >= tw && this._target.th >= th &&
            this._target.tw <= tw * 2 && this._target.th <= th * 2) {
            if (this._target.uw !== tw || this._target.uh !== th) {
                this._target.uw = tw;
                this._target.uh = th;
                this._target.fb.set_viewport(0, 0, tw, th);
                this._sourceValid = false;
            }
            return;
        }
        const capW = Math.max(tw, 64);
        const capH = Math.max(th, 64);
        const tex = Cogl.Texture2D.new_with_size(context, capW, capH);
        tex.set_components(Cogl.TextureComponents.RGBA);
        tex.allocate();
        const fb = Cogl.Offscreen.new_with_texture(tex);
        fb.allocate();
        fb.set_modelview_matrix(new Graphene.Matrix().init_identity());
        fb.set_viewport(0, 0, tw, th);

        const layerPipeline = Cogl.Pipeline.new(context);
        layerPipeline.set_layer_texture(0, tex);

        const pipeline = getRoundTemplate(context).copy();
        pipeline.set_layer_texture(0, tex);

        this._target = {
            context, tex, fb, layerPipeline, pipeline,
            tw: capW, th: capH, uw: tw, uh: th,
            aw: 0, ah: 0,
            locR: pipeline.get_uniform_location('u_radius'),
            locW: pipeline.get_uniform_location('u_width'),
            locH: pipeline.get_uniform_location('u_height'),
            locCX: pipeline.get_uniform_location('u_clip_x'),
            locCY: pipeline.get_uniform_location('u_clip_y'),
            locCW: pipeline.get_uniform_location('u_clip_w'),
            locCH: pipeline.get_uniform_location('u_clip_h'),
            locGenie: pipeline.get_uniform_location('u_genie_enabled'),
            locGenieProgress: pipeline.get_uniform_location('u_genie_progress'),
            locGenieRatio: pipeline.get_uniform_location('u_genie_ratio'),
        };
        this._sourceValid = false;
    }

    vfunc_paint(node, paintContext, flags) {
        const actor = this.get_actor();
        const genieActive = this._genieProgress !== null;
        if (!actor || (!this._enabledCorner && !genieActive) ||
            (flags & Clutter.EffectPaintFlags.BYPASS_EFFECT)) {
            node.add_child(new Clutter.ActorNode(actor, -1));
            return;
        }
        const aw = actor.width;
        const ah = actor.height;
        if (!Number.isFinite(aw) || !Number.isFinite(ah) || aw < 2 || ah < 2 || !actor.mapped) {
            node.add_child(new Clutter.ActorNode(actor, -1));
            return;
        }
        const fb = paintedView ? paintContext.get_framebuffer() : null;
        const context = fb ? fb.get_context() : this._target?.context;
        if (!context) {
            node.add_child(new Clutter.ActorNode(actor, -1));
            return;
        }

        let resScale = 1.0;
        try {
            const rs = actor.get_resource_scale();
            resScale = Array.isArray(rs) ? (rs[0] && rs[1] > 0 ? rs[1] : 1.0) : (Number.isFinite(rs) && rs > 0 ? rs : 1.0);
        } catch (_) { resScale = 1.0; }

        this._ensureTarget(context, aw * resScale, ah * resScale);
        const t = this._target;
        if (t.aw !== aw || t.ah !== ah) {
            t.aw = aw;
            t.ah = ah;
            t.fb.orthographic(0, 0, aw, ah, -1, 1);
            this._sourceValid = false;
        }

        // Always refresh the offscreen texture during live stage paints: Wayland/X11 client
        // surface damage queues redraws on child MetaSurfaceActors without setting ACTOR_DIRTY
        // on the parent MetaWindowActor, so skipping on !ACTOR_DIRTY froze typed text & clicks.
        if (fb !== null || !this._sourceValid) {
            const layer = Clutter.LayerNode.new_to_framebuffer(t.fb, t.layerPipeline);
            layer.add_child(new Clutter.ActorNode(actor, 255));
            node.add_child(layer);
            this._sourceValid = true;
        }

        const frame = this._metaWindow.get_frame_rect();
        const buf = this._metaWindow.get_buffer_rect();
        const sx = buf.width > 0 ? aw / buf.width : 1;
        const sy = buf.height > 0 ? ah / buf.height : 1;
        const cx = (frame.x - buf.x) * sx * resScale;
        const cy = (frame.y - buf.y) * sy * resScale;
        const cw = frame.width * sx * resScale;
        const ch = frame.height * sy * resScale;
        const rPx = CORNER_RADIUS * resScale;

        t.pipeline.set_uniform_1f(t.locR, rPx);
        t.pipeline.set_uniform_1f(t.locW, t.tw);
        t.pipeline.set_uniform_1f(t.locH, t.th);
        t.pipeline.set_uniform_1f(t.locCX, cx);
        t.pipeline.set_uniform_1f(t.locCY, cy);
        t.pipeline.set_uniform_1f(t.locCW, cw);
        t.pipeline.set_uniform_1f(t.locCH, ch);
        t.pipeline.set_uniform_1f(t.locGenie, genieActive ? 1.0 : 0.0);
        t.pipeline.set_uniform_1f(t.locGenieProgress, genieActive ? this._genieProgress : 0.0);
        t.pipeline.set_uniform_1f(t.locGenieRatio, genieActive ? this._genieRatio : 1.0);

        const op = actor.get_paint_opacity() / 255.0;
        colorHelper.init_from_4f(op, op, op, op);
        t.pipeline.set_color(colorHelper);

        const out = new Clutter.PipelineNode(t.pipeline);
        const uMax = t.uw / t.tw;
        const vMax = t.uh / t.th;
        boxHelper.init(0, 0, aw, ah);
        out.add_texture_rectangle(boxHelper, 0, 0, uMax, vMax);
        node.add_child(out);
    }

    vfunc_set_actor(actor) {
        this._target = null;
        this._sourceValid = false;
        super.vfunc_set_actor(actor);
    }
});

/* ============================================================================
 * 2. Continuous Raised-Cosine Dock Magnifier (Zero Relayout Jitter, Razor-Sharp)
 * ============================================================================ */
class MacOSDockMagnifier {
    constructor() {
        this._stageSig = 0;
        this._dockBoxSigs = new Map();
        this._timeline = null;
        this._lastUs = 0;
        this._envelope = 0.0;
        this._smoothPx = null;
        this._magnifiedClones = new Map();
        this._glassStyles = new Map();
        this._touchedItems = new Set();
        this._touchedBgs = new Set();
        this._docks = new Set();
        this._dockSigs = [];
        this._unclipped = [];
        this._reclipSliders = new Set();
    }

    enable() {
        if (this._stageSig)
            return;

        this._timeline = new Clutter.Timeline({actor: global.stage, duration: 1000, repeat_count: -1});
        this._timeline.connect('new-frame', () => this._tick());

        this._stageSig = global.stage.connect('captured-event', (_stage, event) => {
            const type = event.type();
            if (type === Clutter.EventType.MOTION ||
                type === Clutter.EventType.ENTER ||
                type === Clutter.EventType.LEAVE) {
                this._wakeIfNeeded();
            }
            return Clutter.EVENT_PROPAGATE;
        });

        this._wakeIfNeeded();
        const connect = (object, signal, callback) =>
            this._dockSigs.push([object, object.connect(signal, callback)]);
        // Docks are made anew after a change of screen or scale: those get the same look and rules at once.
        connect(Main.uiGroup, 'child-added', (_group, child) => {
            if (child.name === 'dashtodockContainer')
                this._adoptDock(child);
        });
        connect(Main.overview, 'showing', () => this._showDocks());
        connect(Main.overview, 'shown', () => this._showDocks());
        for (const container of this.findContainers())
            this._adoptDock(container);
    }

    /** Glass background, and no hiding while the overview or the app menu is open. */
    _adoptDock(container) {
        if (this._docks.has(container))
            return;
        this._docks.add(container);
        container.connect('destroy', () => this._docks.delete(container));
        this._applyGlassBackground(container.dash?._background);

        const animateOut = container._animateOut;
        if (typeof animateOut !== 'function')
            return;
        container._animateOut = function (...args) {
            if (!Main.overview.visibleTarget)
                animateOut.apply(this, args);
        };
    }

    /** The dock belongs to the overview and the app menu, whatever state autohide left it in. */
    _showDocks() {
        for (const container of this.findContainers()) {
            this._adoptDock(container);
            const slider = container._slider;
            if (!slider || typeof container._animateIn !== 'function')
                continue;
            container._ignoreHover = true;
            container.show();
            container.opacity = 255;
            const group = Main.layoutManager.overviewGroup;
            const siblings = Main.uiGroup.get_children();
            if (container.get_parent() === Main.uiGroup && group.get_parent() === Main.uiGroup &&
                siblings.indexOf(container) < siblings.indexOf(group))
                Main.uiGroup.set_child_above_sibling(container, group);
            if (slider.slideX < 1 && !(slider.get_transition('slide-x')?.get_interval().peek_final_value() === 1)) {
                container.dockState = 0; // hidden, so that it slides in even if it was thought to be out
                container._animateIn(0.12, 0);
            }
        }
    }

    disable() {
        if (this._stageSig) {
            try { global.stage.disconnect(this._stageSig); } catch (_) {}
            this._stageSig = 0;
        }
        for (const [box, id] of this._dockBoxSigs) {
            if (isAlive(box)) {
                try { box.disconnect(id); } catch (_) {}
            }
        }
        this._dockBoxSigs.clear();
        for (const [object, id] of this._dockSigs)
            object.disconnect(id);
        this._dockSigs = [];
        for (const container of this._docks)
            delete container._animateOut;
        this._docks.clear();
        this._timeline?.stop();
        this._timeline = null;
        this._resetAll();
        this._restoreGlassStyles();
    }

    findContainers() {
        const out = [];
        for (const ch of Main.uiGroup.get_children?.() ?? []) {
            if (isAlive(ch) && ch.name === 'dashtodockContainer')
                out.push(ch);
        }
        if (out.length > 0)
            return out;
        for (const grp of Main.layoutManager.uiGroup?.get_children?.() ?? []) {
            for (const ch of grp.get_children?.() ?? []) {
                if (isAlive(ch) && ch.name === 'dashtodockContainer')
                    out.push(ch);
            }
        }
        return out;
    }

    _wakeIfNeeded() {
        const [, py] = global.get_pointer();
        const mon = Main.layoutManager.primaryMonitor;
        const bottomEdge = mon ? mon.y + mon.height : global.stage.height;
        if ((py >= bottomEdge - 180 && !Main.overview.visible) || this._envelope > 0.001) {
            if (this._timeline && !this._timeline.is_playing()) {
                this._lastUs = GLib.get_monotonic_time();
                this._timeline.start();
            }
        }
    }

    _magnifiedClone(source, app) {
        if (!isAlive(source) || source.width <= 0 || source.height <= 0)
            return null;

        const existing = this._magnifiedClones.get(source);
        if (existing && isAlive(existing.clone))
            return existing;

        const originalOpacity = existing?.originalOpacity ?? source.opacity;
        if (existing && isAlive(existing.clone))
            existing.clone.destroy();

        try {
            // Render a detached app icon instead of Clutter.Clone: a clone still
            // inherits the source's paint opacity and can disappear with it.
            const clone = app?.create_icon_texture?.(
                Math.max(1, Math.ceil(Math.min(source.width, source.height) * DOCK_MAX_SCALE)));
            if (!isAlive(clone) || !(clone instanceof Clutter.Actor))
                return null;
            clone.reactive = false;
            clone.set_size(source.width, source.height);
            clone.set_pivot_point(0.5, 1.0);
            clone.opacity = originalOpacity;
            Main.uiGroup.add_child(clone);
            const state = {clone, originalOpacity};
            this._magnifiedClones.set(source, state);
            // Keep one painted copy. The clone is in uiGroup above the Dock's clip;
            // hiding the in-Dock source prevents the doubled icon seen before.
            source.opacity = 0;
            return state;
        } catch (_) {
            return null;
        }
    }

    _releaseMagnifiedClone(source, state) {
        if (isAlive(source))
            source.opacity = state.originalOpacity;
        if (isAlive(state.clone)) {
            try { state.clone.destroy(); } catch (_) {}
        }
    }

    _destroyMagnifiedClones() {
        for (const [source, state] of this._magnifiedClones)
            this._releaseMagnifiedClone(source, state);
        this._magnifiedClones.clear();
    }

    _restoreGlassStyles() {
        for (const [actor, state] of this._glassStyles) {
            if (isAlive(actor)) {
                if (state.signalId) {
                    try { actor.disconnect(state.signalId); } catch (_) {}
                }
                try { actor.set_style(state.original); } catch (_) {}
            }
        }
        this._glassStyles.clear();
    }

    _applyGlassBackground(bg) {
        if (!isAlive(bg) || typeof bg.get_style !== 'function' || typeof bg.set_style !== 'function')
            return;

        let state = this._glassStyles.get(bg);
        const current = bg.get_style();
        if (!state) {
            state = {original: current, applied: null, signalId: 0};
            this._glassStyles.set(bg, state);
            // Ubuntu Dock's transparency manager rewrites this actor's inline style
            // on window/workspace changes. Reapply after those writes; our own style
            // notification is ignored once it matches `state.applied`.
            try {
                state.signalId = bg.connect('notify::style', () => this._applyGlassBackground(bg));
            } catch (_) {}
        } else if (current === state.applied) {
            return;
        } else {
            // Preserve any style the Ubuntu theme manager changed while this module ran.
            state.original = current;
        }

        // St's inline style parser can keep the first duplicate declaration when
        // Ubuntu Dock already supplied a background/border. Remove only those
        // competing declarations so our glass values actually win, preserving
        // unrelated theme rules such as transition timing and corner radius.
        const base = (state.original ?? '').split(';').filter(rule => {
            const colon = rule.indexOf(':');
            if (colon < 0)
                return false;
            const property = rule.slice(0, colon).trim().toLowerCase();
            return !DOCK_GLASS_STYLE_OVERRIDES.has(property);
        }).join('; ');
        const baseStyle = base ? `${base}; ` : '';
        // No box-shadow: St paints it under the middle of a see-through box but not under its corners.
        state.applied = `${baseStyle}background-color: rgba(255, 255, 255, 0.18); ` +
            'border: 1px solid rgba(255, 255, 255, 0.22); ' +
            'border-radius: 20px; ' +
            'box-shadow: none;';
        if (current !== state.applied)
            bg.set_style(state.applied);
    }

    /**
     * Closed-form integral of raised-cosine magnification curve:
     * M(u) = int_0^u 0.5 * (1 + cos(pi * t / L)) dt  for |t| <= L, clamped at +-L.
     * Guarantees neighbor icons part with C1 continuity and zero feedback oscillation!
     */
    _waveIntegral(u, L) {
        const uc = clamp(u, -L, L);
        return 0.5 * (uc + (L / Math.PI) * Math.sin(Math.PI * uc / L));
    }

    _tick() {
        const now = GLib.get_monotonic_time();
        const dt = clamp((now - this._lastUs) / 1e6, 0.001, 0.05);
        this._lastUs = now;

        const [rawPx, rawPy] = global.get_pointer();
        const uiScale = St.ThemeContext.get_for_stage(global.stage).scale_factor || 1;
        const spread = DOCK_SIGMA_PX * uiScale;
        const liftMax = DOCK_LIFT_PX * uiScale;
        const gain = DOCK_MAX_SCALE - 1.0;

        const containers = this.findContainers();
        let shouldMagnify = false;

        for (const container of containers) {
            if (!isAlive(container) || !container.mapped)
                continue;
            const dbox = container._box;
            if (isAlive(dbox) && !this._dockBoxSigs.has(dbox)) {
                const id = dbox.connect('notify::hover', () => this._wakeIfNeeded());
                this._dockBoxSigs.set(dbox, id);
            }

            const dash = container.dash;
            const box = dash?._box;
            if (!isAlive(dash) || !isAlive(box))
                continue;

            this._applyGlassBackground(dash._background);

            const mon = container._monitor ?? Main.layoutManager.primaryMonitor;
            const monBottom = mon ? mon.y + mon.height : global.stage.height;
            const slideX = container._slider?.slideX ?? 1;

            // Unscaled Dock pill geometry for stable hit-testing
            const [bx] = box.get_transformed_position();
            const bw = box.width;
            const padX = (42 + gain * DOCK_SIGMA_PX * 0.5) * uiScale;
            const inX = rawPx >= bx - padX && rawPx <= bx + bw + padX;
            const inY = rawPy >= monBottom - 118 * uiScale && rawPy <= monBottom + 4;

            if (!Main.sessionMode.isLocked &&
                !Main.overview.visible &&
                !(St.ReducedMotion !== undefined && St.Settings.get().reducedMotion === St.ReducedMotion.REDUCE) &&
                slideX > 0.85 &&
                (dbox?.hover || (inX && inY))) {
                shouldMagnify = true;
            }
        }

        const targetEnv = shouldMagnify ? 1.0 : 0.0;
        const envAlpha = 1.0 - Math.exp(-DOCK_RAMP_RATE * dt);
        this._envelope += (targetEnv - this._envelope) * envAlpha;
        if (Math.abs(this._envelope - targetEnv) < 0.0015)
            this._envelope = targetEnv;

        if (this._smoothPx === null || !shouldMagnify) {
            this._smoothPx = rawPx;
        } else {
            const pxAlpha = 1.0 - Math.exp(-DOCK_CURSOR_RATE * dt);
            this._smoothPx += (rawPx - this._smoothPx) * pxAlpha;
        }

        const env = this._envelope;
        const px = this._smoothPx;
        const liveCloneSources = new Set();

        for (const container of containers) {
            if (!isAlive(container) || !container.mapped)
                continue;
            const dash = container.dash;
            const box = dash?._box;
            if (!isAlive(dash) || !isAlive(box))
                continue;

            const children = box.get_children().filter(c => isAlive(c) && c.visible);
            if (children.length === 0)
                continue;

            if (env <= 0.001 && !shouldMagnify) {
                for (const item of children) {
                    item.translation_x = 0;
                    if (isAlive(item.label))
                        item.label.translation_y = 0;
                }
                const bg = dash._background;
                if (isAlive(bg)) {
                    bg.scale_x = 1.0;
                    bg.translation_x = 0;
                }
                continue;
            }

            const [boxStageX] = box.get_transformed_position();
            // Read pure unperturbed layout centers from Clutter allocation boxes
            // (transforms do NOT alter allocations -> zero feedback jitter!)
            let growLeft = 0, growRight = 0;
            for (const item of children) {
                this._touchedItems.add(item);

                const alloc = item.allocation;
                const w0 = Math.max(1, alloc.x2 - alloc.x1);

                const cx = boxStageX + (alloc.x1 + alloc.x2) * 0.5;
                const u = cx - px;
                const dist = Math.abs(u);

                const wave = dist < spread ? 0.5 * (1.0 + Math.cos(Math.PI * dist / spread)) : 0.0;
                const scale = 1.0 + env * gain * wave;

                // Continuous lateral displacement from exact integral of magnification field
                const shift = env * gain * 0.60 * this._waveIntegral(u, spread);
                item.translation_x = shift;
                const overhang = (scale - 1.0) * w0 * 0.5;
                if (item === children[0])
                    growLeft = Math.max(0, overhang - shift);
                if (item === children[children.length - 1])
                    growRight = Math.max(0, overhang + shift);

                if (item.has_style_class_name?.('dash-separator'))
                    continue;

                const appBtn = item.child;
                const baseIcon = appBtn?.icon;
                const iconTarget = baseIcon?._iconBin || baseIcon || appBtn;
                if (isAlive(iconTarget) && scale > 1.015) {
                    const app = appBtn?.app ?? appBtn?._delegate?.app;
                    const cloneState = this._magnifiedClone(iconTarget, app);
                    const clone = cloneState?.clone;
                    if (isAlive(clone)) {
                        liveCloneSources.add(iconTarget);
                        const [iconX, iconY] = iconTarget.get_transformed_position();
                        clone.set_size(iconTarget.width, iconTarget.height);
                        clone.set_position(iconX, iconY);
                        clone.set_scale(scale, scale);
                        clone.translation_y = -env * wave * liftMax;
                    }
                }

                // Keep hover tooltip floating cleanly above the magnified icon top
                if (isAlive(item.label) && item.label.visible) {
                    const iconLift = (scale - 1.0) * (w0 * 0.85 + liftMax) + 8 * uiScale;
                    item.label.translation_y = -Math.round(iconLift);
                }
            }

            // The glass widens with the icons, as on a Mac, so that the outer ones stay on it.
            const bg = dash._background;
            if (isAlive(bg) && bg.width > 0) {
                this._touchedBgs.add(bg);
                bg.set_pivot_point(0, 0);
                bg.translation_x = -growLeft;
                bg.scale_x = (bg.width + growLeft + growRight) / bg.width;
                this._unclip(container, box);
            }
        }

        for (const [source, clone] of this._magnifiedClones) {
            if (!liveCloneSources.has(source)) {
                this._releaseMagnifiedClone(source, clone);
                this._magnifiedClones.delete(source);
            }
        }

        if (this._envelope === 0.0 && !shouldMagnify) {
            this._destroyMagnifiedClones();
            this._reclip();
            this._timeline?.stop();
        }
    }

    /** Let the zoomed row reach past the dock's own box, unless it is long enough to scroll. */
    _unclip(container, box) {
        for (let actor = box; actor && actor !== container.get_parent(); actor = actor.get_parent()) {
            const parent = actor.get_parent();
            if (parent instanceof St.ScrollView && actor === box && box.get_preferred_width(-1)[1] > parent.width + 1)
                return;
            if (actor.has_clip) {
                actor.remove_clip(); // the dock's slider sets it again on its next layout
                this._reclipSliders.add(parent);
            }
            for (const property of ['clip_to_allocation', 'clip_to_view']) {
                if (actor[property] !== true)
                    continue;
                actor[property] = false;
                this._unclipped.push([actor, property]);
            }
        }
    }

    _reclip() {
        for (const [actor, property] of this._unclipped) {
            if (isAlive(actor))
                actor[property] = true;
        }
        this._unclipped = [];
        for (const slider of this._reclipSliders) {
            if (isAlive(slider))
                slider.queue_relayout();
        }
        this._reclipSliders.clear();
    }

    _resetAll() {
        this._reclip();
        for (const item of this._touchedItems) {
            if (!isAlive(item))
                continue;
            try {
                item.translation_x = 0;
                if (isAlive(item.label))
                    item.label.translation_y = 0;
            } catch (_) {}
        }
        this._touchedItems.clear();

        for (const bg of this._touchedBgs) {
            if (isAlive(bg)) {
                bg.scale_x = 1.0;
                bg.translation_x = 0;
            }
        }
        this._touchedBgs.clear();

        this._destroyMagnifiedClones();
        this._envelope = 0.0;
    }
}

/* ============================================================================
 * 3. Dock-Centered Window Zoom (Yellow Traffic-Light Button Minimize/Restore)
 * ============================================================================ */
const MacOSGenieDeformEffect = registerUniqueEffectClass('MacOSGenieDeformEffectV1',
class MacOSGenieDeformEffect extends Clutter.DeformEffect {
    _init(geometry) {
        super._init();
        this._geometry = geometry;
        this._progress = 0;
        // A single continuous mesh avoids the horizontal seams from stacked
        // clipped images while keeping the deformation cost bounded.
        this.set_n_tiles(12, 72);
    }

    setProgress(progress) {
        this._progress = clamp(progress, 0, 1);
        this.invalidate();
    }

    vfunc_deform_vertex(width, height, vertex) {
        const g = this._geometry;
        const p = this._progress;
        if (g.width <= 0 || g.height <= 0)
            return;
        const sLead = smooth01(clamp(p / 0.58, 0, 1));
        const sTrail = smooth01(clamp((p - 0.38) / 0.62, 0, 1));
        const bLead = lerp(g.height, g.bEnd, sLead);
        const bTrail = lerp(0, g.bEnd, sTrail);
        const b = lerp(bTrail, bLead, clamp(vertex.ty, 0, 1));
        const tau = clamp(b / Math.max(1, g.iconTop), 0, 1);
        const inv = 1 - tau;
        // Hold the window's body broad for longer, then gather it into the
        // Dock with a softer S-curve instead of a straight-sided squeeze.
        const curve = (3 * inv * inv * tau * 0.08 +
            3 * inv * tau * tau * 0.42 + tau * tau * tau) * sLead;
        const left = lerp(0, g.iconLeft, curve);
        const right = lerp(g.width, g.iconRight, curve);
        const x = lerp(left, right, clamp(vertex.tx, 0, 1));

        vertex.x = x * width / g.width;
        vertex.y = b * height / g.height;
    }

    vfunc_modify_paint_volume(volume) {
        const g = this._geometry;
        if (!g)
            return false;
        const minX = Math.min(0, g.iconLeft - 24);
        const maxX = Math.max(g.width, g.iconRight + 24);
        const minY = Math.min(0, g.iconTop - 24);
        const maxY = Math.max(g.height, g.bEnd + 64);
        volume.set_origin(new Graphene.Point3D({x: minX, y: minY, z: 0}));
        volume.set_width(Math.max(1, maxX - minX));
        volume.set_height(Math.max(1, maxY - minY));
        return true;
    }
});

class MacOSGenieWindowAnimator {
    constructor(dockMagnifier) {
        this._dockMagnifier = dockMagnifier;
        this._jobs = new Map();
        this._signals = [];
    }

    enable() {
        if (this._signals.length)
            return;
        const wm = global.window_manager;
        this._signals = [
            wm.connect("minimize", (_wm, actor) => this._onTransition(wm, actor, true)),
            wm.connect("unminimize", (_wm, actor) => this._onTransition(wm, actor, false)),
            wm.connect("map", (_wm, actor) => this._onMap(wm, actor)),
            wm.connect("kill-window-effects", (_wm, actor) => this._finish(actor)),
        ];
    }

    disable() {
        for (const actor of [...this._jobs.keys()])
            this._finish(actor);
        const wm = global.window_manager;
        for (const id of this._signals) {
            try { wm?.disconnect(id); } catch (_) {}
        }
        this._signals = [];
    }

    _onTransition(shellwm, actor, minimize) {
        const meta = actor?.meta_window;
        const state = minimize ? Main.wm._minimizing : Main.wm._unminimizing;
        if (!meta || !state.has(actor) || (minimize && !meta.can_minimize()))
            return;

        // SPEC A4: Reduce Motion -> fade instead of genie deform
        if (!St.Settings.get().enable_animations ||
            (St.ReducedMotion !== undefined && St.Settings.get().reducedMotion === St.ReducedMotion.REDUCE)) {
            state.delete(actor);
            actor.remove_all_transitions();
            if (!St.Settings.get().enable_animations) {
                shellwm[minimize ? "completed_minimize" : "completed_unminimize"](actor);
                return;
            }
            if (!minimize) {
                actor.opacity = 0;
                actor.show();
            }
            actor.ease({
                opacity: minimize ? 0 : 255,
                duration: 180,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                onStopped: () => {
                    if (isAlive(actor)) actor.opacity = 255;
                    try { shellwm[minimize ? "completed_minimize" : "completed_unminimize"](actor); } catch (_) {}
                },
            });
            return;
        }

        this._finish(actor);
        state.delete(actor);
        actor.remove_all_transitions();
        actor.set_scale(1, 1);
        actor.set_pivot_point(0, 0);
        actor.opacity = 255;

        if (!minimize) {
            const rect = meta.get_buffer_rect();
            actor.set_position(rect.x, rect.y);
            actor.show();
        }

        // Match the macOS/Genie lifecycle: minimize animates one captured
        // frame; restore uses live Clutter clones so its contents can repaint.
        let content = null;
        if (minimize) {
            try { content = actor.paint_to_content(null); } catch (_) {}
        }

        const [winX, winY] = actor.get_transformed_position();
        const winRect = {x: winX, y: winY, width: actor.width, height: actor.height};
        const monitor = Main.layoutManager.monitors[meta.get_monitor()] ??
            Main.layoutManager.primaryMonitor;
        if (!monitor) {
            if (minimize)
                shellwm.completed_minimize(actor);
            else
                shellwm.completed_unminimize(actor);
            return;
        }
        const dock = this._resolveDockTarget(meta, monitor);
        if (![dock.x, dock.y, dock.w, dock.h, winX, winY].every(Number.isFinite)) {
            if (minimize)
                shellwm.completed_minimize(actor);
            else
                shellwm.completed_unminimize(actor);
            return;
        }

        const iconLeft = dock.x - dock.w * 0.5 - winX;
        const iconRight = iconLeft + dock.w;
        const iconTop = dock.y - dock.h * 0.5 - winY;
        const bEnd = iconTop + 0.55 * dock.h;
        const container = new Clutter.Actor({
            name: "macos-genie-deform",
            x: winX, y: winY, width: winRect.width, height: winRect.height,
            clip_to_allocation: false,
            reactive: false,
        });
        if (content)
            container.set_content(content);
        Main.uiGroup.add_child(container);

        if (!content) {
            const clone = new Clutter.Clone({source: actor,
                width: winRect.width, height: winRect.height});
            container.add_child(clone);
        }

        // macOS dock suction icon: show the app's icon at the bottom dock target so the
        // genie funnel visibly sucks into (or emerges from) the icon even when the dock is hidden.
        let targetIcon = null;
        try {
            const app = Shell.WindowTracker.get_default().get_window_app(meta);
            const iconSize = Math.max(32, Math.round(dock.h));
            const iconActor = app?.create_icon_texture?.(iconSize);
            if (isAlive(iconActor)) {
                iconActor.reactive = false;
                iconActor.set_pivot_point(0.5, 0.5);
                iconActor.set_size(iconSize, iconSize);
                iconActor.set_position(Math.round(dock.x - iconSize * 0.5), Math.round(dock.y - iconSize * 0.5));
                iconActor.opacity = 0;
                iconActor.set_scale(0.72, 0.72);
                Main.uiGroup.add_child(iconActor);
                iconActor.ease({
                    opacity: 255,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    duration: 120,
                    mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                });
                targetIcon = iconActor;
            }
        } catch (_) {}

        const effect = new MacOSGenieDeformEffect({
            width: winRect.width, height: winRect.height,
            iconLeft, iconRight, iconTop, bEnd,
        });
        container.add_effect(effect);

        const completeAtEnd = minimize && !content;
        const job = {container, targetIcon, actor, effect, minimize, completeAtEnd, shellwm,
            done: false, timeline: null, watchdog: 0};
        this._jobs.set(actor, job);
        if (!content)
            actor.set_scale(1e-5, 1e-5);
        if (!completeAtEnd)
            shellwm[minimize ? "completed_minimize" : "completed_unminimize"](actor);

        const layout = p => {
            effect.setProgress(p);
            // Fade only the final 8% as the last sliver is absorbed by the icon.
            const tailFade = 0.08;
            const fadeStart = 1 - tailFade;
            const opacity = p <= fadeStart ? 1 : 1 - (p - fadeStart) / tailFade;
            container.opacity = Math.round(255 * clamp(opacity, 0, 1));
            if (isAlive(targetIcon)) {
                // Subtle macOS icon suction pulse as the window enters/leaves the dock icon
                const pulse = 1.0 + 0.16 * Math.sin(Math.PI * clamp((p - 0.55) / 0.45, 0, 1));
                targetIcon.set_scale(pulse, pulse);
            }
        };

        const duration = minimize ? DOCK_ZOOM_MINIMIZE_MS : DOCK_ZOOM_RESTORE_MS;
        job.timeline = new Clutter.Timeline({actor: container, duration,
            progress_mode: Clutter.AnimationMode.LINEAR});
        layout(minimize ? 0 : 1);
        job.timeline.connect("new-frame", timeline => {
            const t = timeline.get_progress();
            const eased = 1 - Math.pow(1 - t, 3);
            layout(minimize ? eased : 1 - eased);
        });
        job.timeline.connect("completed", () => this._finish(actor));
        job.watchdog = GLib.timeout_add(GLib.PRIORITY_DEFAULT, duration + 500, () => {
            job.watchdog = 0;
            this._finish(actor);
            return GLib.SOURCE_REMOVE;
        });
        job.timeline.start();
    }

    _finish(actor) {
        const job = this._jobs.get(actor);
        if (!job || job.done)
            return;
        job.done = true;
        this._jobs.delete(actor);
        try { job.timeline?.stop(); } catch (_) {}
        if (job.watchdog)
            GLib.source_remove(job.watchdog);
        if (isAlive(actor)) {
            actor.set_scale(1, 1);
            actor.set_pivot_point(0, 0);
            actor.translation_x = 0;
            actor.translation_y = 0;
            actor.opacity = 255;
        }
        if (job.completeAtEnd && isAlive(actor)) {
            try { job.shellwm.completed_minimize(actor); } catch (_) {}
        }
        if (isAlive(job.container))
            job.container.destroy();
        if (isAlive(job.targetIcon)) {
            const ti = job.targetIcon;
            ti.ease({
                opacity: 0,
                scale_x: 0.75,
                scale_y: 0.75,
                duration: 140,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                onComplete: () => { if (isAlive(ti)) ti.destroy(); },
            });
        }
    }


    _onMap(shellwm, actor) {
        // SPEC A2 & A4: Mở cửa sổ phóng từ icon dock (~320 ms, ease-out); Reduce Motion -> fade
        const meta = actor?.meta_window;
        if (!meta || meta.get_window_type() !== Meta.WindowType.NORMAL || !Main.wm._mapping?.has(actor))
            return;
        const st = St.Settings.get();
        if (!st.enable_animations)
            return;
        const reduce = (St.ReducedMotion !== undefined && st.reducedMotion === St.ReducedMotion.REDUCE);
        const monitor = Main.layoutManager.monitors[meta.get_monitor()] ?? Main.layoutManager.primaryMonitor;
        if (!monitor)
            return;
        const dock = this._resolveDockTarget(meta, monitor);
        const rect = meta.get_frame_rect();
        if (!Number.isFinite(dock.x) || rect.width < 40 || rect.height < 40)
            return;

        Main.wm._mapping.delete(actor);
        actor.remove_all_transitions();
        actor.set_pivot_point(0.5, 0.5);
        actor.opacity = 0;
        if (!reduce) {
            const cx = rect.x + rect.width * 0.5;
            const cy = rect.y + rect.height * 0.5;
            actor.translation_x = dock.x - cx;
            actor.translation_y = dock.y - cy;
            actor.scale_x = Math.min(0.25, Math.max(0.08, dock.w / rect.width));
            actor.scale_y = Math.min(0.25, Math.max(0.08, dock.h / rect.height));
        } else {
            actor.scale_x = 1;
            actor.scale_y = 1;
            actor.translation_x = 0;
            actor.translation_y = 0;
        }
        actor.show();
        actor.ease({
            opacity: 255,
            scale_x: 1,
            scale_y: 1,
            translation_x: 0,
            translation_y: 0,
            duration: reduce ? 120 : 200,
            mode: Clutter.AnimationMode.EASE_OUT_EXPO,
            onStopped: () => {
                if (isAlive(actor)) {
                    actor.opacity = 255;
                    actor.set_pivot_point(0, 0);
                    actor.scale_x = 1;
                    actor.scale_y = 1;
                    actor.translation_x = 0;
                    actor.translation_y = 0;
                }
                try { shellwm.completed_map(actor); } catch (_) {}
            },
        });
    }

    _resolveDockTarget(meta, monitor) {
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor || 1;
        const dockCenterY = monitor.y + monitor.height - 32 * scale;
        const fallback = {x: monitor.x + monitor.width * 0.5,
            y: dockCenterY, w: 44 * scale, h: 44 * scale};
        for (const container of this._dockMagnifier.findContainers()) {
            const box = container?.dash?._box;
            if (!isAlive(box))
                continue;
            for (const item of box.get_children()) {
                if (!isAlive(item) || !item.visible)
                    continue;
                const button = item.child;
                const app = button?.app ?? button?._delegate?.app;
                if (!app?.get_windows?.()?.includes(meta))
                    continue;
                const icon = button?.icon?._iconBin || button?.icon || button;
                const [x, y] = icon.get_transformed_position();
                const [w, h] = icon.get_transformed_size();
                // Keep exact horizontal icon position, and clamp Y to the bottom dock strip
                // so autohide-hidden docks never pull the genie target off-screen or mid-screen.
                const cx = (Number.isFinite(x) && w > 0 && x >= monitor.x && x <= monitor.x + monitor.width)
                    ? x + w * 0.5 : fallback.x;
                const rawCy = Number.isFinite(y) && h > 0 ? y + h * 0.5 : dockCenterY;
                const minY = monitor.y + monitor.height - 64 * scale;
                const maxY = monitor.y + monitor.height - 22 * scale;
                const cy = clamp(rawCy, minY, maxY);
                return {x: cx, y: cy,
                    w: Math.max(36 * scale, w || 44 * scale),
                    h: Math.max(36 * scale, h || 44 * scale)};
            }
        }
        return fallback;
    }
}
/* ============================================================================
 * 4. Unified Desktop Coordinator (Corners + Dock + Genie + Maximize + Overlays)
 * ============================================================================ */
/* ============================================================================
 * Top bar: battery colours, power saver on unplug, green tray icons
 * ============================================================================ */
const PANEL_URANIUM = '#8cff2e';
const PANEL_YELLOW = '#ffd60a';
const PANEL_RED = '#ff453a';

class TyphonPanel {
    enable() {
        this._sigs = [];
        const proxy = (path, iface) => Gio.DBusProxy.new_for_bus_sync(Gio.BusType.SYSTEM,
            Gio.DBusProxyFlags.NONE, null, 'org.freedesktop.UPower', path, iface, null);
        this._upower = proxy('/org/freedesktop/UPower', 'org.freedesktop.UPower');
        this._battery = proxy('/org/freedesktop/UPower/devices/DisplayDevice',
            'org.freedesktop.UPower.Device');
        for (const obj of [this._upower, this._battery])
            this._sigs.push([obj, obj.connect('g-properties-changed', () => this._update())]);
        this._brandTopBar();
        this._later();
    }

    // macOS-style logo at the top left: shows Typhon's dragon and opens nothing.
    // Also hides the app grid's page dots above the dock.
    _brandTopBar() {
        const logo = Main.panel.statusArea.activities;
        if (logo) {
            // Next to this file, wherever the extension is installed (system or user dir); the query
            // string extension.js adds to bust the module cache is not part of the path.
            const file = GLib.build_filenamev([
                GLib.path_get_dirname(GLib.filename_from_uri(import.meta.url.split('?')[0])[0]),
                'typhon-topbar.png']);
            // Centred in its button (a background image otherwise sits at the top left, above the bar's
            // centre line once the bar is lowered), 20px like macOS's Apple menu.
            logo.set_style(`background-image: url("${file}"); background-size: 20px 20px; ` +
                'background-position: center; background-repeat: no-repeat; min-width: 36px; padding: 0 6px;');
            logo.reactive = false;
            logo.can_focus = false;
            // The workspace dots GNOME draws in this button would sit over the logo.
            for (const child of logo.get_children())
                child.opacity = 0;
        }
        const dots = Main.overview._overview?.controls?._appDisplay?._pageIndicators;
        if (dots)
            dots.opacity = 0;
    }

    _restoreTopBar() {
        const logo = Main.panel.statusArea.activities;
        if (logo) {
            logo.set_style(null);
            logo.reactive = true;
            logo.can_focus = true;
            for (const child of logo.get_children())
                child.opacity = 255;
        }
        const dots = Main.overview._overview?.controls?._appDisplay?._pageIndicators;
        if (dots)
            dots.opacity = 255;
    }

    // Quick Settings and tray icons are built after the extension starts.
    _later() {
        if (this._timer)
            return;
        this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 2, () => {
            this._timer = 0;
            this._update();
            return GLib.SOURCE_REMOVE;
        });
    }

    _update() {
        const onBattery = this._upower.get_cached_property('OnBattery')?.unpack();
        const percent = this._battery.get_cached_property('Percentage')?.unpack();
        if (onBattery === undefined || percent === undefined)
            return;

        const colour = !onBattery ? PANEL_URANIUM : percent < 20 ? PANEL_RED : PANEL_YELLOW;
        const system = Main.panel.statusArea.quickSettings?._system;
        if (!system) {
            this._later();
            return;
        }
        for (const actor of [system._indicator, system._percentageLabel])
            actor?.set_style(`color: ${colour};`);
    }

    disable() {
        this._restoreTopBar();
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
        for (const [obj, id] of this._sigs)
            obj.disconnect(id);
        this._sigs = [];
        const system = Main.panel.statusArea.quickSettings?._system;
        for (const actor of [system?._indicator, system?._percentageLabel])
            actor?.set_style(null);
        this._upower = this._battery = null;
    }
}

/* Apps that draw their own buttons (Electron/Flutter): cover with Chrome's exact 18px PNG
 * traffic lights, 24px center-to-center, per-button hover only (never all 3 at once).
 * Rounded top corners on overlays preserve the window's 16px rounded corners. */
const DRAWN_BUTTONS = {
    'com.anthropic.claude': {x: 0, y: 0, w: 114, h: 43, bg: '#242424', radiusTL: 16},
    'antigravity': {x: 0, y: 0, w: 92, h: 38, bg: '#19191c', radiusTL: 16, rx: 106, ry: 0, rw: 106, rh: 42, rbg: '#19191c', radiusTR: 16},
    'snap-store': {x: 6, y: 7, w: 88, h: 30, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
    'firmware-updater': {x: 6, y: 7, w: 88, h: 30, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
    'desktop-security-center': {x: 6, y: 7, w: 88, h: 30, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
    'security_center': {x: 6, y: 7, w: 88, h: 30, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
};
const CHROME_ASSET_DIR = `${GLib.get_home_dir()}/.config/gtk-4.0/windows-assets`;
const chromeAssetIcon = (file, fallbackColour, fallbackSvg) => {
    const f = Gio.File.new_for_path(`${CHROME_ASSET_DIR}/${file}`);
    if (f.query_exists(null))
        return new Gio.FileIcon({file: f});
    return new Gio.BytesIcon({bytes: new GLib.Bytes(new TextEncoder().encode(
        "<svg xmlns='http://www.w3.org/2000/svg' width='18' height='18' viewBox='0 0 18 18'>" +
        `<circle cx='9' cy='9' r='9' fill='${fallbackColour}'/>${fallbackSvg}</svg>`))});
};
const LIGHTS = [
    ['close', '#ff5f57', '#4d0000', 'M5.5 5.5 12.5 12.5 M12.5 5.5 5.5 12.5', 'close'],
    ['minimize', '#febc2e', '#5a3a00', 'M5 9 H13', 'minimize'],
    ['maximize', '#28c840', '#064d12', 'M6 5.5 H12.5 V12 Z M12 12.5 H5.5 V6 Z', 'maximize'],
];

function buildDrawnButtons(w, spec, onVisualChange) {
    // St CSS only supports 4-value `border-radius: tl tr br bl`, NOT `border-top-left-radius`!
    const tlRad = spec.radiusTL ? ` border-radius: ${spec.radiusTL}px 0 0 0;` : '';
    const bar = new St.BoxLayout({
        style: `background-color: ${spec.bg};${tlRad} padding: 0 0 0 ${Math.max(0, 12 - spec.x)}px; spacing: 6px;`,
        reactive: true,
        width: spec.w,
        height: spec.h,
    });
    const trRad = spec.radiusTR ? ` border-radius: 0 ${spec.radiusTR}px 0 0;` : ' border-radius: 0 16px 0 0;';
    const rightMask = spec.rw ? new St.Widget({
        style: `background-color: ${spec.rbg ?? spec.bg};${trRad}`,
        reactive: true,
        width: spec.rw,
        height: spec.rh,
    }) : null;
    const buttons = [];
    const refresh = () => {
        let changed = false;
        for (const b of buttons) {
            // Exact Chrome per-button hover: symbol shows ONLY on the single hovered button
            const icon = b.pressed && b.widget.hover
                ? b.active
                : b.widget.hover
                    ? b.hovered
                    : b.plain;
            if (b.widget.child.gicon !== icon) {
                b.widget.child.gicon = icon;
                changed = true;
            }
        }
        if (changed)
            onVisualChange?.();
    };
    const actions = {
        close: () => w.delete(global.get_current_time()),
        minimize: () => w.minimize(),
        maximize: () => {
            if (w.maximized_horizontally && w.maximized_vertically) {
                try { w.unmaximize(); } catch (_) { w.unmaximize(Meta.MaximizeFlags.BOTH); }
            } else {
                try { w.maximize(); } catch (_) { w.maximize(Meta.MaximizeFlags.BOTH); }
            }
        },
    };
    for (const [role, colour, ink, path, assetBase] of LIGHTS) {
        const widget = new St.Button({reactive: true, track_hover: true, can_focus: false,
            y_align: Clutter.ActorAlign.CENTER, style: 'width: 18px; height: 18px;',
            child: new St.Icon({icon_size: 18})});
        const entry = {
            widget,
            pressed: false,
            plain: chromeAssetIcon(`titlebutton-${assetBase}-dark@2.png`, colour, ''),
            hovered: chromeAssetIcon(`titlebutton-${assetBase}-hover-dark@2.png`, colour,
                `<path d='${path}' stroke='${ink}' stroke-width='1.6' stroke-linecap='round' fill='${ink}'/>`),
            active: chromeAssetIcon(`titlebutton-${assetBase}-active-dark@2.png`, colour,
                `<path d='${path}' stroke='${ink}' stroke-width='1.6' stroke-linecap='round' fill='${ink}'/>`),
        };
        widget.connect('clicked', actions[role]);
        widget.connect('notify::hover', () => {
            if (!widget.hover)
                entry.pressed = false;
            refresh();
        });
        widget.connect('button-press-event', () => {
            entry.pressed = true;
            refresh();
            return Clutter.EVENT_PROPAGATE;
        });
        widget.connect('button-release-event', () => {
            entry.pressed = false;
            refresh();
            return Clutter.EVENT_PROPAGATE;
        });
        bar.add_child(widget);
        buttons.push(entry);
    }
    refresh();
    return {leftBar: bar, rightMask, profile: 'drawn', spec, refreshBtns: refresh};
}

export class MacOSWindowUnifier {
    constructor() {
        this._tracked = new Map();
        this._overlays = new Map();
        this._sigs = [];
        this._prevSlowDown = 1.0;
        this._dockMagnifier = new MacOSDockMagnifier();
        this._windowAnimator = new MacOSGenieWindowAnimator(this._dockMagnifier);
    }

    enable() {
        const stSettings = St.Settings.get();
        this._prevSlowDown = stSettings.slow_down_factor || 1.0;
        stSettings.slow_down_factor = ANIMATION_SPEED_FACTOR;

        this._dockMagnifier.enable();
        this._windowAnimator.enable();
        try {
            this._panel = new TyphonPanel();
            this._panel.enable();
        } catch (e) {
            console.error(`Typhon panel: ${e.message}`);
        }

        this._sigs.push(
            [global.stage, global.stage.connect('before-paint', (_, view) => { paintedView = view; })],
            [global.stage, global.stage.connect('after-paint', () => { paintedView = null; })],
            [global.display, global.display.connect('window-created', (_d, w) => this._track(w))],
            [global.window_manager, global.window_manager.connect('map', (_wm, actor) => {
                if (actor?.meta_window)
                    this._track(actor.meta_window);
            })],
            [global.display, global.display.connect('notify::focus-window', () => this._syncOverlays())],
            [global.display, global.display.connect('restacked', () => this._syncOverlays())],
            [Main.overview, Main.overview.connect('showing', () => this._syncOverlays())],
            [Main.overview, Main.overview.connect('hidden', () => this._syncOverlays())],
            [global.workspace_manager, global.workspace_manager.connect('active-workspace-changed', () => this._syncOverlays())]
        );
        for (const actor of global.get_window_actors()) {
            if (actor.meta_window)
                this._track(actor.meta_window);
        }
    }

    _isMaxOrFull(w) {
        if (!w)
            return false;
        if (w.fullscreen)
            return true;
        if (w.get_maximized && w.get_maximized() !== 0)
            return true;
        return Boolean(w.maximized_horizontally && w.maximized_vertically);
    }

    _shouldRoundState(w) {
        // Maximized and tiled windows keep all 4 rounded corners; only fullscreen is square.
        if (!w || w.fullscreen)
            return false;
        const type = w.get_window_type();
        return type === Meta.WindowType.NORMAL ||
               type === Meta.WindowType.DIALOG ||
               type === Meta.WindowType.MODAL_DIALOG ||
               type === Meta.WindowType.UTILITY;
    }

    _overlayProfile(_w) {
        // Unified 12px macOS Traffic Lights & masks are now handled universally by typhon-window-controls@typhon.os
        // across ALL apps (GTK3, GTK4/Libadwaita, Qt, Electron, Chrome, and custom-drawn titlebar apps).
        return null;
    }

    _track(w) {
        if (!w || this._tracked.has(w))
            return;
        const type = w.get_window_type();
        if (type !== Meta.WindowType.NORMAL &&
            type !== Meta.WindowType.DIALOG &&
            type !== Meta.WindowType.MODAL_DIALOG &&
            type !== Meta.WindowType.UTILITY)
            return;

        const actor = w.get_compositor_private();
        if (!isAlive(actor))
            return;

        const effect = new MacOSCornerEffect(w);
        effect.setCornerEnabled(this._shouldRoundState(w));
        actor.add_effect_with_name('macos-unified-corners', effect);

        const state = {
            actor,
            effect,
            wsigs: [],
            wasMax: this._isMaxOrFull(w),
            lastRect: w.get_frame_rect(),
        };

        const update = () => {
            if (!isAlive(actor))
                return;
            const nowMax = this._isMaxOrFull(w);
            const newRect = w.get_frame_rect();

            // Smooth Maximize / Unmaximize zoom (green '+' button & double-click titlebar)
            if (nowMax !== state.wasMax &&
                St.Settings.get().enable_animations &&
                !(St.ReducedMotion !== undefined && St.Settings.get().reducedMotion === St.ReducedMotion.REDUCE) &&
                type === Meta.WindowType.NORMAL &&
                !w.minimized &&
                actor.mapped &&
                !Main.wm._resizing?.has(actor) &&
                !Main.wm._resizePending?.has(actor) &&
                state.lastRect.width > 40 && state.lastRect.height > 40 &&
                newRect.width > 40 && newRect.height > 40 &&
                (Math.abs(newRect.width - state.lastRect.width) > 20 ||
                 Math.abs(newRect.height - state.lastRect.height) > 20)) {
                const prev = state.lastRect;
                const slow = St.Settings.get().slow_down_factor || 1.0;
                const duration = Math.max(180, Math.round(MAXIMIZE_ZOOM_REAL_MS / slow));

                actor.remove_transition('translation-x');
                actor.remove_transition('translation-y');
                actor.remove_transition('scale-x');
                actor.remove_transition('scale-y');
                actor.set_pivot_point(0, 0);
                actor.translation_x = prev.x - newRect.x;
                actor.translation_y = prev.y - newRect.y;
                actor.scale_x = prev.width / newRect.width;
                actor.scale_y = prev.height / newRect.height;

                actor.ease({
                    translation_x: 0,
                    translation_y: 0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    duration,
                    mode: Clutter.AnimationMode.EASE_OUT_EXPO,
                });
            }

            state.wasMax = nowMax;
            if (newRect.width > 40 && newRect.height > 40)
                state.lastRect = newRect;

            effect.setCornerEnabled(this._shouldRoundState(w));
            effect.invalidateCache();
            this._ensureOverlayIfNeeded(w);
            this._syncOverlay(w);
            actor.queue_redraw();
        };

        state.wsigs = [
            w.connect('size-changed', update),
            w.connect('position-changed', () => {
                if (!this._isMaxOrFull(w)) {
                    const r = w.get_frame_rect();
                    if (r.width > 40 && r.height > 40)
                        state.lastRect = r;
                }
                this._syncOverlay(w);
            }),
            w.connect('notify::maximized-horizontally', update),
            w.connect('notify::maximized-vertically', update),
            w.connect('notify::fullscreen', update),
            w.connect('notify::minimized', () => this._syncOverlay(w)),
            w.connect('workspace-changed', () => this._syncOverlay(w)),
            w.connect('notify::wm-class', update),
            w.connect('unmanaging', () => this._untrack(w)),
        ];
        this._tracked.set(w, state);
        this._ensureOverlayIfNeeded(w);
        this._syncOverlay(w);
    }

    _ensureOverlayIfNeeded(w) {
        const profile = this._overlayProfile(w);
        if (this._overlays.has(w) || !profile)
            return;

        if (w.get_window_type() !== Meta.WindowType.NORMAL)
            return;
        const state = this._tracked.get(w);
        const actor = state?.actor;
        if (!isAlive(actor))
            return;
        const spec = DRAWN_BUTTONS[(w.get_wm_class() || '').toLowerCase()] ??
            DRAWN_BUTTONS[(w.get_gtk_application_id?.() || '').toLowerCase()] ??
            DRAWN_BUTTONS['snap-store'];
        const ov = buildDrawnButtons(w, spec, () => {
            state.effect?.invalidateCache();
            if (isAlive(actor))
                actor.queue_redraw();
        });
        // Attach directly to the Meta.WindowActor so traffic lights appear inside
        // GNOME Overview (Clutter.Clone), Genie minimize, maximize zoom, and corner clipping!
        actor.add_child(ov.leftBar);
        if (ov.rightMask)
            actor.add_child(ov.rightMask);
        this._overlays.set(w, ov);
    }

    _syncOverlays() {
        for (const w of this._overlays.keys())
            this._syncOverlay(w);
    }

    _syncOverlay(w) {
        const ov = this._overlays.get(w);
        if (!ov || !isAlive(ov.leftBar) || (ov.rightMask && !isAlive(ov.rightMask)))
            return;
        const state = this._tracked.get(w);
        const actor = state?.actor;
        if (!isAlive(actor))
            return;
        // Keep visible in Overview so Overview previews show the 3 traffic lights too!
        const vis = Boolean(!w.fullscreen);
        ov.leftBar.visible = vis;
        if (ov.rightMask)
            ov.rightMask.visible = vis;
        if (!vis)
            return;
        if (ov.rightMask && ov.rightMask.get_parent() === actor && actor.get_last_child() !== ov.rightMask && ov.rightMask.get_next_sibling() !== ov.leftBar)
            actor.set_child_above_sibling(ov.rightMask, null);
        if (ov.leftBar.get_parent() === actor && actor.get_last_child() !== ov.leftBar)
            actor.set_child_above_sibling(ov.leftBar, null);
        const frame = w.get_frame_rect();
        const buf = w.get_buffer_rect();
        const ox = frame.x - buf.x;
        const oy = frame.y - buf.y;
        const lx = Math.round(ox + ov.spec.x);
        const ly = Math.round(oy + ov.spec.y);
        ov.leftBar.set_position(lx, ly);
        if (!actor.mapped || !ov.leftBar.has_allocation?.()) {
            const lbox = new Clutter.ActorBox({x1: lx, y1: ly, x2: lx + ov.spec.w, y2: ly + ov.spec.h});
            try { ov.leftBar.allocate(lbox); } catch (_) {}
        }
        if (ov.rightMask && ov.spec.rx) {
            const rx = Math.round(ox + frame.width - ov.spec.rx);
            const ry = Math.round(oy + ov.spec.ry);
            ov.rightMask.set_position(rx, ry);
            if (!actor.mapped || !ov.rightMask.has_allocation?.()) {
                const rbox = new Clutter.ActorBox({x1: rx, y1: ry, x2: rx + ov.spec.rw, y2: ry + ov.spec.rh});
                try { ov.rightMask.allocate(rbox); } catch (_) {}
            }
        }
        ov.refreshBtns();
        if (actor.mapped) {
            ov.leftBar.queue_relayout();
            if (ov.rightMask)
                ov.rightMask.queue_relayout();
        }
        state.effect?.invalidateCache();
        actor.queue_redraw();
    }

    _untrack(w) {
        const item = this._tracked.get(w);
        if (item) {
            if (isAlive(w)) {
                for (const id of item.wsigs) {
                    try { w.disconnect(id); } catch (_) {}
                }
            }
            if (isAlive(item.actor)) {
                try { item.actor.remove_effect_by_name('macos-unified-corners'); } catch (_) {}
            }
            this._tracked.delete(w);
        }
        const ov = this._overlays.get(w);
        if (ov) {
            if (isAlive(ov.leftBar))
                ov.leftBar.destroy();
            if (ov.rightMask && isAlive(ov.rightMask))
                ov.rightMask.destroy();
            this._overlays.delete(w);
        }
    }

    disable() {
        try {
            this._panel?.disable();
        } catch (e) {
            console.error(`Typhon panel: ${e.message}`);
        }
        this._windowAnimator.disable();
        this._dockMagnifier.disable();
        St.Settings.get().slow_down_factor = this._prevSlowDown || 1.0;
        for (const w of [...this._tracked.keys()])
            this._untrack(w);
        for (const [obj, id] of this._sigs) {
            if (isAlive(obj)) {
                try { obj.disconnect(id); } catch (_) {}
            }
        }
        this._sigs = [];
        paintedView = null;
    }
}
