// Typhon Window Controls: Pixel-accurate macOS Traffic Lights, Green-Button Frosted-Glass Tiling Popover,
// and macOS Fullscreen Top-Bar + Dynamic Island Slide-Down Reveal.
//
// Specifications:
// - Dimensions (macOS standard 28px titlebar): 12px diameter, 20px centre pitch (8px gap),
//   first dot left edge 13px from the frame (centre x=19), dot centre 14px below the frame top.
// - Active colors: #FF5F57 / #FEBC2E / #28C840 with 0.5px inner hairline #E2463F / #E1A116 / #1AAB29.
// - Inactive/unfocused window: solid macOS grey (#DDDDDD light, #4D4D52 dark), no coloured edge.
// - Pressed feedback: ~20% darker fill (#CC4C46, #CB9625, #20A033) and darker glyph.
// - Glyphs 1px, ink #4C0102 / #5A3A00 / #0B4D0D; green = two solid opposite triangles,
//   Option/Alt held while hovering = "+" and Alt-click zooms (maximize / restore).
// - State-aware group hover symbols:
//   * Windowed mode: hovering any button shows ALL 3 symbols simultaneously (× on red, − on yellow, outward diagonal arrows on green).
//   * Fullscreen mode: yellow button is disabled/grayed-out (#4D4D52, unclickable, shows NO symbol);
//     hovering the button group displays BOTH active symbols simultaneously (red × and green inward diagonal arrows).
// - Green-Button Window Tiling Popover (macOS Sequoia/Sonoma frosted glass):
//   * When Tiling Shell is active the popover shows its REAL layouts (layouts-json): grey rounded tiles,
//     hover lights a tile, click tiles the window via Tiling Shell's own TilingManager.onTileFromWindowMenu
//     (window title underneath). Otherwise (fallback) the built-in picture popover below is used.
//   * Hover-holding (>= 700ms) or press-holding (>= 500ms) the green button opens a compact frosted-glass
//     popover of PICTURE thumbnails (cairo-drawn, no text list): full screen, fill, center, left/right/top/bottom
//     halves, four quarters, plus a grid icon for the TilingShell layout editor when that extension is enabled.
//     One short caption names the hovered thumbnail. Escape / click outside closes it.
// - Per-app placement table (PLACEMENT) incl. Chrome/Chromium; the dot container is non-reactive and
//   exactly 52x12, only the dots take clicks.
// - Fullscreen Top Bar & Dynamic Island behavior:
//   * Desktop/windowed: Top bar, Dynamic Island, and all indicators fully visible.
//   * Fullscreen: App covers 100% of screen; entire top bar + Dynamic Island + status items hidden off-screen.
//   * Hovering cursor at top edge smoothly slides both top bar and Dynamic Island down; moving away slides both out of sight.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const WM_SCHEMA = 'org.gnome.desktop.wm.preferences';
const UNIFIER_UUID = 'typhon-user-theme@typhon.os';
const ISLAND_UUIDS = ['sharebyhand@typhon.os', 'dynamic-island@typhon.os', 'isle@zickrian.github.io'];

// GTK keeps its three buttons (made invisible, 12px, 8px apart by the TYPHON-PLACEHOLDER block in
// ~/.config/gtk-{3,4}.0/gtk.css): it then leaves their room in the window's first title bar only, so a
// headerbar's own start buttons (Terminal's "new tab") move right instead of sitting under the dots.
const HIDE_BUTTONS_LAYOUT = 'close,minimize,maximize:';
const DEFAULT_LAYOUT = 'close,minimize,maximize:';

const DOT = 12;               // exact 12px diameter
const GAP = 8;                // exact 8px spacing between dots
const LEFT = 13;              // macOS: first dot's left edge 13px from the frame (centre x = 19)
const GTK_HEADERBAR_H = 46;  // libadwaita / GTK headerbar height: the dots are centred on it
const GTK_TOP = Math.round((GTK_HEADERBAR_H - 12) / 2);
const TOP = 8;                // macOS: dot centre 14px below the frame top (top edge = 14 - 6)
const GROUP_W = 3 * DOT + 2 * GAP;  // 52px: the box is exactly the dots, nothing more
const GROUP_HOVER_GRACE_MS = 140;   // keep glyphs while the pointer crosses the 8px gaps
const PRESS_HOLD_MS = 400;    // press-and-hold threshold on green button (macOS)
const HOVER_HOLD_MS = 400;    // hover-hold threshold on green button (macOS)
const ALT_POLL_MS = 80;       // while the group is hovered: watch Option/Alt for the "+" glyph
// Typhon: the top bar stays down over fullscreen windows too (no auto-hide); the traffic
// lights then sit right under it. Set false for the macOS slide-away bar.
const FULLSCREEN_BAR_ALWAYS = false;
// The green button maximizes (bar, title bar and dots stay) instead of real fullscreen.
const GREEN_MAXIMIZES = true;
const REVEAL_STRIP_PX = 3;    // top-edge hover detection strip height in fullscreen
const SLIDE_MS = 220;         // smooth slide duration (ease-out)
const HIDE_DELAY_MS = 200;    // debounce before sliding back up once the pointer left
const REVEAL_BAR_ON_HOVER = false; // over a full-screen app the bar stays up; only the island comes down (for an alert)
const REVEAL_DWELL_MS = 150;  // pointer must rest at y <= 2px this long before revealing
const POINTER_POLL_MS = 100;  // while revealed: poll the pointer (crossing events are not reliable)
const TOP_CHROME_MARGIN = 6;  // px of slack around the bar / island before counting as "left"

// Unfocused / disabled dot: solid macOS neutral grey, no coloured edge.
// Light appearance #DDDDDD (faint neutral hairline), dark appearance #4D4D52.
const UNFOCUSED = {
    light: {fill: ['#DDDDDD', 1], edge: ['#000000', 0.10]},
    dark: {fill: ['#4D4D52', 1], edge: ['#000000', 0.18]},
};
const EDGE_W = 0.5;           // macOS 0.5px darker hairline, drawn INSIDE the 12px circle

// Colours are drawn with cairo (not CSS): a CSS border on a 12px St.Button made each
// dot 14px inside a fixed 52px box, so the three dots squeezed and overlapped.
const LIGHTS = {
    close: {
        colour: '#FF5F57',
        pressed: '#CC4C46',   // ~20% darker
        border: '#E2463F',
        inkPressed: '#2E0001',
        ink: '#4C0102',
        kind: 'close',
    },
    minimize: {
        colour: '#FEBC2E',
        pressed: '#CB9625',
        border: '#E1A116',
        inkPressed: '#362300',
        ink: '#5A3A00',
        kind: 'minimize',
    },
    maximize: {
        colour: '#28C840',
        pressed: '#20A033',
        border: '#1AAB29',
        inkPressed: '#062E08',
        ink: '#0B4D0D',
        kind: 'maximize',
    },
};

// Per-app placement of the dots, relative to the window frame (logical px).
//   x, y   : top-left of the first dot when the window is NOT maximized
//   yMax   : y when maximized (apps drop their top padding then)
//   skip   : never decorate (the app draws its own controls)
//   chrome : Chromium-family browser; placement depends on its title-bar mode
// Keys are lower-cased wm_class or GTK application id. Anything not listed uses
// {x: LEFT, y: TOP}. Tune numbers here, nothing else needs to change.
const PLACEMENT = {
    'google-chrome': {chrome: 'google-chrome'},
    'google-chrome-beta': {chrome: 'google-chrome-beta'},
    'google-chrome-unstable': {chrome: 'google-chrome-unstable'},
    'com.google.chrome': {chrome: 'google-chrome'},
    'chromium': {chrome: 'chromium'},
    'chromium-browser': {chrome: 'chromium'},
    'org.chromium.chromium': {chrome: 'chromium'},
    // Typhon emoji picker (Super+.): an undecorated fixed-size popup, never gets dots.
    'os.typhon.emojipicker': {skip: true},
    'typhon-emoji-picker': {skip: true},
};

// Chrome on Wayland draws its own frame. With button-layout ':' it reserves NO space on
// the left of the tab strip, so the dots are centred on the tab row (they sit over the
// first ~60px). In "Use system title bar and borders" mode Chrome draws a separate title
// row instead and the dots sit cleanly inside it.
// Safe heuristic (no guessed per-pixel offsets):
//  - system title bar (pref custom_chrome_frame=false, or a server-side/GTK frame): the
//    standard macOS spot, first dot 13px in, centre 14px down (top edge = TOP).
//  - custom tab strip (CSD, the default): centre on the 34px tab row (centre y = 17, top 11).
//    Chrome reserves no left gap for buttons, so the dots go flush to the edge (x = 8) to
//    keep them off the first tab as much as possible. Best fix for the user: enable
//    "Use system title bar and borders" in chrome://settings/appearance.
const CHROME_TAB_ROW_H = 34;
const CHROME_EDGE_X = LEFT;  // GTK theme: Chrome keeps a slot for its (clear) buttons, so the macOS spot fits
const CHROME_TABSTRIP = {
    x: CHROME_EDGE_X,
    y: Math.round(CHROME_TAB_ROW_H / 2 - DOT / 2),
    yMax: Math.round(CHROME_TAB_ROW_H / 2 - DOT / 2),
};
const CHROME_TITLEBAR = {x: LEFT, y: TOP, yMax: TOP};
const _chromeHintLogged = new Set();

// Electron apps that open several frameless (often transparent) windows for one app:
// only the single largest window of the class (and only if > MAIN_MIN_W x MAIN_MIN_H)
// gets dots. Matched as a substring of wm_class / GTK app id / sandboxed app id.
const SINGLE_MAIN_WINDOW_APPS = ['zalo'];
const MAIN_MIN_W = 400;
const MAIN_MIN_H = 300;

// Top-left corner guard: a window flush with the monitor's left edge and the work-area
// top (right under the panel) must not have its dots inside the panel's 32px band.
const CORNER_SLACK = 4;       // px tolerance for "touching" the corner
const PANEL_FALLBACK_H = 32;
const PANEL_CLEARANCE = 6;    // min gap between the panel bottom and the dots' top edge
const CHROME_PREFS_TTL_MS = 5000;
const _chromeFrameCache = new Map();

/** true = Chrome draws its custom tab-strip frame (default); false = system title bar. */
const chromeUsesCustomFrame = configDir => {
    const now = GLib.get_monotonic_time() / 1000;
    const hit = _chromeFrameCache.get(configDir);
    if (hit && now - hit.at < CHROME_PREFS_TTL_MS)
        return hit.custom;
    let custom = true;
    try {
        // Read-only. Never written by this extension.
        const path = GLib.build_filenamev([GLib.get_user_config_dir(), configDir, 'Default', 'Preferences']);
        const [ok, bytes] = GLib.file_get_contents(path);
        if (ok) {
            const prefs = JSON.parse(new TextDecoder().decode(bytes));
            custom = prefs?.browser?.custom_chrome_frame !== false;
        }
    } catch (_e) {}
    _chromeFrameCache.set(configDir, {at: now, custom});
    return custom;
};

const hexRgba = (hex, a = 1) => [...rgbOf(hex), a];
function rgbOf(hex) {
    return [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255);
}

// Tiling popover options: [id, short caption, [x, y, w, h] as fractions of the screen].
// 'fullscreen' also covers the menu-bar strip in its thumbnail; everything else sits under it.
// macOS Sequoia green-button popover: three groups separated by hairlines,
//   1. Enter Full Screen   2. Tile Window to Left / Right of Screen   3. Move & Resize
// Each group is a list of rows; each row a list of thumbnails.
const TILE_GROUPS = [
    [
        [['fullscreen', 'Lấp đầy màn hình', [0, 0, 1, 1]]],
    ],
    [
        [
            ['left', 'Xếp cửa sổ sang trái màn hình', [0, 0, 0.5, 1]],
            ['right', 'Xếp cửa sổ sang phải màn hình', [0.5, 0, 0.5, 1]],
        ],
    ],
    [
        [
            ['fill', 'Lấp đầy', [0, 0, 1, 1]],
            ['center', 'Giữa', [0.17, 0.14, 0.66, 0.72]],
            ['top', 'Nửa trên', [0, 0, 1, 0.5]],
            ['bottom', 'Nửa dưới', [0, 0.5, 1, 0.5]],
        ],
        [
            ['top-left', 'Góc trên trái', [0, 0, 0.5, 0.5]],
            ['top-right', 'Góc trên phải', [0.5, 0, 0.5, 0.5]],
            ['bottom-left', 'Góc dưới trái', [0, 0.5, 0.5, 0.5]],
            ['bottom-right', 'Góc dưới phải', [0.5, 0.5, 0.5, 0.5]],
        ],
    ],
];
const THUMB_W = 44;
const THUMB_H = 30;
const ACCENT = '#0A84FF';
const ACCENT_PRESSED = '#0064D2';
const TILINGSHELL_UUID = 'tilingshell@ferrarodomenico.com';

// Custom-titlebar apps (Electron/Flutter) whose native right/left drawn buttons need a clean background mask
// underneath our 12px pixel-accurate macOS traffic lights.
const CUSTOM_TITLEBAR_MASKS = {
    'com.anthropic.claude': {x: 0, y: 0, w: 108, h: 40, bg: '#222222', radiusTL: 16},  // fallback only: the real colour is sampled beside the mask
    // Chrome: no mask. It runs in its GTK theme, so its own buttons are drawn by the Typhon GTK
    // theme as clear slots and the dots sit straight on them (a mask showed as a mis-coloured box).
    'antigravity': {x: 0, y: 0, w: 88, h: 36, bg: '#19191c', radiusTL: 16, rx: 108, ry: 0, rw: 108, rh: 38, rbg: '#19191c', radiusTR: 16},
    'snap-store': {x: 0, y: 0, w: 86, h: 36, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
    'firmware-updater': {x: 0, y: 0, w: 86, h: 36, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
    'desktop-security-center': {x: 0, y: 0, w: 86, h: 36, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
    'security_center': {x: 0, y: 0, w: 86, h: 36, bg: 'transparent', rx: 114, ry: 0, rw: 114, rh: 40, rbg: '#2b2b2b', radiusTR: 16},
};

/** true when the desktop asks for dark (org.gnome.desktop.interface color-scheme). */
const prefersDark = () => {
    try {
        return new Gio.Settings({schema_id: 'org.gnome.desktop.interface'})
            .get_string('color-scheme') === 'prefer-dark';
    } catch (_e) {
        return true;
    }
};

/** Frosted-glass popover box (St has no backdrop blur; translucency + hairline + shadow). */
const popoverGlassStyle = dark =>
    (dark
        ? 'background-color: rgba(36, 36, 38, 0.82); border: 1px solid rgba(255, 255, 255, 0.16); '
        : 'background-color: rgba(246, 246, 246, 0.82); border: 1px solid rgba(0, 0, 0, 0.14); ') +
    'border-radius: 12px; ' +
    `box-shadow: 0 10px 28px rgba(0, 0, 0, ${dark ? 0.5 : 0.22}); ` +
    'padding: 10px 10px 8px 10px;';

// --- Meta.Window helpers that work on Mutter 50 (no-arg maximize/unmaximize) and older (flags). ---
const isMaximized = w => {
    try {
        if (typeof w.is_maximized === 'function')
            return Boolean(w.is_maximized());
    } catch (_e) {}
    try {
        if (typeof w.get_maximized === 'function')
            return w.get_maximized() === Meta.MaximizeFlags.BOTH;
    } catch (_e) {}
    return Boolean(w.maximized_horizontally && w.maximized_vertically);
};
const isPartlyMaximized = w =>
    isMaximized(w) || Boolean(w.maximized_horizontally || w.maximized_vertically);
const callMaxFn = (w, name) => {
    try {
        w[name]();
    } catch (_e) {
        w[name](Meta.MaximizeFlags.BOTH);
    }
};
const wmClassOf = w => (w.get_wm_class?.() || '').toLowerCase();
/** Client-side decorated? (Mutter API varies; falls back to buffer > frame on Wayland.) */
const isCsd = w => {
    try {
        if (typeof w.is_client_decorated === 'function')
            return Boolean(w.is_client_decorated());
    } catch (_e) {}
    try {
        if (w.get_client_type?.() === Meta.WindowClientType.WAYLAND)
            return true;
    } catch (_e) {}
    try {
        const f = w.get_frame_rect();
        const b = w.get_buffer_rect();
        return b.width > f.width || b.height > f.height;
    } catch (_e) {}
    return false;
};
const isDecorated = w => {
    try {
        if (typeof w.get_decorated === 'function')
            return Boolean(w.get_decorated());
    } catch (_e) {}
    try {
        return Boolean(w.decorated);
    } catch (_e) {}
    return false;
};
/**
 * X11 window with a server-side frame: Mutter's frames client (here Typhon's
 * mac-titlebars-frame.service = /usr/libexec/typhon/mutter-x11-frames-macos) draws a GTK
 * headerbar for it. That client FORCES gtk-decoration-layout 'close,minimize,maximize:' and
 * styles the buttons from ~/.config/macos-unified-buttons/controls.css (18px, 22px pitch),
 * i.e. it paints its OWN traffic lights under ours = the second, bigger, overlapping cluster.
 */
const SSD_HEADER_H = 36;      // headerbar min-height in ~/.config/macos-unified-buttons/controls.css
const hasServerFrame = w => {
    try {
        return w.get_client_type?.() === Meta.WindowClientType.X11 && isDecorated(w);
    } catch (_e) {
        return false;
    }
};
let _ssdHintLogged = false;

const appIdOf = w => {
    try {
        return Shell.WindowTracker.get_default().get_window_app(w)?.get_id?.() || '';
    } catch (_e) {}
    return '';
};
const rectsIntersect = (a, b) =>
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

export const shouldSkipDefault = w => {
    // Only skip if macos_unifier actively owns an overlay for this window; otherwise we unify ALL apps at 12px!
    const u = Main.extensionManager?.lookup(UNIFIER_UUID)?.stateObj?._macosUnifier;
    if (u && u._overlays?.has(w))
        return true;
    return false;
};

// The St.Button around each dot carries no CSS box at all: its size is exactly DOT.
const BARE_BUTTON_STYLE = 'padding: 0; margin: 0; border: none; background: none;';

/** St CSS px are scaled by the theme scale factor, raw actor sizes/positions are not. */
const uiScale = () => St.ThemeContext.get_for_stage(global.stage).scale_factor || 1;

const alive = actor => {
    if (!actor)
        return false;
    try {
        actor.get_parent();
        return true;
    } catch (_e) {
        return false;
    }
};

/** Option/Alt (MOD1) currently held, read from the pointer's modifier state. */
const altHeld = () => {
    try {
        const [, , mods] = global.get_pointer();
        return Boolean(mods & Clutter.ModifierType.MOD1_MASK);
    } catch (_e) {
        return false;
    }
};

const rgb = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255);

/** Crisp diagonal arrow helper for 12x12 canvas. */
const arrow = (cr, x0, y0, x1, y1) => {
    cr.moveTo(x0, y0);
    cr.lineTo(x1, y1);
    const dx = x1 - x0, dy = y1 - y0;
    const len = Math.hypot(dx, dy) || 1;
    const ux = dx / len, uy = dy / len;
    const head = 2.25, spread = 0.62;
    for (const s of [spread, -spread]) {
        const a = Math.atan2(uy, ux) + Math.PI + s;
        cr.moveTo(x1, y1);
        cr.lineTo(x1 + head * Math.cos(a), y1 + head * Math.sin(a));
    }
};

/** Draw crisp traffic-light glyph into DOT x DOT Cairo surface. */
const drawGlyph = (cr, state) => {
    if (!state.kind)
        return;
    const [r, g, b] = rgb(state.ink);
    cr.setSourceRGBA(r, g, b, 1);
    cr.setLineWidth(1);
    cr.setLineCap(1); // CAIRO_LINE_CAP_ROUND
    cr.setLineJoin(1); // CAIRO_LINE_JOIN_ROUND
    if (state.kind === 'close') {
        // macOS ×: 1px strokes, ~5px span centred on the dot
        cr.moveTo(3.5, 3.5);
        cr.lineTo(8.5, 8.5);
        cr.moveTo(8.5, 3.5);
        cr.lineTo(3.5, 8.5);
        cr.stroke();
    } else if (state.kind === 'minimize') {
        cr.moveTo(3, 6);
        cr.lineTo(9, 6);
        cr.stroke();
    } else if (state.kind === 'maximize' && state.plus) {
        // Option/Alt held: "+" = zoom (maximize / restore), like Option-click on macOS
        cr.moveTo(6, 3);
        cr.lineTo(6, 9);
        cr.moveTo(3, 6);
        cr.lineTo(9, 6);
        cr.stroke();
    } else if (state.kind === 'maximize') {
        // macOS full-screen glyph: two solid right triangles in opposite corners,
        // separated by a clear diagonal gap. Windowed = pointing out, fullscreen = in.
        const tri = pts => {
            cr.moveTo(...pts[0]);
            cr.lineTo(...pts[1]);
            cr.lineTo(...pts[2]);
            cr.closePath();
        };
        if (!state.inward) {
            tri([[3.25, 3.25], [7.75, 3.25], [3.25, 7.75]]);
            tri([[8.75, 8.75], [4.25, 8.75], [8.75, 4.25]]);
        } else {
            tri([[5.6, 5.6], [5.6, 2.2], [2.2, 5.6]]);
            tri([[6.4, 6.4], [6.4, 9.8], [9.8, 6.4]]);
        }
        cr.fill();
    }
};

/** Scale a cairo context so that drawing happens in `w` x `h` logical units. */
const fitContext = (area, cr, w, h) => {
    const [sw, sh] = area.get_surface_size();
    if (sw > 0 && sh > 0)
        cr.scale(sw / w, sh / h);
};

/** One traffic light: filled 12px circle + 0.5px darker hairline inside it + optional glyph. */
const drawLight = (cr, state) => {
    const c = DOT / 2;
    cr.setOperator(0); // CLEAR
    cr.paint();
    cr.setOperator(2); // OVER
    cr.arc(c, c, c, 0, 2 * Math.PI);
    cr.setSourceRGBA(...state.fill);
    cr.fill();
    // hairline fully inside the circle (never spills outside the 12px dot)
    cr.arc(c, c, c - EDGE_W / 2, 0, 2 * Math.PI);
    cr.setLineWidth(EDGE_W);
    cr.setSourceRGBA(...state.edge);
    cr.stroke();
    drawGlyph(cr, state);
};

const roundedRect = (cr, x, y, w, h, r) => {
    r = Math.min(r, w / 2, h / 2);
    cr.newSubPath();
    cr.arc(x + w - r, y + r, r, -Math.PI / 2, 0);
    cr.arc(x + w - r, y + h - r, r, 0, Math.PI / 2);
    cr.arc(x + r, y + h - r, r, Math.PI / 2, Math.PI);
    cr.arc(x + r, y + r, r, Math.PI, 1.5 * Math.PI);
    cr.closePath();
};

// Faint "other tiles" shown next to the blue target so halves/quarters read as a split screen.
const THUMB_GHOSTS = {
    left: [[0.5, 0, 0.5, 1]],
    right: [[0, 0, 0.5, 1]],
    top: [[0, 0.5, 1, 0.5]],
    bottom: [[0, 0, 1, 0.5]],
    'top-left': [[0.5, 0, 0.5, 0.5], [0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
    'top-right': [[0, 0, 0.5, 0.5], [0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
    'bottom-left': [[0, 0, 0.5, 0.5], [0.5, 0, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
    'bottom-right': [[0, 0, 0.5, 0.5], [0.5, 0, 0.5, 0.5], [0, 0.5, 0.5, 0.5]],
};

/**
 * Layout glyph, THUMB_W x THUMB_H logical units: a rounded "screen" outline with a menu-bar
 * strip; the target region is filled with ACCENT, the other tiles of the split are faint.
 * Every option has its own unmistakable picture:
 *   fullscreen : whole screen incl. menu bar in blue + white outward arrows
 *   fill       : everything under the menu bar in blue (menu bar stays)
 *   center     : a centred blue window with empty margins all round
 *   halves / quarters : the blue tile + faint remaining tiles
 */
const drawThumb = (cr, id, region, st) => {
    const W = THUMB_W, H = THUMB_H;
    const fg = st.dark ? [1, 1, 1] : [0, 0, 0];
    cr.setOperator(0);
    cr.paint();
    cr.setOperator(2);

    // Screen
    roundedRect(cr, 1, 1, W - 2, H - 2, 5);
    cr.setSourceRGBA(...fg, st.dark ? 0.08 : 0.05);
    cr.fillPreserve();
    cr.setLineWidth(1.2);
    cr.setSourceRGBA(...fg, st.hover || st.pressed ? 0.9 : 0.5);
    cr.stroke();

    const ix = 3.5, iw = W - 7;
    const barY = 3.5, barH = 2.5;
    const full = id === 'fullscreen';
    if (!full) {
        // menu bar strip
        roundedRect(cr, ix, barY, iw, barH, 1);
        cr.setSourceRGBA(...fg, 0.28);
        cr.fill();
    }
    const iy = full ? barY : barY + barH + 1.5;
    const ih = H - 3.5 - iy;
    const g = 0.9; // gap between tiles

    const tile = ([fx, fy, fw, fh]) => {
        const x = ix + fx * iw + (fx > 0 ? g : 0);
        const y = iy + fy * ih + (fy > 0 ? g : 0);
        const w = fw * iw - (fx > 0 ? g : 0) - (fx + fw < 1 ? g : 0);
        const h = fh * ih - (fy > 0 ? g : 0) - (fy + fh < 1 ? g : 0);
        roundedRect(cr, x, y, w, h, 2);
    };

    for (const ghost of THUMB_GHOSTS[id] ?? []) {
        tile(ghost);
        cr.setSourceRGBA(...fg, st.dark ? 0.16 : 0.12);
        cr.fill();
    }

    tile(region);
    const blue = hexRgba(st.pressed ? ACCENT_PRESSED : ACCENT, st.hover || st.pressed ? 1 : 0.88);
    cr.setSourceRGBA(...blue);
    cr.fill();

    if (full) {
        // outward arrows = "enter full screen" (exit: inward)
        cr.setSourceRGBA(1, 1, 1, 0.95);
        cr.setLineWidth(1.3);
        cr.setLineCap(1);
        cr.setLineJoin(1);
        const cx = W / 2, cy = H / 2;
        if (st.inward) {
            arrow(cr, cx - 9, cy - 7, cx - 3, cy - 2);
            arrow(cr, cx + 9, cy + 7, cx + 3, cy + 2);
        } else {
            arrow(cr, cx - 3, cy - 2, cx - 9, cy - 7);
            arrow(cr, cx + 3, cy + 2, cx + 9, cy + 7);
        }
        cr.stroke();
    }
};

/** Grid icon for the TilingShell layout editor (same cell size as the thumbnails). */
const drawEditorThumb = (cr, st) => {
    const W = THUMB_W, H = THUMB_H;
    const fg = st.dark ? [1, 1, 1] : [0, 0, 0];
    cr.setOperator(0);
    cr.paint();
    cr.setOperator(2);
    roundedRect(cr, 1, 1, W - 2, H - 2, 5);
    cr.setSourceRGBA(...fg, st.dark ? 0.08 : 0.05);
    cr.fillPreserve();
    cr.setLineWidth(1.2);
    cr.setSourceRGBA(...fg, st.hover || st.pressed ? 0.9 : 0.5);
    cr.stroke();
    const s = 6, gap = 2.5;
    const x0 = W / 2 - s - gap / 2, y0 = H / 2 - s - gap / 2;
    for (const [dx, dy] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
        roundedRect(cr, x0 + dx * (s + gap), y0 + dy * (s + gap), s, s, 1.5);
        cr.setSourceRGBA(...fg, st.hover || st.pressed ? 0.95 : 0.7);
        cr.fill();
    }
};

/**
 * Picture-based tiling popover for the green button (macOS Sequoia style).
 * Placed directly BELOW the green dot (never covers it), clamped inside the monitor.
 * A full-stage transparent catcher holds a modal grab: click outside or Escape closes,
 * a click on the green dot itself closes and toggles full screen, every option acts
 * and then closes. Opened by press-and-hold: releasing over a thumbnail picks it.
 */
const plog = msg => log(`typhon-window-controls: ${msg}`);

/** Stage point inside the actor's transformed box (+ margin)? */
const actorContains = (actor, sx, sy, margin = 0) => {
    if (!alive(actor) || !actor.mapped)
        return false;
    const [x, y] = actor.get_transformed_position();
    const [aw, ah] = actor.get_transformed_size();
    return sx >= x - margin && sx < x + aw + margin && sy >= y - margin && sy < y + ah + margin;
};

/**
 * ROOT CAUSE of the "dead" popover tiles: GNOME Shell 50's St.Button no longer acts on
 * button-press/-release vfuncs but on a ClutterClickGesture, and the 'clicked' signal of
 * the tiles never reached _activate (journal: no 'tile action=' line ever). On top of
 * that, a press-and-hold popover is opened while the pointer is implicitly grabbed by the
 * green dot, so the release can be delivered to the dot instead of the popover.
 * Fix: the popover does NOT depend on St.Button at all. Every button event is taken in the
 * CAPTURE phase on the full-stage catcher (which owns the modal grab, so it sees every
 * press/release before any child) and hit-tested against the tiles by stage coordinates.
 * The green dot forwards its own release to releaseAt() for the implicit-grab case.
 * Hover highlight still comes from track_hover (crossing events are left untouched).
 * Shared by TilePopover and TilingShellPopover; cells = [{btn, name, setPressed}].
 */
const installPopoverInput = pop => {
    pop._pressCell = null;
    pop._hitAt = (sx, sy) => pop._cells.find(c => actorContains(c.btn, sx, sy)) ?? null;
    pop._catcher.connect('captured-event', (_a, ev) => {
        const type = ev.type();
        const isPress = type === Clutter.EventType.BUTTON_PRESS;
        if (!isPress && type !== Clutter.EventType.BUTTON_RELEASE)
            return Clutter.EVENT_PROPAGATE;
        if (pop._closed)
            return Clutter.EVENT_STOP;
        const [sx, sy] = ev.get_coords();
        const button = ev.get_button();
        if (!isPress) {
            if (button === 1)
                pop.releaseAt(sx, sy, 'catcher');
            return Clutter.EVENT_STOP;
        }
        const hit = pop._hitAt(sx, sy);
        plog(`popover press button=${button} at=${Math.round(sx)},${Math.round(sy)} hit=${hit ? hit.name : 'none'}`);
        if (hit) {
            if (button === 1) {
                pop._pressCell = hit;
                hit.setPressed?.(true);
            }
            return Clutter.EVENT_STOP;
        }
        if (actorContains(pop._panel, sx, sy))
            return Clutter.EVENT_STOP; // panel background: keep the popover open
        const onAnchor = actorContains(pop._anchor, sx, sy, 1);
        let alt = false;
        try {
            alt = Boolean(ev.get_state() & Clutter.ModifierType.MOD1_MASK);
        } catch (_e) {}
        pop.close(onAnchor ? 'anchor-press' : 'outside-press');
        if (onAnchor && button === 1)
            (alt && pop._onAnchorAltClick ? pop._onAnchorAltClick : pop._onAnchorClick)?.();
        return Clutter.EVENT_STOP;
    });
};

/** Shared release logic: a release over a tile picks it if that tile was pressed or the
 * popover was opened by press-and-hold (macOS: drag from the green dot onto a tile). */
const popoverReleaseAt = (pop, sx, sy, src) => {
    if (pop._closed)
        return false;
    const hit = pop._hitAt(sx, sy);
    const pressed = pop._pressCell;
    const armed = pop._armRelease;
    pop._pressCell = null;
    pop._armRelease = false;
    pressed?.setPressed?.(false);
    plog(`popover release src=${src} at=${Math.round(sx)},${Math.round(sy)} hit=${hit ? hit.name : 'none'} ` +
        `pressed=${pressed ? pressed.name : 'none'} armed=${armed}`);
    if (hit && (pressed || armed)) {
        pop._activateCell(hit);
        return true;
    }
    return false;
};

class TilePopover {
    constructor({anchor, w, openedBy, showEditor, onPick, onEditor, onAnchorClick, onClosed}) {
        this._anchor = anchor;
        this._openedBy = openedBy;
        this._onClosed = onClosed;
        this._onAnchorClick = onAnchorClick;
        this._onPick = onPick;
        this._onEditor = onEditor;
        this._leaveId = 0;
        this._grab = null;
        this._closed = false;
        this._cells = [];
        // Opened by press-and-hold: the release that follows may land on a thumbnail.
        this._armRelease = openedBy === 'press';

        const dark = prefersDark();
        this._dark = dark;
        const fg = dark ? '255, 255, 255' : '0, 0, 0';
        const sf = uiScale();

        const [stageW, stageH] = global.stage.get_size();
        this._catcher = new St.Widget({reactive: true, x: 0, y: 0, width: stageW, height: stageH});
        this._panel = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            reactive: true,
            style: `${popoverGlassStyle(dark)} spacing: 4px;`,
        });
        this._catcher.add_child(this._panel);

        this._defaultCaption = w.fullscreen ? 'Thoát toàn màn hình hoặc chọn bố cục' : 'Chọn bố cục cửa sổ';
        this._caption = new St.Label({
            text: this._defaultCaption,
            x_align: Clutter.ActorAlign.CENTER,
            style: `font-size: 11px; color: rgba(${fg}, 0.72); padding-top: 2px;`,
        });
        this._caption.clutter_text.set_ellipsize(3); // PANGO_ELLIPSIZE_END
        this._caption.clutter_text.set_line_wrap(false);

        const cellStyle = st =>
            'padding: 3px; margin: 0; border-radius: 8px; ' +
            (st.pressed
                ? 'background-color: rgba(10, 132, 255, 0.32);'
                : st.hover
                    ? `background-color: rgba(${fg}, ${dark ? 0.14 : 0.09});`
                    : 'background-color: transparent;');

        const makeCell = (id, text, paint) => {
            const st = {hover: false, pressed: false, dark, inward: Boolean(w.fullscreen) || (GREEN_MAXIMIZES && isMaximized(w))};
            const btn = new St.Button({reactive: true, track_hover: true, can_focus: false, style: cellStyle(st)});
            const area = new St.DrawingArea({x_expand: false, y_expand: false});
            area.set_size(THUMB_W * sf, THUMB_H * sf);
            area.connect('repaint', a => {
                const cr = a.get_context();
                try {
                    fitContext(a, cr, THUMB_W, THUMB_H);
                    paint(cr, st);
                } finally {
                    cr.$dispose();
                }
            });
            btn.set_child(area);
            const refresh = () => {
                if (!alive(btn))
                    return;
                btn.set_style(cellStyle(st));
                area.queue_repaint();
            };
            btn.connect('notify::hover', () => {
                st.hover = btn.hover;
                if (!st.hover)
                    st.pressed = false;
                refresh();
                if (st.hover)
                    plog(`popover enter tile ${id}`);
                if (alive(this._caption))
                    this._caption.text = st.hover ? text : this._defaultCaption;
            });
            // Presses / releases are handled by installPopoverInput (capture phase + hit-test).
            const setPressed = on => {
                st.pressed = on;
                refresh();
            };
            this._cells.push({id, btn, name: id, setPressed});
            return btn;
        };

        // macOS Sequoia: Full Screen | Tile Left/Right | Move & Resize, hairline between groups.
        TILE_GROUPS.forEach((group, gi) => {
            if (gi > 0) {
                this._panel.add_child(new St.Widget({
                    height: 1,
                    x_expand: true,
                    style: `background-color: rgba(${fg}, ${dark ? 0.14 : 0.10}); margin: 3px 2px;`,
                }));
            }
            group.forEach((row, ri) => {
                const line = new St.BoxLayout({style: 'spacing: 6px;', x_align: Clutter.ActorAlign.CENTER});
                for (const [id, caption, region] of row) {
                    const text = id === 'fullscreen' && (w.fullscreen || (GREEN_MAXIMIZES && isMaximized(w))) ? 'Thu nhỏ lại' : caption;
                    line.add_child(makeCell(id, text, (cr, st) => drawThumb(cr, id, region, st)));
                }
                if (gi === 0 && ri === 0 && showEditor)
                    line.add_child(makeCell('editor', 'Sửa bố cục (Tiling Shell)', (cr, st) => drawEditorThumb(cr, st)));
                this._panel.add_child(line);
            });
        });
        this._caption.visible = false; // no text: the Typhon logo instead
        this._panel.add_child(this._caption);
        this._panel.add_child(new St.Label({
            text: 'Typhon Linux',
            x_align: Clutter.ActorAlign.CENTER,
            style: `font-size: 12px; font-weight: 600; color: rgba(${fg}, 0.88);`,
        }));

        // Every press / release: capture phase on the catcher + hit-test (see installPopoverInput).
        installPopoverInput(this);
        this._catcher.connect('key-press-event', (_a, event) => {
            if (event.get_key_symbol() === Clutter.KEY_Escape) {
                this.close('escape');
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        // Opened by hovering: close again once the pointer wanders away (macOS behaviour).
        this._catcher.connect('motion-event', () => {
            if (this._openedBy !== 'hover')
                return Clutter.EVENT_PROPAGATE;
            const near = this._pointerIn(this._panel, 18) || this._pointerIn(this._anchor, 8) ||
                this._pointerInGap();
            if (near) {
                this._cancelLeave();
            } else if (!this._leaveId) {
                this._leaveId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 320, () => {
                    this._leaveId = 0;
                    this.close('hover-leave');
                    return GLib.SOURCE_REMOVE;
                });
            }
            return Clutter.EVENT_PROPAGATE;
        });

        Main.layoutManager.uiGroup.add_child(this._catcher);
        Main.layoutManager.uiGroup.set_child_above_sibling(this._catcher, null);
        this._place(w);

        try {
            this._grab = Main.pushModal(this._catcher, {actionMode: Shell.ActionMode.POPUP});
        } catch (e) {
            console.warn(`typhon-window-controls popover grab: ${e.message}`);
            this._grab = null;
        }
        this._catcher.grab_key_focus();
        plog(`popover open kind=builtin by=${openedBy} cells=${this._cells.length} grab=${Boolean(this._grab)} ` +
            `panel=${this._panel.x},${this._panel.y}`);

        this._panel.opacity = 0;
        this._panel.translation_y = -4;
        this._panel.ease({opacity: 255, translation_y: 0, duration: 140, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    _activate(id) {
        if (this._closed)
            return;
        this.close(`pick=${id}`);
        if (id === 'editor')
            this._onEditor?.();
        else
            this._onPick?.(id);
    }

    _activateCell(cell) {
        this._activate(cell.id);
    }

    /** Release at stage (sx, sy): from the catcher, or forwarded by the green dot. */
    releaseAt(sx, sy, src = 'external') {
        return popoverReleaseAt(this, sx, sy, src);
    }

    /** Directly under the green dot: top edge 8px below the dot, horizontally centred on it. */
    _place(w) {
        const [ax, ay] = this._anchor.get_transformed_position();
        const [aw, ah] = this._anchor.get_transformed_size();
        const [, natW] = this._panel.get_preferred_width(-1);
        const [, natH] = this._panel.get_preferred_height(natW);
        const mon = Main.layoutManager.monitors[w.get_monitor()] ?? Main.layoutManager.primaryMonitor;
        const m = 6;
        let x = Math.round(ax + aw / 2 - natW / 2);
        let y = Math.round(ay + ah + 8);
        if (mon) {
            x = Math.max(mon.x + m, Math.min(x, mon.x + mon.width - natW - m));
            if (y + natH > mon.y + mon.height - m)
                y = Math.round(ay - natH - 8); // no room below: flip above, still not on the dot
            y = Math.max(mon.y + m, y);
        }
        this._panel.set_position(x, y);
        this._gap = {x: Math.min(ax, x), y: ay, width: Math.max(aw, natW), height: Math.max(0, y - ay) + 2};
    }

    /** Pointer in the strip between the dot and the panel (hover-opened popover stays open). */
    _pointerInGap() {
        if (!this._gap)
            return false;
        const [px, py] = global.get_pointer();
        const g = this._gap;
        return px >= g.x && px <= g.x + g.width && py >= g.y && py <= g.y + g.height;
    }

    _pointerIn(actor, margin) {
        if (!alive(actor) || !actor.mapped)
            return false;
        const [px, py] = global.get_pointer();
        const [x, y] = actor.get_transformed_position();
        const [aw, ah] = actor.get_transformed_size();
        return px >= x - margin && px <= x + aw + margin && py >= y - margin && py <= y + ah + margin;
    }

    _cancelLeave() {
        if (this._leaveId) {
            GLib.Source.remove(this._leaveId);
            this._leaveId = 0;
        }
    }

    close(reason = 'api') {
        if (this._closed)
            return;
        this._closed = true;
        plog(`popover close reason=${reason}`);
        this._cancelLeave();
        if (this._grab) {
            try { Main.popModal(this._grab); } catch (_e) {}
            this._grab = null;
        }
        if (alive(this._catcher)) {
            try { this._catcher.destroy(); } catch (_e) {}
        }
        this._catcher = null;
        this._cells = [];
        this._pressCell = null;
        this._onClosed?.();
    }

    destroy() {
        this._onClosed = null;
        this.close('destroy');
    }
}

// --- Tiling Shell integration (real layouts, real tiling) ------------------------------------------
// Data: the live Tiling Shell extension instance (Main.extensionManager.lookup(UUID).stateObj),
// its own GSettings ('layouts-json', 'inner-gaps', 'outer-gaps'). Action: the per-monitor
// TilingManager.onTileFromWindowMenu(tile, window) - the very call Tiling Shell's own window
// menu uses - so the window is eased into the tile AND marked as tiled (window.assignedTile).
// Fallback when that is not possible: move_resize_frame to the same rect (work area + gaps).
const TS_THUMB_W = 64;        // one layout thumbnail, logical px (inside its 8px-rounded cell)
const TS_THUMB_H = 40;
const TS_TILE_GAP = 3;        // gap between the grey tiles of one thumbnail
const TS_PER_ROW = 5;

const tilingShellExt = () => {
    try {
        const ext = Main.extensionManager?.lookup(TILINGSHELL_UUID);
        return ext && ext.state === 1 && ext.stateObj ? ext : null;
    } catch (_e) {
        return null;
    }
};

const tilingShellSettings = ext => {
    try {
        if (typeof ext.stateObj.getSettings === 'function')
            return ext.stateObj.getSettings();
    } catch (_e) {}
    try {
        const dir = ext.dir?.get_child('schemas')?.get_path();
        const src = Gio.SettingsSchemaSource.new_from_directory(dir, Gio.SettingsSchemaSource.get_default(), false);
        const schema = src.lookup(ext.metadata?.['settings-schema'] || 'org.gnome.shell.extensions.tilingshell', true);
        if (schema)
            return new Gio.Settings({settings_schema: schema});
    } catch (_e) {}
    return null;
};

const validTsTile = t => t && [t.x, t.y, t.width, t.height].every(v => Number.isFinite(v)) &&
    t.width > 0 && t.height > 0;

/** Real Tiling Shell layouts + gaps, or null when Tiling Shell is off / unreadable / empty. */
const readTilingShell = () => {
    const ext = tilingShellExt();
    if (!ext)
        return null;
    const settings = tilingShellSettings(ext);
    if (!settings)
        return null;
    let layouts = [];
    try {
        layouts = JSON.parse(settings.get_string('layouts-json') || '[]');
    } catch (_e) {
        layouts = [];
    }
    layouts = (Array.isArray(layouts) ? layouts : [])
        .filter(l => Array.isArray(l?.tiles) && l.tiles.length > 0 && l.tiles.every(validTsTile));
    if (!layouts.length)
        return null;
    const uint = key => {
        try {
            return settings.get_uint(key);
        } catch (_e) {
            return 0;
        }
    };
    return {layouts, innerGaps: uint('inner-gaps'), outerGaps: uint('outer-gaps')};
};

/** Same maths as Tiling Shell's _easeWindowRectFromTile (TileUtils.apply_props + buildTileGaps). */
const tilingShellRect = (tile, wa, inner, outer) => {
    const x = Math.round(wa.width * tile.x + wa.x);
    const y = Math.round(wa.height * tile.y + wa.y);
    let width = Math.round(wa.width * tile.width);
    let height = Math.round(wa.height * tile.height);
    if (x + width > wa.x + wa.width)
        width -= x + width - wa.x - wa.width;
    if (y + height > wa.y + wa.height)
        height -= y + height - wa.y - wa.height;
    const near = (a, b) => Math.abs(a - b) <= 1;
    const l = near(x, wa.x) ? outer : inner / 2;
    const t = near(y, wa.y) ? outer : inner / 2;
    const r = near(x + width, wa.x + wa.width) ? outer : inner / 2;
    const b = near(y + height, wa.y + wa.height) ? outer : inner / 2;
    return {
        x: Math.round(x + l),
        y: Math.round(y + t),
        width: Math.round(width - l - r),
        height: Math.round(height - t - b),
    };
};

/**
 * Green-button popover built from the REAL Tiling Shell layouts: a frosted-glass bar of layout
 * thumbnails (grey rounded tiles, 8px-rounded cells); hovering a tile lights it up, clicking
 * (or releasing a press-and-hold over it) tiles the window into exactly that tile of that layout.
 * The window title sits underneath. Same modal catcher / Escape / click-outside / hover-leave
 * behaviour as TilePopover; a click on the green dot itself toggles full screen (Alt = zoom).
 */
class TilingShellPopover {
    constructor({anchor, w, openedBy, layouts, onPickTile, onEditor, onAnchorClick, onAnchorAltClick, onClosed}) {
        this._anchor = anchor;
        this._openedBy = openedBy;
        this._onClosed = onClosed;
        this._onAnchorClick = onAnchorClick;
        this._onAnchorAltClick = onAnchorAltClick;
        this._onPickTile = onPickTile;
        this._onEditor = onEditor;
        this._leaveId = 0;
        this._grab = null;
        this._closed = false;
        this._cells = [];
        this._armRelease = openedBy === 'press';

        const dark = prefersDark();
        const fg = dark ? '255, 255, 255' : '0, 0, 0';
        const sf = uiScale();

        const [stageW, stageH] = global.stage.get_size();
        this._catcher = new St.Widget({reactive: true, x: 0, y: 0, width: stageW, height: stageH});
        this._panel = new St.BoxLayout({
            orientation: Clutter.Orientation.VERTICAL,
            reactive: true,
            style: `${popoverGlassStyle(dark)} spacing: 6px;`,
        });
        this._catcher.add_child(this._panel);

        const tileStyle = st => {
            let bg;
            if (st.pressed)
                bg = ACCENT_PRESSED;
            else if (st.hover)
                bg = dark ? 'rgba(255, 255, 255, 0.92)' : ACCENT;
            else
                bg = dark ? 'rgba(255, 255, 255, 0.26)' : 'rgba(0, 0, 0, 0.20)';
            return `background-color: ${bg}; border-radius: 4px; padding: 0; margin: 0; border: none;`;
        };
        const cellStyle = hover =>
            'padding: 5px; border-radius: 8px; ' +
            `background-color: rgba(${fg}, ${hover ? (dark ? 0.16 : 0.10) : (dark ? 0.07 : 0.05)});`;

        const W = TS_THUMB_W, H = TS_THUMB_H, g = TS_TILE_GAP / 2, eps = 0.002;
        const makeLayoutCell = (layout, li) => {
            const cell = new St.Bin({reactive: true, track_hover: true, style: cellStyle(false)});
            const canvas = new St.Widget({x_expand: false, y_expand: false});
            canvas.set_size(W * sf, H * sf);
            cell.set_child(canvas);
            cell.connect('notify::hover', () => {
                if (alive(cell))
                    cell.set_style(cellStyle(cell.hover));
            });
            layout.tiles.forEach((tile, ti) => {
                const x0 = tile.x * W + (tile.x > eps ? g : 0);
                const y0 = tile.y * H + (tile.y > eps ? g : 0);
                const x1 = (tile.x + tile.width) * W - (tile.x + tile.width < 1 - eps ? g : 0);
                const y1 = (tile.y + tile.height) * H - (tile.y + tile.height < 1 - eps ? g : 0);
                const st = {hover: false, pressed: false};
                const btn = new St.Button({reactive: true, track_hover: true, can_focus: false, style: tileStyle(st)});
                btn.set_position(Math.round(x0 * sf), Math.round(y0 * sf));
                btn.set_size(Math.max(2, Math.round((x1 - x0) * sf)), Math.max(2, Math.round((y1 - y0) * sf)));
                const refresh = () => {
                    if (alive(btn))
                        btn.set_style(tileStyle(st));
                };
                const name = `${li + 1}/${ti + 1}`;
                btn.connect('notify::hover', () => {
                    st.hover = btn.hover;
                    if (!st.hover)
                        st.pressed = false;
                    refresh();
                    if (st.hover)
                        plog(`popover enter tile ${name}`);
                    if (alive(this._hint))
                        this._hint.text = st.hover
                            ? `Bố cục ${li + 1} · ô ${ti + 1}/${layout.tiles.length}`
                            : this._defaultHint;
                });
                // Presses / releases: installPopoverInput (capture phase + hit-test), not 'clicked'.
                const setPressed = on => {
                    st.pressed = on;
                    refresh();
                };
                canvas.add_child(btn);
                this._cells.push({li, ti, btn, name, setPressed});
            });
            return cell;
        };

        const makeEditorCell = () => {
            const st = {hover: false, pressed: false, dark};
            const btn = new St.Button({reactive: true, track_hover: true, can_focus: false, style: cellStyle(false)});
            const area = new St.DrawingArea({x_expand: false, y_expand: false});
            area.set_size(THUMB_W * sf, H * sf);
            area.connect('repaint', a => {
                const cr = a.get_context();
                try {
                    fitContext(a, cr, THUMB_W, THUMB_H);
                    drawEditorThumb(cr, st);
                } finally {
                    cr.$dispose();
                }
            });
            btn.set_child(area);
            btn.connect('notify::hover', () => {
                st.hover = btn.hover;
                if (!alive(btn))
                    return;
                btn.set_style(cellStyle(st.hover));
                area.queue_repaint();
                if (st.hover)
                    plog('popover enter tile editor');
                if (alive(this._hint))
                    this._hint.text = st.hover ? 'Sửa bố cục (Tiling Shell)' : this._defaultHint;
            });
            const setPressed = on => {
                st.pressed = on;
                if (alive(area))
                    area.queue_repaint();
            };
            this._cells.push({editor: true, btn, name: 'editor', setPressed});
            return btn;
        };

        let row = null;
        const items = layouts.map((lay, li) => () => makeLayoutCell(lay, li));
        if (onEditor)
            items.push(makeEditorCell);
        items.forEach((make, i) => {
            if (i % TS_PER_ROW === 0) {
                row = new St.BoxLayout({style: 'spacing: 8px;', x_align: Clutter.ActorAlign.CENTER});
                this._panel.add_child(row);
            }
            row.add_child(make());
        });

        // Under the layouts: only the Typhon logo (no window title, no hint text).
        this._panel.add_child(new St.Widget({
            height: 1,
            x_expand: true,
            style: `background-color: rgba(${fg}, ${dark ? 0.14 : 0.10}); margin: 2px 2px 0 2px;`,
        }));
        this._panel.add_child(new St.Label({
            text: 'Typhon Linux',
            x_align: Clutter.ActorAlign.CENTER,
            style: `font-size: 12px; font-weight: 600; color: rgba(${fg}, 0.88);`,
        }));
        this._defaultHint = '';
        this._hint = new St.Label({text: '', visible: false});
        this._panel.add_child(this._hint);

        // Every press / release: capture phase on the catcher + hit-test (see installPopoverInput).
        installPopoverInput(this);
        this._catcher.connect('key-press-event', (_a, event) => {
            if (event.get_key_symbol() === Clutter.KEY_Escape) {
                this.close('escape');
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._catcher.connect('motion-event', () => {
            if (this._openedBy !== 'hover')
                return Clutter.EVENT_PROPAGATE;
            const near = this._pointerIn(this._panel, 18) || this._pointerIn(this._anchor, 8) ||
                this._pointerInGap();
            if (near) {
                this._cancelLeave();
            } else if (!this._leaveId) {
                this._leaveId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 320, () => {
                    this._leaveId = 0;
                    this.close('hover-leave');
                    return GLib.SOURCE_REMOVE;
                });
            }
            return Clutter.EVENT_PROPAGATE;
        });

        Main.layoutManager.uiGroup.add_child(this._catcher);
        Main.layoutManager.uiGroup.set_child_above_sibling(this._catcher, null);
        // keep the title from widening the bar beyond the layouts row
        try {
            const [, rowW] = this._panel.get_first_child()?.get_preferred_width(-1) ?? [0, 0];
            if (rowW > 0) {
                title.set_style(`${title.get_style()} max-width: ${Math.round(rowW / sf)}px;`);
                this._hint.set_style(`${this._hint.get_style()} max-width: ${Math.round(rowW / sf)}px;`);
            }
        } catch (_e) {}
        try {
            TilePopover.prototype._place.call(this, w);
        } catch (e) {
            // never leave a full-stage reactive catcher behind: it would eat every click
            this._onClosed = null;
            this.close('place-failed');
            throw e;
        }

        try {
            this._grab = Main.pushModal(this._catcher, {actionMode: Shell.ActionMode.POPUP});
        } catch (e) {
            console.warn(`typhon-window-controls tilingshell popover grab: ${e.message}`);
            this._grab = null;
        }
        this._catcher.grab_key_focus();
        plog(`popover open kind=tilingshell by=${openedBy} layouts=${layouts.length} cells=${this._cells.length} ` +
            `grab=${Boolean(this._grab)} panel=${this._panel.x},${this._panel.y}`);

        this._panel.opacity = 0;
        this._panel.translation_y = -4;
        this._panel.ease({opacity: 255, translation_y: 0, duration: 140, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    _activate(pick) {
        if (this._closed)
            return;
        this.close(pick.editor ? 'pick=editor' : `pick=${pick.li + 1}/${pick.ti + 1}`);
        if (pick.editor)
            this._onEditor?.();
        else
            this._onPickTile?.(pick.li, pick.ti);
    }

    _activateCell(cell) {
        this._activate(cell);
    }

    releaseAt(sx, sy, src = 'external') {
        return popoverReleaseAt(this, sx, sy, src);
    }

    _pointerInGap() {
        return TilePopover.prototype._pointerInGap.call(this);
    }

    _pointerIn(actor, margin) {
        return TilePopover.prototype._pointerIn.call(this, actor, margin);
    }

    _cancelLeave() {
        TilePopover.prototype._cancelLeave.call(this);
    }

    close(reason = 'api') {
        TilePopover.prototype.close.call(this, reason);
    }

    destroy() {
        this._onClosed = null;
        this.close('destroy');
    }
}

function findIslandController() {
    for (const uuid of ISLAND_UUIDS) {
        const ctrl = Main.extensionManager?.lookup(uuid)?.stateObj?._controller;
        if (ctrl)
            return ctrl;
    }
    return null;
}

/**
 * macOS Fullscreen Top-Bar & Dynamic Island Auto-Hide + Smooth Slide-Down Reveal:
 * - In fullscreen, hides 100% of top bar (panelBox/panel) AND Dynamic Island + all status indicators.
 * - Hovering the top edge smoothly slides both Main.panel and Dynamic Island down together.
 * - Moving the cursor away smoothly slides both back out of sight.
 */
class FullscreenTopBar {
    constructor() {
        this._sigs = [];
        this._islandSigs = [];
        this._watchedIslandActor = null;
        this._strip = null;
        this._revealed = false;
        this._hideId = 0;
        this._retryId = 0;
        this._dwellId = 0;      // REVEAL_DWELL_MS wait at the top edge before revealing
        this._pollId = 0;       // pointer poll while revealed (guarantees the hide)
        this._wasActive = null; // last logged fullscreen state
    }

    enable() {
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        this._sigs.push(
            [global.display, global.display.connect('in-fullscreen-changed', () => this._sync())],
            [global.display, global.display.connect('notify::focus-window', () => this._sync())],
            [Main.overview, Main.overview.connect('showing', () => this._sync())],
            [Main.overview, Main.overview.connect('hidden', () => this._sync())],
            [panelBox, panelBox.connect('notify::visible', () => this._sync())],
            [Main.panel, Main.panel.connect('notify::visible', () => this._sync())],
            [Main.panel, Main.panel.connect('enter-event', () => {
                this._cancelHide();
                return Clutter.EVENT_PROPAGATE;
            })],
            [Main.panel, Main.panel.connect('leave-event', () => {
                if (this._active() && !this._pointerInTopChrome())
                    this._scheduleHide();
                return Clutter.EVENT_PROPAGATE;
            })]
        );
        this._sync();
    }

    disable() {
        for (const [obj, id] of this._sigs) {
            if (alive(obj) || obj === global.display || obj === Main.overview) {
                try { obj.disconnect(id); } catch (_e) {}
            }
        }
        this._sigs = [];
        this._disconnectIslandHover();
        this._cancelHide();
        this._cancelDwell();
        this._stopPoll();
        if (this._retryId) {
            GLib.Source.remove(this._retryId);
            this._retryId = 0;
        }
        this._removeStrip();
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        panelBox.remove_all_transitions?.();
        Main.panel.remove_all_transitions();
        panelBox.translation_y = 0;
        Main.panel.translation_y = 0;
        // FIX: opacity was left at 0 when disabled while parked -> invisible top bar.
        panelBox.opacity = 255;
        Main.panel.opacity = 255;
        this._solid(false);
        this._driveIsland(null, false);
        this._revealed = false;
    }

    _monitor() {
        return Main.layoutManager.primaryMonitor ?? null;
    }

    _active() {
        const mon = this._monitor();
        return Boolean(mon?.inFullscreen) && !Main.overview.visible;
    }

    // FIX (root cause of the "stuck" bar): the old test was a y-only band of
    // max(panel, island + 12) ~= 50px for the whole width. Leaving the 32px bar
    // downwards fires the panel's leave-event at y ~= 33..50, still "inside" that
    // band, so no hide was scheduled; the pointer is then over the fullscreen
    // window and no further event ever reaches the bar -> it stays down forever.
    // Now: real rectangles (bar on its monitor + island bounds), and a pointer
    // poll while revealed so the hide is scheduled whatever way the pointer left
    // (corner, other monitor, fast flick, closed menu, missed crossing event).
    _pointerInTopChrome() {
        const [px, py] = global.get_pointer();
        const mon = this._monitor();
        if (!mon)
            return false;
        const m = TOP_CHROME_MARGIN;
        const inX = px >= mon.x && px < mon.x + mon.width;
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        const barH = Math.max(panelBox.height || 0, Main.panel.height || 32);
        if (inX && py >= mon.y && py <= mon.y + barH + m)
            return true;
        const island = findIslandController()?._island;
        if (island && alive(island) && island.visible && island.opacity > 0) {
            try {
                const [ix, iy] = island.get_transformed_position();
                const [iw, ih] = island.get_transformed_size();
                if (px >= ix - m && px <= ix + iw + m && py >= iy - m && py <= iy + ih + m)
                    return true;
            } catch (_e) {}
        }
        return false;
    }

    _menuOpen() {
        return Boolean(Main.panel.menuManager?.activeMenu);
    }

    _bindIslandHover(islandActor) {
        if (!alive(islandActor) || this._watchedIslandActor === islandActor)
            return;
        this._disconnectIslandHover();
        this._watchedIslandActor = islandActor;
        this._islandSigs = [
            islandActor.connect('enter-event', () => {
                this._cancelHide();
                return Clutter.EVENT_PROPAGATE;
            }),
            islandActor.connect('leave-event', () => {
                if (this._active() && !this._pointerInTopChrome())
                    this._scheduleHide();
                return Clutter.EVENT_PROPAGATE;
            }),
            // An alert opens (or closes) the island: down while it shows, parked again once it is closed.
            islandActor.connect('notify::height', () => this._islandResized()),
        ];
    }

    _disconnectIslandHover() {
        if (this._watchedIslandActor && alive(this._watchedIslandActor)) {
            for (const id of this._islandSigs) {
                try { this._watchedIslandActor.disconnect(id); } catch (_e) {}
            }
        }
        this._islandSigs = [];
        this._watchedIslandActor = null;
    }

    /** Whether the island shows more than its closed pill (an alert, a peek, an open page). */
    _islandAlerting(ctrl = findIslandController()) {
        const shown = ctrl?._presentation;
        return Boolean(shown) && shown !== 'compact';
    }

    /** The parked island grew into an alert, or shrank back: bring it down whole, or park it again. */
    _islandResized() {
        const island = this._watchedIslandActor;
        if (!this._inFullscreen) {
            this._islandParked = false;
            this._islandDownForAlert = false;
            return;
        }
        if (!this._islandParked || !island || !alive(island))
            return;
        const alerting = this._islandAlerting();
        if (alerting === Boolean(this._islandDownForAlert))
            return;
        this._islandDownForAlert = alerting;
        const hideOffset = -Math.max(island.height + 16, (Main.panel.height || 32) + 16);
        island.remove_all_transitions();
        island.visible = true;
        island.ease({
            translation_y: alerting ? 0 : hideOffset,
            opacity: alerting ? 255 : 0,
            duration: SLIDE_MS,
            mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
        });
    }

    /**
     * Drives Dynamic Island smoothly alongside the top bar.
     * Safeguarded against async controller build (when `ctrl._island` is not constructed yet).
     */
    _driveIsland(parked, animate = true) {
        const ctrl = findIslandController();
        if (!ctrl)
            return;
        if (!ctrl._island) {
            // Dynamic Island builds incrementally on idle frames; retry gently once ready
            if (parked !== null && !this._retryId) {
                this._retryId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 120, () => {
                    this._retryId = 0;
                    this._sync();
                    return GLib.SOURCE_REMOVE;
                });
            }
            return;
        }
        const island = ctrl._island;
        this._bindIslandHover(island);
        // setSlidAway() -> sharebyhand _syncFullscreen() snaps translation_y to 0 (alerts-over-fullscreen
        // is on), so remember where the island is and slide from there instead of jumping.
        const fromY = alive(island) ? island.translation_y : 0;
        const fromOp = alive(island) ? island.opacity : 255;

        try {
            if (typeof ctrl.setSlidAway === 'function')
                ctrl.setSlidAway(parked);
        } catch (e) {
            console.warn(`typhon-window-controls setSlidAway guard: ${e.message}`);
        }

        if (!alive(island))
            return;

        island.remove_all_transitions();
        if (parked === null) {
            this._islandParked = false;
            this._islandDownForAlert = false;
            island.translation_y = 0;
            island.opacity = 255;
            return;
        }

        // Over a full-screen app the island is parked up (see `_islandAlerting`), but an alert it is showing must
        // come down whole: parked by its closed size, a taller alert would hang half above the screen.
        this._islandParked = parked === true;
        this._islandDownForAlert = parked === true && this._islandAlerting(ctrl);
        const hideOffset = -Math.max(island.height + 16, (Main.panel.height || 32) + 16);
        const alerting = parked && this._islandAlerting(ctrl);
        const targetY = parked && !alerting ? hideOffset : 0;
        const targetOp = parked && !alerting ? 0 : 255;
        island.visible = true;

        if (animate) {
            island.translation_y = fromY;
            island.opacity = fromOp;
            island.ease({
                translation_y: targetY,
                opacity: targetOp,
                duration: SLIDE_MS,
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
            });
        } else {
            island.translation_y = targetY;
            island.opacity = targetOp;
        }
    }

    // macOS shows an opaque menu bar when it slides back in over a fullscreen app;
    // a transparent panel makes its icons collide with the app's own top-left controls.
    // blur-my-shell and the theme keep rewriting Main.panel's own style, so instead of
    // styling the panel we put a separate opaque actor directly beneath panelBox and
    // bind its translation/opacity/visibility to panelBox so it slides with it.
    _solid(on) {
        const panelBox = Main.layoutManager.panelBox;
        if (!on) {
            for (const b of this._solidBinds ?? []) {
                try { b.unbind(); } catch (_e) { /* already gone */ }
            }
            this._solidBinds = null;
            if (this._solidBg) {
                try { this._solidBg.destroy(); } catch (_e) { /* already gone */ }
                this._solidBg = null;
            }
            return;
        }
        if (!alive(panelBox))
            return;
        const mon = Main.layoutManager.primaryMonitor;
        if (!mon)
            return;
        const barH = Math.max(panelBox.height || 0, Main.panel?.height || 32);
        if (alive(this._solidBg)) {
            this._solidBg.set_position(mon.x, mon.y);
            this._solidBg.set_size(mon.width, barH);
            return;
        }
        const bg = new St.Widget({
            name: 'typhon-fullscreen-bar-bg',
            style: 'background-color: rgb(28, 28, 30);',
            reactive: false,
            x: mon.x, y: mon.y, width: mon.width, height: barH,
        });
        Main.layoutManager.uiGroup.insert_child_below(bg, panelBox);
        const F = GObject.BindingFlags.SYNC_CREATE;
        this._solidBinds = ['translation-y', 'opacity', 'visible'].map(
            prop => panelBox.bind_property(prop, bg, prop, F));
        this._solidBg = bg;
    }

    _sync() {
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        const active = this._active();
        if (active !== this._wasActive) {
            log(`typhon-autohide: fullscreen ${active ? 'on -> bar + island parked' : 'off -> bar + island shown, state reset'}`);
            this._wasActive = active;
        }
        if (!active) {
            this._cancelHide();
            this._cancelDwell();
            this._stopPoll();
            this._removeStrip();
            this._revealed = false;
            panelBox.remove_all_transitions?.();
            Main.panel.remove_all_transitions();
            panelBox.translation_y = 0;
            Main.panel.translation_y = 0;
            panelBox.opacity = 255;
            Main.panel.opacity = 255;
            if (!panelBox.visible)
                panelBox.visible = true;
            if (!Main.panel.visible)
                Main.panel.visible = true;
            this._solid(false);
            this._driveIsland(null, false);
            return;
        }
        this._solid(true);

        if (FULLSCREEN_BAR_ALWAYS) {
            // The solid backing sits right under the bar, which is above the island: put it under the
            // island too, or it covers the Dynamic Island.
            const island = findIslandController()?._island;
            const bg = this._solidBg;
            if (bg && alive(island) && island.get_parent() === bg.get_parent())
                bg.get_parent().set_child_below_sibling(bg, island);
            this._cancelHide();
            this._cancelDwell();
            this._stopPoll();
            this._removeStrip();
            this._revealed = true;
            panelBox.remove_all_transitions?.();
            Main.panel.remove_all_transitions();
            if (!panelBox.visible)
                panelBox.visible = true;
            if (!Main.panel.visible)
                Main.panel.visible = true;
            panelBox.translation_y = 0;
            Main.panel.translation_y = 0;
            panelBox.opacity = 255;
            Main.panel.opacity = 255;
            this._driveIsland(false, false);
            return;
        }

        // Keep panelBox/panel laid out so status indicators & menus remain functional when slid down,
        // but park completely off-screen (0% visible) when unrevealed!
        if (!panelBox.visible)
            panelBox.visible = true;
        if (!Main.panel.visible)
            Main.panel.visible = true;

        this._ensureStrip(this._monitor());
        const barH = Math.max(panelBox.height || 0, Main.panel.height || 32);
        if (!this._revealed) {
            panelBox.translation_y = -barH - 4;
            panelBox.opacity = 0;
            Main.panel.translation_y = 0;
            this._driveIsland(true, false);
        } else {
            panelBox.translation_y = 0;
            panelBox.opacity = 255;
            this._driveIsland(false, false);
            this._startPoll();
        }
    }

    _ensureStrip(mon) {
        if (!mon)
            return;
        if (!this._strip) {
            this._strip = new Clutter.Actor({
                reactive: true,
                name: 'typhon-topbar-reveal',
                opacity: 0,
            });
            // Reveal only after the pointer rests at the very top (y <= 2px) for REVEAL_DWELL_MS.
            this._strip.connect('enter-event', () => {
                this._cancelHide();
                if (!this._revealed)
                    this._startDwell();
                return Clutter.EVENT_PROPAGATE;
            });
            this._strip.connect('motion-event', () => {
                this._cancelHide();
                if (!this._revealed)
                    this._startDwell();
                return Clutter.EVENT_PROPAGATE;
            });
            this._strip.connect('leave-event', () => {
                if (!this._revealed)
                    this._cancelDwell();
                return Clutter.EVENT_PROPAGATE;
            });
            Main.layoutManager.addChrome(this._strip, {
                affectsStruts: false,
                trackFullscreen: false,
            });
        }
        this._strip.set_position(mon.x, mon.y);
        this._strip.set_size(mon.width, REVEAL_STRIP_PX);
        if (this._strip.get_parent() === Main.layoutManager.uiGroup)
            Main.layoutManager.uiGroup.set_child_above_sibling(this._strip, null);
    }

    _removeStrip() {
        if (!this._strip)
            return;
        try { Main.layoutManager.removeChrome(this._strip); } catch (_e) {}
        try { this._strip.destroy(); } catch (_e) {}
        this._strip = null;
    }

    _startDwell() {
        if (this._dwellId || !REVEAL_BAR_ON_HOVER)
            return;
        this._dwellId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, REVEAL_DWELL_MS, () => {
            this._dwellId = 0;
            const mon = this._monitor();
            if (!mon || this._revealed || !this._active())
                return GLib.SOURCE_REMOVE;
            const [px, py] = global.get_pointer();
            if (px >= mon.x && px < mon.x + mon.width && py <= mon.y + REVEAL_STRIP_PX - 1)
                this._reveal();
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancelDwell() {
        if (this._dwellId) {
            GLib.Source.remove(this._dwellId);
            this._dwellId = 0;
        }
    }

    // While revealed, check the pointer every POINTER_POLL_MS: outside the bar/island and no
    // panel menu open -> schedule the hide (once); back inside -> cancel it. Runs only while
    // revealed, so it costs nothing in normal (windowed) use.
    _startPoll() {
        if (this._pollId)
            return;
        this._pollId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POINTER_POLL_MS, () => {
            if (!this._revealed) {
                this._pollId = 0;
                return GLib.SOURCE_REMOVE;
            }
            if (!this._active()) {
                this._pollId = 0;
                this._sync();
                return GLib.SOURCE_REMOVE;
            }
            if (this._menuOpen() || this._pointerInTopChrome())
                this._cancelHide();
            else if (!this._hideId)
                this._scheduleHide('pointer left top chrome');
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stopPoll() {
        if (this._pollId) {
            GLib.Source.remove(this._pollId);
            this._pollId = 0;
        }
    }

    _reveal() {
        this._cancelDwell();
        if (!this._revealed)
            log('typhon-autohide: reveal (pointer at top edge)');
        this._revealed = true;
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        if (!panelBox.visible)
            panelBox.visible = true;
        if (!Main.panel.visible)
            Main.panel.visible = true;
        if (panelBox.get_parent() === Main.layoutManager.uiGroup)
            Main.layoutManager.uiGroup.set_child_above_sibling(panelBox, null);

        panelBox.remove_all_transitions?.();
        panelBox.ease({
            translation_y: 0,
            opacity: 255,
            duration: SLIDE_MS,
            mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
        });
        this._driveIsland(false, true);
        this._startPoll();
    }

    _hide() {
        this._hideId = 0;
        // Fullscreen ended meanwhile: never hide anything in a windowed desktop.
        if (!this._active()) {
            this._sync();
            return GLib.SOURCE_REMOVE;
        }
        // Pointer came back (or a panel menu is open): stay; the poll schedules again later.
        if (this._pointerInTopChrome() || this._menuOpen())
            return GLib.SOURCE_REMOVE;
        log('typhon-autohide: hide (slide bar + island up)');
        this._stopPoll();
        this._revealed = false;
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        const barH = Math.max(panelBox.height || 0, Main.panel.height || 32);
        panelBox.remove_all_transitions?.();
        panelBox.ease({
            translation_y: -barH - 4,
            opacity: 0,
            duration: SLIDE_MS,
            mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
        });
        this._driveIsland(true, true);
        return GLib.SOURCE_REMOVE;
    }

    _scheduleHide(reason = 'leave-event') {
        if (FULLSCREEN_BAR_ALWAYS)
            return;
        if (!this._revealed)
            return;
        const had = Boolean(this._hideId);
        this._cancelHide();
        if (!had)
            log(`typhon-autohide: hide scheduled in ${HIDE_DELAY_MS}ms (${reason})`);
        this._hideId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HIDE_DELAY_MS, () => this._hide());
    }

    _cancelHide() {
        if (this._hideId) {
            GLib.Source.remove(this._hideId);
            this._hideId = 0;
        }
    }
}

export class MacOSWindowControls {
    constructor({shouldSkip = shouldSkipDefault} = {}) {
        this._shouldSkip = shouldSkip;
        this._entries = new Map();
        this._logged = new WeakSet(); // windows already written to the journal once
        this._sigs = [];
        this._settings = null;
        this._prevLayout = null;
        this._topBar = null;
        this._timers = new Set();
        this._barRevealed = false;
        this._fsKeepId = 0;
        this._iface = null;
        this._dark = true;
    }

    enable() {
        // Only one live controller per shell: a leaked older instance would draw a second,
        // stacked set of dots on every window.
        const prev = globalThis.__typhonWindowControls;
        if (prev && prev !== this) {
            try { prev.disable(); } catch (_e) {}
        }
        globalThis.__typhonWindowControls = this;
        this._logged = new WeakSet(); // enable = full rescan: every open window logs once again

        this._settings = new Gio.Settings({schema_id: WM_SCHEMA});
        const current = this._settings.get_string('button-layout');
        this._prevLayout = current && current !== HIDE_BUTTONS_LAYOUT ? current : DEFAULT_LAYOUT;
        this._settings.set_string('button-layout', HIDE_BUTTONS_LAYOUT);

        // Light / dark appearance decides the inactive grey (#DDDDDD vs #4D4D52).
        try {
            this._iface = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
            this._dark = this._iface.get_string('color-scheme') === 'prefer-dark';
            this._sigs.push([this._iface, this._iface.connect('changed::color-scheme', () => {
                this._dark = this._iface?.get_string('color-scheme') === 'prefer-dark';
                this._syncAll();
            })]);
        } catch (_e) {
            this._iface = null;
            this._dark = true;
        }

        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        const themeCtx = St.ThemeContext.get_for_stage(global.stage);
        this._sigs.push(
            [global.display, global.display.connect('window-created', (_d, w) => this._track(w))],
            [global.window_manager, global.window_manager.connect('map', (_wm, actor) => {
                if (actor?.meta_window)
                    this._track(actor.meta_window);
            })],
            [global.display, global.display.connect('restacked', () => this._syncAll())],
            [global.display, global.display.connect('notify::focus-window', () => this._syncAll())],
            // An app can change the colour behind the dots with no focus or size change (Claude's sidebar
            // toggle turns that corner from #242424 to #1f1f1f), so read it again right after any click or
            // key, and every 1.5 s as a safety net.
            [global.stage, global.stage.connect('captured-event', (_a, ev) => {
                const t = ev.type();
                if (t === Clutter.EventType.BUTTON_RELEASE || t === Clutter.EventType.KEY_RELEASE)
                    this._resampleFocused(60, 3);
                return Clutter.EVENT_PROPAGATE;
            })],
            [global.display, global.display.connect('in-fullscreen-changed', () => this._syncAll())],
            // UI scale change: every dot is re-sized / re-positioned in _syncEntry.
            [themeCtx, themeCtx.connect('notify::scale-factor', () => this._syncAll())],
            // Fullscreen: the dots follow the top bar when it slides down (macOS title-bar reveal).
            [panelBox, panelBox.connect('notify::translation-y', () => this._onBarMoved())],
            [panelBox, panelBox.connect('notify::opacity', () => this._onBarMoved())]
        );
        for (const actor of global.get_window_actors()) {
            if (actor.meta_window)
                this._track(actor.meta_window);
        }

        this._timers.add(GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1500, () => {
            this._resampleFocused(30, 1);
            return GLib.SOURCE_CONTINUE;
        }));

        this._topBar = new FullscreenTopBar();
        this._topBar.enable();
        log('typhon-window-controls: enabled (absolute-positioned 12px dots + real tiling popover + fullscreen slide)');
    }

    disable() {
        for (const [obj, id] of this._sigs) {
            try { obj.disconnect(id); } catch (_e) {}
        }
        this._sigs = [];
        for (const id of this._timers) {
            try { GLib.Source.remove(id); } catch (_e) {}
        }
        this._timers.clear();
        this._stopFsKeep();

        for (const w of [...this._entries.keys()])
            this._untrack(w);

        this._topBar?.disable();
        this._topBar = null;

        if (this._settings && this._prevLayout !== null)
            this._settings.set_string('button-layout', this._prevLayout);
        this._settings = null;
        this._prevLayout = null;
        this._iface = null;
        if (globalThis.__typhonWindowControls === this)
            delete globalThis.__typhonWindowControls;
        log('typhon-window-controls: disabled');
    }

    /** One-shot timer that is cleaned up on disable(). */
    _later(ms, fn) {
        const id = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._timers.delete(id);
            try { fn(); } catch (e) { console.warn(`typhon-window-controls timer: ${e.message}`); }
            return GLib.SOURCE_REMOVE;
        });
        this._timers.add(id);
        return id;
    }

    _track(w) {
        if (!w || this._entries.has(w))
            return;
        this._logWindowOnce(w);
        if (w.get_window_type() !== Meta.WindowType.NORMAL)
            return;
        const actor = w.get_compositor_private();
        if (!actor || !alive(actor))
            return;

        const entry = this._build(w, actor);
        this._entries.set(w, entry);
        this._syncEntry(entry);
    }

    _maskSpec(w) {
        const cls = wmClassOf(w);
        const app = (w.get_gtk_application_id?.() || '').toLowerCase();
        return CUSTOM_TITLEBAR_MASKS[cls] ?? CUSTOM_TITLEBAR_MASKS[app] ?? null;
    }

    /** Where the first dot goes for this window, or null to not decorate it. */
    _placementFor(w) {
        const cls = wmClassOf(w);
        const app = (w.get_gtk_application_id?.() || '').toLowerCase();
        const spec = PLACEMENT[cls] ?? PLACEMENT[app] ?? null;
        if (!spec) {
            if (hasServerFrame(w)) {
                if (!_ssdHintLogged) {
                    _ssdHintLogged = true;
                    log('typhon-window-controls: X11 server-side frame (mac-titlebars-frame) -> its own GTK titlebuttons ' +
                        'must be hidden by ~/.config/macos-unified-buttons/controls.css (TYPHON-WC block), ' +
                        'otherwise a second 18px cluster shows under the 12px dots');
                }
                // centre the 12px dots on the frame's 36px headerbar
                const y = Math.round(SSD_HEADER_H / 2 - DOT / 2);
                return {x: LEFT, y, yMax: y};
            }
            // A GTK app's own headerbar: centred on it, where GTK keeps the invisible buttons' room.
            if (app)
                return {x: LEFT, y: GTK_TOP, yMax: GTK_TOP};
            return {x: LEFT, y: TOP, yMax: TOP};
        }
        if (spec.skip)
            return null;
        if (spec.chrome)
            return this._chromePlacement(w, spec.chrome);
        return {x: spec.x ?? LEFT, y: spec.y ?? TOP, yMax: spec.yMax ?? spec.y ?? TOP};
    }

    /**
     * Chrome/Chromium: system title bar (pref off, or a real server-side / GTK frame)
     * -> standard 13/14 spot. Custom tab strip (CSD) -> flush left (x = 8), centred on
     * the 34px tab row; logs once per profile that "Use system title bar" is the real fix.
     */
    _chromePlacement(w, configDir) {
        let systemBar = false;
        try {
            if (isDecorated(w) && !isCsd(w))
                systemBar = true;
        } catch (_e) {}
        if (!systemBar && !chromeUsesCustomFrame(configDir))
            systemBar = true;
        if (systemBar)
            return CHROME_TITLEBAR;
        if (!_chromeHintLogged.has(configDir)) {
            _chromeHintLogged.add(configDir);
            log(`typhon-window-controls: ${configDir} dùng tab strip tự vẽ (CSD) -> chấm đặt sát mép trái ` +
                `x=${CHROME_TABSTRIP.x}, tâm y=${CHROME_TAB_ROW_H / 2}. Giải pháp tốt nhất: bật ` +
                '"Use system title bar and borders" (chrome://settings/appearance) để chấm có hàng tiêu đề riêng, không đè tab.');
        }
        return CHROME_TABSTRIP;
    }

    /** One journal line per window (real numbers for tuning PLACEMENT / masks). */
    _logWindowOnce(w) {
        if (!w || this._logged.has(w))
            return;
        let f;
        try {
            f = w.get_frame_rect();
        } catch (_e) {
            return;
        }
        if (!f || f.width <= 0 || f.height <= 0)
            return; // not laid out yet: the next map / sync logs it with real numbers
        this._logged.add(w);
        try {
            const title = (w.get_title?.() || '').replace(/\s+/g, ' ').slice(0, 120);
            log(`typhon-window-controls: win class=${w.get_wm_class?.() || ''} app=${appIdOf(w) || w.get_gtk_application_id?.() || ''} ` +
                `title=${title} frame=${f.x},${f.y},${f.width},${f.height} csd=${isCsd(w)} decorated=${isDecorated(w)}`);
        } catch (e) {
            console.warn(`typhon-window-controls log: ${e.message}`);
        }
    }

    /** SINGLE_MAIN_WINDOW_APPS (Zalo): substring match on class / GTK id / sandboxed id. */
    _isSingleMainApp(w) {
        const ids = [wmClassOf(w), (w.get_gtk_application_id?.() || '').toLowerCase(),
            (w.get_sandboxed_app_id?.() || '').toLowerCase()].join(' ');
        return SINGLE_MAIN_WINDOW_APPS.some(s => ids.includes(s));
    }

    /** For SINGLE_MAIN_WINDOW_APPS: only the largest window (> 400x300) of the class gets dots. */
    _isMainOfClass(entry) {
        const w = entry.w;
        if (!this._isSingleMainApp(w))
            return true;
        const f = w.get_frame_rect();
        if (f.width <= MAIN_MIN_W || f.height <= MAIN_MIN_H)
            return false;
        const cls = wmClassOf(w);
        const area = f.width * f.height;
        for (const other of this._entries.values()) {
            const o = other.w;
            if (other === entry || o.minimized)
                continue;
            if (cls !== '' ? wmClassOf(o) !== cls : !this._isSingleMainApp(o))
                continue;
            let of;
            try {
                of = o.get_frame_rect();
            } catch (_e) {
                continue;
            }
            if (of.width <= MAIN_MIN_W || of.height <= MAIN_MIN_H)
                continue;
            const oArea = of.width * of.height;
            if (oArea > area || (oArea === area && o.get_stable_sequence() < w.get_stable_sequence()))
                return false;
        }
        return true;
    }

    /**
     * Extra y (logical px, unscaled by sf) so the dots of a window flush with the top-left
     * corner (left monitor edge + work-area top) never sit inside the panel band. Windows
     * with a known mask / placement (Claude etc.) are left alone.
     */
    _cornerShiftY(w, frame, topY, sf) {
        try {
            const mon = global.display.get_monitor_geometry(w.get_monitor());
            const wa = this._workArea(w);
            const atLeft = Math.abs(frame.x - mon.x) <= CORNER_SLACK;
            const atTop = frame.y <= wa.y + CORNER_SLACK;
            if (!atLeft || !atTop)
                return 0;
            // Panel bottom in stage coords: the work-area top, or the visible panel actor
            // on this monitor (covers an overlaid / not-yet-strutted bar), whichever is lower.
            let panelBottom = wa.y > mon.y ? wa.y : mon.y;
            const panelBox = Main.layoutManager.panelBox ?? Main.panel;
            if (w.get_monitor() === Main.layoutManager.primaryIndex && panelBox?.visible && panelBox.opacity > 0) {
                const [, py] = panelBox.get_transformed_position();
                const ph = panelBox.height || Main.panel.height || PANEL_FALLBACK_H * sf;
                const bottom = Math.round(py + ph);
                if (bottom > mon.y)
                    panelBottom = Math.max(panelBottom, bottom);
            }
            const dotTop = frame.y + topY * sf;
            const want = panelBottom + PANEL_CLEARANCE * sf;
            return dotTop < want ? Math.ceil((want - dotTop) / sf) : 0;
        } catch (_e) {
            return 0;
        }
    }

    /**
     * Only real top-level app windows get dots. Electron apps such as Zalo open extra
     * frameless child windows (transient / skip-taskbar / tiny popups); decorating
     * those stacked a second and third set of dots on top of the main window's set.
     */
    _eligible(w) {
        try {
            if (w.get_window_type() !== Meta.WindowType.NORMAL)
                return false;
            if (w.get_transient_for?.())
                return false;
            if (w.is_skip_taskbar?.())
                return false;
            const f = w.get_frame_rect();
            if (f.width < 160 || f.height < 100)
                return false;
            // Floating always-on-top Picture-in-Picture / mini call windows (e.g. Meet PiP, YouTube PiP)
            // have their own compact header controls and must not be covered by macOS traffic lights.
            if (w.is_above?.() && f.width < 600)
                return false;
            // fixed-size small popups (pickers, mini players, login boxes)
            if (w.allows_resize && !w.allows_resize() && f.width < 560 && f.height < 560)
                return false;
        } catch (_e) {
            return false;
        }
        return true;
    }

    /**
     * Same app, another eligible window covering this window's dot corner, and that
     * window is the "main" one (bigger, or older when equal): this window gets no dots,
     * so one app never shows two overlapping clusters.
     */
    _shadowed(entry) {
        const w = entry.w;
        const pid = w.get_pid?.() ?? 0;
        const cls = wmClassOf(w);
        const f = w.get_frame_rect();
        const zone = {x: f.x, y: f.y, width: 2 * LEFT + GROUP_W, height: TOP + DOT + 12};
        const area = f.width * f.height;
        const ws = w.get_workspace?.() ?? null;
        for (const other of this._entries.values()) {
            const o = other.w;
            if (other === entry || o.minimized)
                continue;
            const opid = o.get_pid?.() ?? 0;
            const of = o.get_frame_rect();
            // Same app (pid, else wm_class) OR an identical frame of the same wm_class
            // (e.g. two Electron 'Report' windows window:34 / window:35 at 178,72 1180x816).
            const sameFrame = cls !== '' && wmClassOf(o) === cls &&
                Math.abs(of.x - f.x) <= 2 && Math.abs(of.y - f.y) <= 2 &&
                Math.abs(of.width - f.width) <= 2 && Math.abs(of.height - f.height) <= 2;
            const same = sameFrame || (pid > 0 ? opid === pid : cls !== '' && wmClassOf(o) === cls);
            if (!same || !this._eligible(o))
                continue;
            const ows = o.get_workspace?.() ?? null;
            if (ws && ows && ws !== ows)
                continue;
            if (!rectsIntersect(zone, of))
                continue;
            // Only a window actually stacked ABOVE `w` can shadow `w`'s traffic-light corner.
            // A floating/detached tab window (e.g. Chrome detached tab) on top of a larger main
            // window must always keep its own red/yellow/green dots.
            if (!this._isAbove(o, w))
                continue;
            const oArea = of.width * of.height;
            if (sameFrame || oArea >= area)
                return true;
        }
        return false;
    }

    /** Is window `a` stacked above window `b`? (fallback: older stable sequence wins) */
    _isAbove(a, b) {
        try {
            const sorted = global.display.sort_windows_by_stacking([a, b]);
            if (sorted?.length === 2)
                return sorted[1] === a;
        } catch (_e) {}
        return a.get_stable_sequence() < b.get_stable_sequence();
    }

    /** Is the panel slid down over a fullscreen primary monitor right now? */
    _barRevealedNow() {
        const mon = Main.layoutManager.primaryMonitor;
        if (!mon?.inFullscreen || Main.overview.visible)
            return false;
        const panelBox = Main.layoutManager.panelBox ?? Main.panel;
        const h = panelBox.height || Main.panel.height || 32;
        return panelBox.visible && panelBox.opacity > 128 && panelBox.translation_y > -h / 2;
    }

    _onBarMoved() {
        const now = this._barRevealedNow();
        if (now === this._barRevealed)
            return;
        this._barRevealed = now;
        if (!now)
            this._startFsKeep();
        this._syncAll();
    }

    /** Pointer inside the top-left dot zone of a fullscreen window (kept revealed while there). */
    _pointerInFsZone(entry) {
        const w = entry.w;
        if (!w.fullscreen)
            return false;
        const f = w.get_frame_rect();
        const [px, py] = global.get_pointer();
        const spec = entry.maskSpec;
        const zw = Math.max(2 * LEFT + GROUP_W + 8, spec?.w ?? 0);
        const zh = (Main.panel.height || 32) + Math.max(TOP + DOT + 14, spec?.h ?? 0);
        return px >= f.x && px <= f.x + zw && py >= f.y && py <= f.y + zh;
    }

    /** After the bar slid up, keep fullscreen dots down while the pointer is on them. */
    _startFsKeep() {
        this._stopFsKeep();
        const anyKept = () => [...this._entries.values()].some(e => e.fsKeep);
        for (const e of this._entries.values())
            e.fsKeep = this._pointerInFsZone(e) || Boolean(e.menu);
        if (!anyKept())
            return;
        this._fsKeepId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 150, () => {
            let changed = false;
            for (const e of this._entries.values()) {
                if (!e.fsKeep)
                    continue;
                const keep = this._pointerInFsZone(e) || Boolean(e.menu);
                if (!keep) {
                    e.fsKeep = false;
                    changed = true;
                }
            }
            if (changed)
                this._syncAll();
            if (this._barRevealed || !anyKept()) {
                this._fsKeepId = 0;
                for (const e of this._entries.values())
                    e.fsKeep = false;
                return GLib.SOURCE_REMOVE;
            }
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stopFsKeep() {
        if (this._fsKeepId) {
            GLib.Source.remove(this._fsKeepId);
            this._fsKeepId = 0;
        }
    }

    _build(w, actor) {
        // Clean up dots/masks orphaned on this actor by an older (leaked) instance.
        for (const child of actor.get_children()) {
            if (child.name === 'typhon-traffic-lights' || child.name === 'typhon-tl-mask') {
                try { child.destroy(); } catch (_e) {}
            }
        }

        // ROOT CAUSE of the overlapping dots: the old container was an St.BoxLayout whose
        // child positions came from CSS spacing + each child's natural size. Any style or
        // size disagreement (theme CSS on StButton, scale rounding) let the layout squeeze
        // the three 12px children into a 52px box, so they slid on top of each other.
        // Now: a plain St.Widget with NO layout manager; every dot gets an explicit size
        // and an absolute x = i * (DOT + GAP), recomputed on every sync.
        const box = new St.Widget({
            name: 'typhon-traffic-lights',
            reactive: false,
            can_focus: false,
            x_expand: false,
            y_expand: false,
        });

        const lights = {};
        Object.entries(LIGHTS).forEach(([role, def], index) => {
            const area = new St.DrawingArea({
                reactive: true,
                track_hover: false,
                can_focus: false,
                x_expand: false,
                y_expand: false,
                style: BARE_BUTTON_STYLE,
            });
            const state = {kind: null, inward: false, plus: false, ink: def.ink, fill: hexRgba(def.colour), edge: hexRgba(def.border)};
            area.connect('repaint', a => {
                const cr = a.get_context();
                try {
                    fitContext(a, cr, DOT, DOT);
                    drawLight(cr, state);
                } finally {
                    cr.$dispose();
                }
            });
            box.add_child(area);
            // `btn` kept as the name of the reactive dot actor (popover anchor etc.).
            lights[role] = {btn: area, area, state, def, index, hover: false, pressed: false, enabled: true};
        });

        const entry = {
            w,
            actor,
            box,
            lights,
            sf: 0,
            leftMask: null,
            rightMask: null,
            maskSpec: null,
            pressHoldId: 0,
            hoverHoldId: 0,
            groupHover: false,
            groupLeaveId: 0,
            hoverArmed: true,
            menu: null,
            wsigs: [],
            skipped: undefined,
            fsKeep: false,
            alt: false,         // Option/Alt currently held while the group is hovered
            altPollId: 0,
            altClick: false,    // green pressed with Alt: release = zoom (maximize toggle)
        };

        // Exact circular hit area: hover/press only count inside the 12px circle.
        const inCircle = (a, event) => {
            try {
                const [sx, sy] = event.get_coords();
                const [ok, lx, ly] = a.transform_stage_point(sx, sy);
                if (!ok)
                    return false;
                const r = a.width / 2;
                return (lx - r) ** 2 + (ly - r) ** 2 <= (r + 0.5) ** 2;
            } catch (_e) {
                return false;
            }
        };

        for (const [role, light] of Object.entries(lights)) {
            const a = light.area;
            const setHover = inside => {
                if (light.hover === inside)
                    return;
                light.hover = inside;
                if (!inside && light.pressed && !entry.pressHoldId)
                    light.pressed = false;
                this._onDotHover(entry, role);
            };
            a.connect('enter-event', (_a, ev) => {
                setHover(inCircle(a, ev));
                return Clutter.EVENT_PROPAGATE;
            });
            a.connect('motion-event', (_a, ev) => {
                setHover(inCircle(a, ev));
                return Clutter.EVENT_PROPAGATE;
            });
            a.connect('leave-event', () => {
                setHover(false);
                return Clutter.EVENT_PROPAGATE;
            });
            a.connect('button-press-event', (_a, ev) => {
                if (ev.get_button() !== 1 || !inCircle(a, ev) || !light.enabled)
                    return Clutter.EVENT_STOP;
                setHover(true);
                this._onDotPress(entry, role);
                return Clutter.EVENT_STOP;
            });
            a.connect('button-release-event', (_a, ev) => {
                if (ev.get_button() !== 1)
                    return Clutter.EVENT_STOP;
                let coords = null;
                try {
                    coords = ev.get_coords();
                } catch (_e) {}
                this._onDotRelease(entry, role, inCircle(a, ev), coords);
                return Clutter.EVENT_STOP;
            });
        }

        entry.wsigs = [
            w.connect('position-changed', () => this._syncAll()),
            w.connect('size-changed', () => this._syncAll()),
            w.connect('notify::fullscreen', () => this._syncEntry(entry)),
            w.connect('notify::maximized-horizontally', () => this._syncEntry(entry)),
            w.connect('notify::maximized-vertically', () => this._syncEntry(entry)),
            w.connect('notify::minimized', () => this._syncAll()),
            w.connect('notify::appears-focused', () => this._refreshVisuals(entry)),
            w.connect('notify::wm-class', () => this._syncEntry(entry)),
            w.connect('workspace-changed', () => this._syncAll()),
            w.connect('unmanaging', () => this._untrack(w)),
        ];

        actor.add_child(box);
        return entry;
    }

    _onDotHover(entry, role) {
        const green = entry.lights.maximize;
        if (role === 'maximize') {
            if (green.hover && !entry.menu && !green.pressed && entry.hoverArmed) {
                // Hover-hold (>= HOVER_HOLD_MS) opens the tiling popover (macOS).
                this._cancelHoverHold(entry);
                entry.hoverHoldId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HOVER_HOLD_MS, () => {
                    entry.hoverHoldId = 0;
                    if (this._entries.get(entry.w) === entry && green.hover && !entry.menu && !altHeld())
                        this._openMenu(entry, 'hover');
                    return GLib.SOURCE_REMOVE;
                });
            } else if (!green.hover) {
                // Re-arm hover-open only after the pointer has really left the dot,
                // so closing the popover over the dot does not instantly reopen it.
                entry.hoverArmed = true;
                this._cancelHoverHold(entry);
            }
        }
        this._updateGroupHover(entry);
    }

    _onDotPress(entry, role) {
        const light = entry.lights[role];
        light.pressed = true;
        if (role === 'maximize') {
            this._cancelHoverHold(entry);
            this._cancelPressHold(entry);
            // Option/Alt-click: zoom (maximize / restore) on release, no popover.
            entry.altClick = altHeld();
            if (entry.altClick) {
                this._refreshVisuals(entry);
                return;
            }
            // Press-hold (>= PRESS_HOLD_MS) opens the popover; a quick click toggles full screen.
            entry.pressHoldId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, PRESS_HOLD_MS, () => {
                entry.pressHoldId = 0;
                light.pressed = false;
                if (this._entries.get(entry.w) !== entry)
                    return GLib.SOURCE_REMOVE;
                this._refreshVisuals(entry);
                this._openMenu(entry, 'press');
                return GLib.SOURCE_REMOVE;
            });
        }
        this._refreshVisuals(entry);
    }

    _onDotRelease(entry, role, inside, coords = null) {
        const light = entry.lights[role];
        const wasPressed = light.pressed;
        light.pressed = false;
        const w = entry.w;
        if (role === 'maximize') {
            if (entry.altClick) {
                entry.altClick = false;
                if (wasPressed && inside)
                    this._toggleMaximize(w);
            } else if (entry.pressHoldId) {
                this._cancelPressHold(entry);
                if (entry.menu)
                    entry.menu.close('dot-click');
                else if (inside)
                    this._toggleFullscreen(w);
            } else if (entry.menu && typeof entry.menu.releaseAt === 'function') {
                // Press-and-hold opened the popover while the dot held the implicit pointer
                // grab: the release lands HERE, not on the popover. Forward it (hit-test).
                let [sx, sy] = coords ?? [NaN, NaN];
                if (!Number.isFinite(sx) || !Number.isFinite(sy))
                    [sx, sy] = global.get_pointer();
                entry.menu.releaseAt(sx, sy, 'dot-implicit-grab');
            }
        } else if (wasPressed && inside && light.enabled) {
            if (role === 'close') {
                w.delete(global.get_current_time());
            } else if (role === 'minimize') {
                if (w.can_minimize?.() !== false)
                    w.minimize();
            }
        }
        this._refreshVisuals(entry);
    }

    _ensureCustomMasks(entry) {
        const spec = this._maskSpec(entry.w);
        if (!spec)
            return;
        entry.maskSpec = spec;
        if (!entry.leftMask && spec.bg && spec.bg !== 'transparent') {
            const tlRad = spec.radiusTL ? ` border-radius: ${spec.radiusTL}px 0 0 0;` : '';
            entry.leftMask = new St.Widget({
                name: 'typhon-tl-mask',
                style: `background-color: ${spec.bg};${tlRad}`,
                reactive: true,
                width: spec.w,
                height: spec.h,
            });
            entry.actor.add_child(entry.leftMask);
        }
        if (!entry.rightMask && spec.rw) {
            const trRad = spec.radiusTR ? ` border-radius: 0 ${spec.radiusTR}px 0 0;` : '';
            entry.rightMask = new St.Widget({
                name: 'typhon-tl-mask',
                style: `background-color: ${spec.rbg ?? spec.bg};${trRad}`,
                reactive: true,
                width: spec.rw,
                height: spec.rh,
            });
            entry.actor.add_child(entry.rightMask);
        }
    }

    // A mask takes the app's real title-bar colour, read from the pixels right beside it, so it blends
    // in instead of showing as a dark box (themes, focus and app updates change that colour).
    // An app repaints its title bar a little after a focus or theme change, so one early sample can
    // read the old colour. Sample again at growing delays (about 0.15, 0.4, 1, 2.5 s) and keep the last.
    _scheduleMaskSample(entry, delay = 150, tries = 4) {
        if (!entry.maskSpec || (!entry.leftMask && !entry.rightMask))
            return;
        if (entry.sampleId)
            GLib.source_remove(entry.sampleId);
        entry.sampleId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delay, () => {
            entry.sampleId = 0;
            this._sampleMasks(entry).catch(() => {}).finally(() => {
                if (tries > 1 && entry.maskSpec && !entry.sampleId)
                    this._scheduleMaskSample(entry, Math.round(delay * 2.5), tries - 1);
            });
            return GLib.SOURCE_REMOVE;
        });
    }

    _pickColor(x, y) {
        // Shell.Screenshot.pick_color is a GIO async call. GNOME's own screenshot.js promisifies it, so
        // the promise form works; if that is missing, fall back to (x, y, cancellable, callback).
        const toColor = r => {
            const c = Array.isArray(r) ? r.find(v => v && typeof v === 'object' && 'red' in v) : r;
            return c && 'red' in c ? c : null;
        };
        return new Promise(resolve => {
            let done = false;
            const finish = c => { if (!done) { done = true; resolve(c); } };
            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1500, () => { finish(null); return GLib.SOURCE_REMOVE; });
            try {
                const shot = new Shell.Screenshot();
                const px = Math.round(x), py = Math.round(y);
                let p = null;
                try { p = shot.pick_color(px, py); } catch (_e) { p = null; }
                if (p && typeof p.then === 'function') {
                    p.then(r => finish(toColor(r)), () => finish(null));
                    return;
                }
                shot.pick_color(px, py, null, (o, res) => {
                    try { finish(toColor(o.pick_color_finish(res))); } catch (_e) { finish(null); }
                });
            } catch (_e) { finish(null); }
        });
    }

    async _sampleMasks(entry) {
        const spec = entry.maskSpec;
        if (!spec || !entry.w || !entry.box?.visible)
            return;
        const f = entry.w.get_frame_rect();
        const hex = c => `#${[c.red, c.green, c.blue].map(v => v.toString(16).padStart(2, '0')).join('')}`;
        // A sample that is far from the app's known title-bar colour is the wrong pixel (the panel, the
        // wallpaper, the mask itself), not a theme change: a dark box on a lighter title bar is exactly
        // the bug this guards against. Themes shift the colour a little, so allow a small difference.
        const near = (c, fallback) => {
            const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(fallback || '');
            if (!m)
                return true;
            return [c.red, c.green, c.blue].every((v, i) => Math.abs(v - parseInt(m[i + 1], 16)) <= 24);
        };
        const apply = async (mask, x, y, radius, fallback) => {
            if (!alive(mask))
                return;
            // The top edge is plain title bar in every app (icons sit lower); a second sample lower
            // down only confirms it, and a mismatch (gradient, icon) keeps the top one.
            const top = await this._pickColor(x, y + 3);
            if (!alive(mask))
                return;
            const usable = top && near(top, fallback);
            // A bad read keeps the last good one (the app's colour changes between #1f1f1f and #242424
            // with focus and updates, so a fixed colour is wrong half the time); with none yet, use the
            // fallback, which sits between the two so any mismatch stays invisible.
            let col = usable ? hex(top) : (mask._typhonGood || fallback);
            if (!/^#[0-9a-f]{6}$/i.test(col || ''))
                return;
            if (usable)
                mask._typhonGood = col;
            if (mask._typhonBg !== col) {
                mask._typhonBg = col;
                mask.style = `background-color: ${col};${radius}`;
            }
        };
        if (entry.leftMask)
            await apply(entry.leftMask, f.x + spec.x + spec.w + 3, f.y + spec.y,
                spec.radiusTL ? ` border-radius: ${spec.radiusTL}px 0 0 0;` : '', spec.bg);
        if (entry.rightMask)
            await apply(entry.rightMask, f.x + f.width - spec.rx - 4, f.y + spec.ry,
                spec.radiusTR ? ` border-radius: 0 ${spec.radiusTR}px 0 0;` : '', spec.rbg);
    }

    /** Re-read the mask colour of the focused window, if it has masks on show. */
    _resampleFocused(delay, tries) {
        const fw = global.display.focus_window;
        const entry = fw ? this._entries.get(fw) : null;
        if (entry?.maskSpec && entry.maskWasVis)
            this._scheduleMaskSample(entry, delay, tries);
    }

    _syncAll() {
        for (const entry of [...this._entries.values()])
            this._syncEntry(entry);
    }

    /** Explicit size for the container and every dot, absolute x = i * (DOT + GAP). */
    _layoutDots(entry, sf) {
        if (entry.sf === sf)
            return;
        entry.sf = sf;
        entry.box.set_size(GROUP_W * sf, DOT * sf);
        for (const light of Object.values(entry.lights)) {
            if (!alive(light.area))
                continue;
            light.area.set_size(DOT * sf, DOT * sf);
            light.area.set_position(Math.round(light.index * (DOT + GAP) * sf), 0);
            light.area.set_scale(1, 1);
            light.area.queue_repaint();
        }
    }

    _syncEntry(entry) {
        const {w, actor, box, lights} = entry;
        if (!alive(actor) || !alive(box))
            return;

        this._ensureCustomMasks(entry);

        const frame = w.get_frame_rect();
        const buf = w.get_buffer_rect();
        const skipped = this._shouldSkip(w);
        entry.skipped = skipped;

        const full = Boolean(w.fullscreen);
        const ox = frame.x - buf.x;
        const oy = frame.y - buf.y;
        const sf = uiScale();
        this._layoutDots(entry, sf);
        // never inherit a transform from animations of the window actor's children
        box.set_scale(1, 1);
        box.translation_x = 0;
        box.translation_y = 0;

        // Per-app placement (PLACEMENT table); null = app is not decorated at all.
        this._logWindowOnce(w);
        const place = this._placementFor(w);
        let show = !w.minimized && !skipped && place !== null && this._eligible(w) &&
            !this._shadowed(entry) && this._isMainOfClass(entry);

        // Fullscreen on the primary monitor: like macOS, the dots slide down together with
        // the top bar (they would otherwise be hidden under it). Apps that draw their own
        // toolbar where the dots go (CUSTOM_TITLEBAR_MASKS, e.g. Claude) show no dots at all
        // in fullscreen until the bar is revealed, so the dots never sit on the app's icons.
        let barOffset = 0;
        const onPrimary = w.get_monitor() === Main.layoutManager.primaryIndex;
        // Typhon: a fullscreen app has no title bar, so the dots would sit on its content (sidebars, menus):
        // none at all in fullscreen. F11 / Super+Up / the bar's window menu leave fullscreen.
        if (show && full)
            show = false;
        if (show && full && onPrimary) {
            const revealed = this._barRevealed || entry.fsKeep || Boolean(entry.menu);
            if (revealed) {
                const panelBox = Main.layoutManager.panelBox ?? Main.panel;
                barOffset = Math.round(panelBox.height || Main.panel.height || 32);
            } else {
                // macOS: in fullscreen the traffic lights only come with the revealed menu bar,
                // for every app (an app in fullscreen has no title bar for them to sit in).
                show = false;
            }
        }

        // Custom-drawn titlebar masks: shown exactly when the dots are shown.
        const maskVis = show && Boolean(entry.maskSpec);
        if (maskVis && !entry.maskWasVis)
            this._scheduleMaskSample(entry, 250);
        entry.maskWasVis = maskVis;
        if (entry.leftMask && entry.maskSpec) {
            entry.leftMask.visible = maskVis;
            if (maskVis) {
                entry.leftMask.set_position(Math.round(ox + entry.maskSpec.x), Math.round(oy + entry.maskSpec.y + barOffset));
                if (entry.leftMask.get_parent() === actor)
                    actor.set_child_above_sibling(entry.leftMask, null);
            }
        }
        if (entry.rightMask && entry.maskSpec) {
            entry.rightMask.visible = maskVis;
            if (maskVis) {
                entry.rightMask.set_position(
                    Math.round(ox + frame.width - entry.maskSpec.rx),
                    Math.round(oy + entry.maskSpec.ry + barOffset)
                );
                if (entry.rightMask.get_parent() === actor)
                    actor.set_child_above_sibling(entry.rightMask, null);
            }
        }

        box.visible = show;
        if (show) {
            const maxed = Boolean(full || isMaximized(w));
            let topY = maxed ? place.yMax : place.y;
            // Fullscreen under an always-shown bar: no title bar left, so the dots sit just under the bar.
            if (full && FULLSCREEN_BAR_ALWAYS && !entry.maskSpec)
                topY = TOP;
            // Top-left corner guard (windowed only; known mask apps such as Claude keep
            // their tuned spot): push the cluster down below the panel band.
            if (!full && !entry.maskSpec)
                topY += this._cornerShiftY(w, frame, topY, sf);
            box.set_position(
                Math.round(ox + place.x * sf),
                Math.round(oy + topY * sf + barOffset)
            );
        } else if (entry.menu) {
            entry.menu.close('dots-hidden');
        }

        // Yellow is disabled (grey, unclickable) in fullscreen.
        // Typhon: like macOS, yellow is grey and does nothing while the window fills the screen
        // (fullscreen, or maximized by the green button).
        const filled = full || isMaximized(w);
        lights.minimize.enabled = !filled;
        if (full)
            lights.minimize.pressed = false;

        if (box.get_parent() === actor && actor.get_last_child() !== box)
            actor.set_child_above_sibling(box, null);

        this._refreshVisuals(entry);
    }

    _refreshVisuals(entry) {
        this._scheduleMaskSample(entry);
        const {w, box, lights} = entry;
        if (!alive(box))
            return;

        const full = Boolean(w.fullscreen);
        const filled = full || isMaximized(w);
        const groupHovered = entry.groupHover || Object.values(lights).some(l => l.hover) || Boolean(entry.menu);
        const focused = Boolean(w.has_focus?.() || global.display.focus_window === w || w.appears_focused);
        const grey = this._dark ? UNFOCUSED.dark : UNFOCUSED.light;
        // Option/Alt while hovering (windowed only): green shows "+" (zoom), like macOS.
        const plus = groupHovered && !full && entry.alt && !entry.menu;

        for (const [role, light] of Object.entries(lights)) {
            if (!alive(light.area))
                continue;
            const isDisabledYellow = role === 'minimize' && filled;

            let fill, edge;
            const pressedNow = light.pressed && light.hover;
            if (isDisabledYellow || (!focused && !groupHovered)) {
                // Fullscreen-disabled yellow, or unfocused window: solid macOS grey, no colour edge
                fill = hexRgba(...grey.fill);
                edge = hexRgba(...grey.edge);
            } else if (pressedNow) {
                fill = hexRgba(light.def.pressed);
                edge = hexRgba(light.def.border);
            } else {
                fill = hexRgba(light.def.colour);
                edge = hexRgba(light.def.border);
            }
            light.state.fill = fill;
            light.state.edge = edge;
            light.state.ink = pressedNow ? light.def.inkPressed : light.def.ink;

            // State-aware group hover symbols:
            // - Windowed: hovering the group shows ALL 3 symbols (×, −, outward triangles / "+" with Alt)
            // - Fullscreen: red × and green inward triangles; disabled yellow shows NO symbol
            light.state.kind = (groupHovered && !isDisabledYellow) ? light.def.kind : null;
            // Typhon: green fills the screen by maximizing, so a filled window (maximized or fullscreen)
            // shows the inward arrows: press again to shrink back.
            light.state.inward = full || (GREEN_MAXIMIZES && isMaximized(w));
            light.state.plus = role === 'maximize' && plus;
            const key = `${fill}|${edge}|${light.state.kind}|${full}|${filled}|${light.state.plus}|${light.state.ink}|${entry.sf}`;
            if (light.lastKey !== key) {
                light.lastKey = key;
                light.area.queue_repaint();
            }
        }
    }

    /**
     * Group hover without a reactive container: any dot hovered = group hovered.
     * Leaving is debounced so glyphs don't flicker while crossing the 8px gaps.
     */
    _updateGroupHover(entry) {
        const any = Object.values(entry.lights).some(l => l.hover);
        if (any) {
            this._cancelGroupLeave(entry);
            entry.groupHover = true;
            entry.alt = altHeld();
            this._startAltPoll(entry);
        } else if (entry.groupHover && !entry.groupLeaveId) {
            entry.groupLeaveId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, GROUP_HOVER_GRACE_MS, () => {
                entry.groupLeaveId = 0;
                if (this._entries.get(entry.w) !== entry)
                    return GLib.SOURCE_REMOVE;
                entry.groupHover = Object.values(entry.lights).some(l => l.hover);
                if (!entry.groupHover)
                    this._stopAltPoll(entry);
                this._refreshVisuals(entry);
                return GLib.SOURCE_REMOVE;
            });
        }
        this._refreshVisuals(entry);
    }

    /** While the group is hovered, Alt can be pressed/released without any pointer motion. */
    _startAltPoll(entry) {
        if (entry.altPollId)
            return;
        entry.altPollId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ALT_POLL_MS, () => {
            if (this._entries.get(entry.w) !== entry || !entry.groupHover) {
                entry.altPollId = 0;
                entry.alt = false;
                return GLib.SOURCE_REMOVE;
            }
            const alt = altHeld();
            if (alt !== entry.alt) {
                entry.alt = alt;
                this._refreshVisuals(entry);
            }
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stopAltPoll(entry) {
        if (entry.altPollId) {
            GLib.Source.remove(entry.altPollId);
            entry.altPollId = 0;
        }
        entry.alt = false;
    }

    _cancelGroupLeave(entry) {
        if (entry.groupLeaveId) {
            GLib.Source.remove(entry.groupLeaveId);
            entry.groupLeaveId = 0;
        }
    }

    _cancelPressHold(entry) {
        if (entry.pressHoldId) {
            GLib.Source.remove(entry.pressHoldId);
            entry.pressHoldId = 0;
        }
    }

    _cancelHoverHold(entry) {
        if (entry.hoverHoldId) {
            GLib.Source.remove(entry.hoverHoldId);
            entry.hoverHoldId = 0;
        }
    }

    _logAction(name, ok, extra = '') {
        log(`typhon-window-controls: tile action=${name} ok=${ok}${extra ? ` ${extra}` : ''}`);
    }

    _toggleFullscreen(w, name = 'fullscreen-toggle') {
        // Typhon standard: the green button fills the screen under the top bar (maximize), keeping the
        // window's title bar and its traffic lights. Only an app that went fullscreen itself (F11, video)
        // is taken out of fullscreen here.
        if (GREEN_MAXIMIZES && !w.fullscreen) {
            this._toggleMaximize(w);
            return;
        }
        const target = !w.fullscreen;
        try {
            if (target)
                w.make_fullscreen();
            else
                w.unmake_fullscreen();
        } catch (e) {
            this._logAction(name, false, `err=${e.message}`);
            return;
        }
        this._later(400, () => {
            if (!this._entries.has(w))
                return;
            this._logAction(name, Boolean(w.fullscreen) === target, `fullscreen=${Boolean(w.fullscreen)}`);
        });
    }

    /** Option/Alt-click on green (macOS "Zoom"): maximize <-> restore; in fullscreen just leave it. */
    _toggleMaximize(w) {
        if (w.fullscreen) {
            this._toggleFullscreen(w);
            return;
        }
        const target = !isMaximized(w);
        try {
            if (target) {
                if (w.can_maximize?.() === false) {
                    this._logAction('zoom', false, 'err=cannot-maximize');
                    return;
                }
                callMaxFn(w, 'maximize');
            } else {
                callMaxFn(w, 'unmaximize');
            }
        } catch (e) {
            this._logAction('zoom', false, `err=${e.message}`);
            return;
        }
        this._later(400, () => {
            if (!this._entries.has(w))
                return;
            this._logAction('zoom', isMaximized(w) === target, `maximized=${isMaximized(w)}`);
        });
    }

    /** Leave fullscreen / maximized so a frame request is honoured. true = state changed. */
    _prepareTile(w) {
        let changed = false;
        if (w.fullscreen) {
            w.unmake_fullscreen();
            changed = true;
        }
        if (isPartlyMaximized(w)) {
            callMaxFn(w, 'unmaximize');
            changed = true;
        }
        return changed;
    }

    /** Monitor work area (excludes the top bar / dock struts) for the window's monitor. */
    _workArea(w) {
        const mi = w.get_monitor();
        try {
            const wa = Main.layoutManager.getWorkAreaForMonitor(mi);
            if (wa && wa.width > 0 && wa.height > 0)
                return wa;
        } catch (_e) {}
        try {
            return w.get_work_area_current_monitor();
        } catch (_e) {}
        return global.display.get_monitor_geometry(mi);
    }

    /**
     * Every popover option ends up here (except 'fullscreen' -> _toggleFullscreen).
     * Uses Meta.Window.move_resize_frame(true, x, y, w, h) inside the monitor work area.
     */
    _tile(w, layout) {
        try {
            if (layout === 'fill') {
                if (w.fullscreen)
                    w.unmake_fullscreen();
                const wa = this._workArea(w);
                if (w.can_maximize?.() !== false) {
                    callMaxFn(w, 'maximize');
                    this._verifyTile(w, layout, wa, () => isMaximized(w));
                } else {
                    this._applyFrame(w, layout, wa, false);
                }
                return;
            }

            const wa = this._workArea(w);
            const cur = w.get_frame_rect();
            const wasState = Boolean(w.fullscreen) || isPartlyMaximized(w);
            const halfW = Math.floor(wa.width / 2);
            const halfH = Math.floor(wa.height / 2);
            let x = wa.x, y = wa.y, width = wa.width, height = wa.height;
            switch (layout) {
            case 'left':
                width = halfW;
                break;
            case 'right':
                x = wa.x + halfW;
                width = wa.width - halfW;
                break;
            case 'top':
                height = halfH;
                break;
            case 'bottom':
                y = wa.y + halfH;
                height = wa.height - halfH;
                break;
            case 'top-left':
                width = halfW;
                height = halfH;
                break;
            case 'top-right':
                x = wa.x + halfW;
                width = wa.width - halfW;
                height = halfH;
                break;
            case 'bottom-left':
                y = wa.y + halfH;
                width = halfW;
                height = wa.height - halfH;
                break;
            case 'bottom-right':
                x = wa.x + halfW;
                y = wa.y + halfH;
                width = wa.width - halfW;
                height = wa.height - halfH;
                break;
            case 'center':
                // macOS "Center": keep the size (shrunk to fit); from fullscreen/maximized
                // use a comfortable 72% x 78% window.
                if (wasState || !w.allows_resize?.()) {
                    width = wasState ? Math.round(wa.width * 0.72) : Math.min(cur.width, wa.width);
                    height = wasState ? Math.round(wa.height * 0.78) : Math.min(cur.height, wa.height);
                } else {
                    width = Math.min(cur.width, wa.width);
                    height = Math.min(cur.height, wa.height);
                }
                x = wa.x + Math.round((wa.width - width) / 2);
                y = wa.y + Math.round((wa.height - height) / 2);
                break;
            default:
                this._logAction(layout, false, 'err=unknown-layout');
                return;
            }
            this._applyFrame(w, layout, {x, y, width, height}, true);
        } catch (e) {
            this._logAction(layout, false, `err=${e.message}`);
        }
    }

    _applyFrame(w, layout, rect, prepare, extraNote = '') {
        const changed = prepare ? this._prepareTile(w) : false;
        let {x, y, width, height} = rect;
        const resizable = w.allows_resize?.() !== false;
        if (!resizable) {
            // can only move: keep the current size, place it at the target's corner
            const cur = w.get_frame_rect();
            width = cur.width;
            height = cur.height;
        }
        const apply = () => {
            if (!this._entries.has(w))
                return;
            w.move_resize_frame(true, x, y, width, height);
        };
        apply();
        // Leaving fullscreen / maximized is async on Wayland: the client's ack of the
        // restore can land after our request and put the old size back. Re-apply once.
        if (changed)
            this._later(140, apply);
        const note = [extraNote, resizable ? '' : 'not-resizable(move-only)'].filter(Boolean).join(' ');
        this._verifyTile(w, layout, {x, y, width, height}, null, note);
    }

    _verifyTile(w, layout, rect, check = null, note = '') {
        this._later(450, () => {
            if (!this._entries.has(w)) {
                this._logAction(layout, false, 'err=window-gone-before-verify');
                return;
            }
            const f = w.get_frame_rect();
            const ok = check
                ? check()
                : Math.abs(f.x - rect.x) <= 4 && Math.abs(f.y - rect.y) <= 4 &&
                  Math.abs(f.width - rect.width) <= 48 && Math.abs(f.height - rect.height) <= 48;
            this._logAction(layout, Boolean(ok),
                `want=${rect.x},${rect.y} ${rect.width}x${rect.height} got=${f.x},${f.y} ${f.width}x${f.height}${note ? ` ${note}` : ''}`);
        });
    }

    /**
     * Put `w` into tile `ti` of the real Tiling Shell layout `li`.
     * 1) leave full screen (Tiling Shell itself only handles maximized windows),
     * 2) TilingManager.onTileFromWindowMenu(tile, w) of the window's monitor: eases the window and
     *    marks it tiled (w.assignedTile) - exactly what Tiling Shell's own window menu does,
     * 3) if Tiling Shell did not take it (no manager / no tiling layout for this workspace):
     *    move_resize_frame to the identical rect (work area + inner/outer gaps).
     * Logs: typhon-window-controls: tile action=<layout>/<tile> ok=<bool> ...
     */
    _tileTilingShell(w, ts, li, ti) {
        const layout = ts?.layouts?.[li];
        const src = layout?.tiles?.[ti];
        const name = `${layout?.id ?? `layout${li}`}/${ti}`;
        if (!src) {
            this._logAction(name, false, 'err=no-such-tile');
            return;
        }
        const tile = {x: src.x, y: src.y, width: src.width, height: src.height, groups: src.groups ?? []};
        log(`typhon-window-controls: tile request action=${name} pick=${li + 1}/${ti + 1} ` +
            `tile=${tile.x},${tile.y},${tile.width}x${tile.height} fullscreen=${Boolean(w.fullscreen)}`);
        let wasFull = false;
        try {
            wasFull = Boolean(w.fullscreen);
            if (wasFull)
                w.unmake_fullscreen();
        } catch (e) {
            this._logAction(name, false, `err=${e.message}`);
            return;
        }
        const run = () => {
            if (!this._entries.has(w)) {
                this._logAction(name, false, 'err=window-untracked');
                return;
            }
            try {
                const want = tilingShellRect(tile, this._workArea(w), ts.innerGaps, ts.outerGaps);
                let handled = false;
                let why = '';
                try {
                    const mgr = tilingShellExt()?.stateObj?._tilingManagers?.[w.get_monitor()];
                    if (mgr && typeof mgr.onTileFromWindowMenu === 'function') {
                        const before = w.assignedTile;
                        mgr.onTileFromWindowMenu(tile, w);
                        handled = Boolean(w.assignedTile) && w.assignedTile !== before;
                        if (!handled)
                            why = 'tilingshell-ignored';
                    } else {
                        why = 'no-tiling-manager';
                    }
                } catch (e) {
                    why = `tilingshell-err=${e.message}`;
                }
                if (handled)
                    this._verifyTile(w, name, want, null, 'via=tilingshell');
                else
                    this._applyFrame(w, name, want, true, `via=fallback(${why})`);
            } catch (e) {
                this._logAction(name, false, `err=${e.message}`);
            }
        };
        if (wasFull)
            this._later(160, run); // leaving full screen is async on Wayland
        else
            run();
    }

    _openTilingLayoutEditor() {
        try {
            Gio.DBus.session.call(
                'org.gnome.Shell',
                '/org/gnome/Shell/Extensions/TilingShell',
                'org.gnome.Shell.Extensions.TilingShell',
                'openLayoutEditor',
                null, null, Gio.DBusCallFlags.NONE, -1, null,
                (conn, res) => {
                    try {
                        conn.call_finish(res);
                        this._logAction('editor', true);
                    } catch (e) {
                        this._logAction('editor', false, `err=${e.message}`);
                    }
                }
            );
        } catch (e) {
            this._logAction('editor', false, `err=${e.message}`);
        }
    }

    _openMenu(entry, openedBy = 'press') {
        const {w, lights} = entry;
        if (entry.menu || !alive(lights.maximize.btn) || !entry.box.visible)
            return;
        this._cancelHoverHold(entry);
        this._cancelPressHold(entry);

        let pop = null;
        const onClosed = () => {
            if (entry.menu === pop)
                entry.menu = null;
            if (this._entries.get(w) !== entry)
                return;
            entry.hoverArmed = false;
            entry.groupHover = false;
            for (const l of Object.values(lights)) {
                l.pressed = false;
                l.hover = false;
            }
            this._refreshVisuals(entry);
        };

        // Preferred: the REAL Tiling Shell layouts. Fallback: the built-in picture popover.
        let ts = null;
        try {
            ts = readTilingShell();
        } catch (e) {
            console.warn(`typhon-window-controls tilingshell read: ${e.message}`);
            ts = null;
        }
        if (ts) {
            try {
                pop = new TilingShellPopover({
                    anchor: lights.maximize.btn,
                    w,
                    openedBy,
                    layouts: ts.layouts,
                    onPickTile: (li, ti) => this._tileTilingShell(w, ts, li, ti),
                    onEditor: () => this._openTilingLayoutEditor(),
                    onAnchorClick: () => this._toggleFullscreen(w),
                    onAnchorAltClick: () => this._toggleMaximize(w),
                    onClosed,
                });
            } catch (e) {
                console.warn(`typhon-window-controls tilingshell popover: ${e.message}`);
                try { pop?.destroy(); } catch (_e) {}
                pop = null;
            }
        }
        if (!pop) {
            pop = new TilePopover({
                anchor: lights.maximize.btn,
                w,
                openedBy,
                showEditor: Boolean(tilingShellExt()),
                onPick: id => {
                    if (id === 'fullscreen')
                        this._toggleFullscreen(w, 'fullscreen');
                    else
                        this._tile(w, id);
                },
                onEditor: () => this._openTilingLayoutEditor(),
                onAnchorClick: () => this._toggleFullscreen(w),
                onClosed,
            });
        }
        entry.menu = pop;
        this._refreshVisuals(entry);
    }

    _untrack(w) {
        const entry = this._entries.get(w);
        if (!entry)
            return;
        this._entries.delete(w);
        this._cancelPressHold(entry);
        this._cancelHoverHold(entry);
        this._cancelGroupLeave(entry);
        this._stopAltPoll(entry);
        // The last id is the running "unmanaging" handler: disconnecting a
        // closure from inside its own emission trips g_closure_unref asserts
        // (27/10min) and the window is going away anyway, so leave it.
        for (const id of entry.wsigs.slice(0, -1)) {
            try { w.disconnect(id); } catch (_e) {}
        }
        entry.wsigs = [];
        if (entry.menu) {
            const pop = entry.menu;
            entry.menu = null;
            try { pop.destroy(); } catch (_e) {}
        }
        if (entry.sampleId) {
            GLib.source_remove(entry.sampleId);
            entry.sampleId = 0;
        }
        for (const actor of [entry.box, entry.leftMask, entry.rightMask]) {
            if (alive(actor)) {
                try { actor.get_parent()?.remove_child(actor); } catch (_e) {}
                try { actor.destroy(); } catch (_e) {}
            }
        }
        // the other windows of the app may get their dots back
        this._syncAll();
    }
}
