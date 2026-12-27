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
//   Option/Alt held while hovering = "+"; an Alt-click toggles fullscreen with no menu.
// - State-aware group hover symbols:
//   * Windowed mode: hovering any button shows ALL 3 symbols simultaneously (× on red, − on yellow, outward diagonal arrows on green).
//   * Fullscreen mode: yellow button is disabled/grayed-out (#4D4D52, unclickable, shows NO symbol);
//     hovering the button group displays BOTH active symbols simultaneously (red × and green inward diagonal arrows).
// - Green-Button Window Tiling Popover (macOS Sequoia/Sonoma frosted glass):
//   * Hover-holding or press-holding the green button opens the same menu as macOS:
//     "Move & Resize" (halves; the corners with Option/Alt), "Fill & Arrange" (fill = fullscreen, left & right,
//     left & quarters, quarters: the other tiles take the most recently used windows)
//     and "Move to <display>" while another display is connected. Escape / click outside closes it.
// - Per-app placement table (PLACEMENT) incl. Chrome/Chromium; the dot container is non-reactive and
//   exactly 52x12, only the dots take clicks.
// - Fullscreen Top Bar & Dynamic Island behavior:
//   * Desktop/windowed: Top bar, Dynamic Island, and all indicators fully visible.
//   * Fullscreen (the green button): the window covers the whole screen and keeps its title bar or tabs, with
//     the dots in it, at the top edge; bar and island are away (covers.js).
//   * An alert brings the island down on its own (`alerts-over-fullscreen`, else it waits), at the top edge as ever.
//   * An app's own fullscreen (F11, a video) has no title bar: one with the dots slides down over the whole width
//     when the pointer rests at the top edge, and away again when it leaves the top; an app that keeps its title
//     bar then (FULLSCREEN_TITLEBAR_APPS) keeps its dots all the time instead.
// - Tiling by dragging to a screen edge: edge-tiling.js.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {getPointerWatcher} from 'resource:///org/gnome/shell/ui/pointerWatcher.js';
import {WindowPreview} from 'resource:///org/gnome/shell/ui/windowPreview.js';
import {InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';

// with this module's own query, so that a reload takes the new copy of both (see extension.js)
const {EdgeTiling, newTilePreview, openTilePreview} = await import(`./edge-tiling.js?${import.meta.url.split('?')[1] ?? ''}`);
const {Spaces} = await import(`./spaces.js?${import.meta.url.split('?')[1] ?? ''}`);
const {Covers} = await import(`./covers.js?${import.meta.url.split('?')[1] ?? ''}`);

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
const HOVER_HOLD_MS = 300;    // hover-hold threshold on green button (macOS)
const HIT_H = 26;             // each dot answers in its share of the row, not only on its 12px circle
const ALT_POLL_MS = 80;       // while the group is hovered: watch Option/Alt for the "+" glyph
// Typhon: the top bar stays down over fullscreen windows too (no auto-hide); the traffic
// lights then sit right under it. Set false for the macOS slide-away bar.
const FULLSCREEN_BAR_ALWAYS = false;
// Apps whose own title bar, with an empty place for the dots, stays on screen in fullscreen.
// (Apps that hide it, such as Terminal, Text Editor or Chrome, get the dots at the top edge instead.)
const FULLSCREEN_TITLEBAR_APPS = ['zalo', 'org.gnome.nautilus', 'org.gnome.settings', 'org.gnome.software',
    'org.gnome.calculator', 'org.gnome.clocks'];
const FS_POINTER_MS = 60;     // how often the pointer is read while a window is fullscreen (never while idle)
const FS_KEEP_H = 44;         // the dots stay while the pointer is this near the top
const FS_HIDE_MS = 350;
const FS_PLATE_H = 28;        // height of the title bar that slides down over a fullscreen app
const FS_REST_MS = 120;       // how long the pointer rests at the top edge to bring it
const GLIDE_MS = 250;         // a window on its way to its tile
const USER_ASKED_MS = 600;    // maximized this soon after the mouse was used on its title bar, it was not the app itself
const TITLE_BAR_H = 60;
const REMAX_TRIES = 4;        // an app that maximizes itself again this often in REMAX_MS gets its own fullscreen
const REMAX_MS = 5000;
const COVER_TRIES = 4;        // put back this often in a row when something moves a window off the display it covers
const TILE_GAP = 8;           // macOS: margins around tiled windows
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
    'tor browser': {y: 16},
    'firefox': {y: 16},
    'firefox-esr': {y: 16},
    'org.mozilla.firefox': {y: 16},
    // Header bars of another height than most: centred on them.
    'org.remmina.remmina': {y: 14},
    'clamtk': {y: 14},
    'org.gnome.logs': {y: 22},
    'zoom': {y: 18, ownBarOnly: true},
    // Its tool bar leaves the room itself, see antigravity-titlebar.py. Centred on it.
    'antigravity': {y: 19},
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
// A window with no tabs (a sign-in pop-up) has a lower title bar: the dots are centred on that one.
const CHROME_POPUP = {x: CHROME_EDGE_X, y: 7, yMax: 7};
// In its GTK theme Chrome's own buttons are clear (the Typhon GTK theme draws them so), and the icon of a pop-up is right
// after them. A profile with a colour of its own draws real ones, wider: they are covered with empty pixels of the same
// window, stretched over them: any colour fits and follows. [x, y, w, h] is covered, `from` is the piece shown there.
const CHROME_CLEAR_BUTTONS = [{x: 9, y: 7, w: 68, h: 23, from: [7, 7, 1, 23]}];
const CHROME_DRAWN_BUTTONS = [{x: 9, y: 7, w: 80, h: 23, from: [7, 7, 1, 23]}];
const CHROME_LOOK_W = 72;      // the corner that tells which of these a window is, see _lookAtChrome()
const CHROME_LOOK_H = 34;
const CHROME_LOOK_MS = [40, 200, 800, 2500];   // it paints its first frame, or another colour, a little late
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
const CORNER_SAMPLE_X = 28;  // past the rounding of any app's corner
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

// Green-button menu, as on macOS. Each thumbnail is [id, caption, regions]: regions are
// [x, y, w, h] fractions of the work area, the first one is this window's own tile.
const TILE_SECTIONS = [
    ['Di chuyển & đổi cỡ', [
        ['left', 'Nửa trái', [[0, 0, 0.5, 1]]],
        ['right', 'Nửa phải', [[0.5, 0, 0.5, 1]]],
        ['top', 'Nửa trên', [[0, 0, 1, 0.5]]],
        ['bottom', 'Nửa dưới', [[0, 0.5, 1, 0.5]]],
    ], [
        ['top-left', 'Góc trên trái', [[0, 0, 0.5, 0.5]]],
        ['top-right', 'Góc trên phải', [[0.5, 0, 0.5, 0.5]]],
        ['bottom-left', 'Góc dưới trái', [[0, 0.5, 0.5, 0.5]]],
        ['bottom-right', 'Góc dưới phải', [[0.5, 0.5, 0.5, 0.5]]],
    ]],
    ['Lấp đầy & sắp xếp', [
        ['fill', 'Lấp đầy', [[0, 0, 1, 1]]],
        ['left-right', 'Trái và phải', [[0, 0, 0.5, 1], [0.5, 0, 0.5, 1]]],
        ['left-quarters', 'Trái và hai góc', [[0, 0, 0.5, 1], [0.5, 0, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]]],
        ['quarters', 'Bốn góc', [[0, 0, 0.5, 0.5], [0.5, 0, 0.5, 0.5], [0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]]],
    ]],
];
const TILE_REGIONS = new Map(TILE_SECTIONS.flatMap(([, ...lines]) =>
    lines.flat().map(([id, , regions]) => [id, regions])));
const THUMB_W = 44;
const THUMB_H = 30;
// Super stands for Globe / Command here. Ctrl+Super+F is what it is on a Mac.
const TILE_KEYS = [
    ['<Super>Left', 'left'], ['<Super>Right', 'right'], ['<Super>Up', 'fill'], ['<Super>Down', 'restore'],
    ['<Super><Control>Up', 'top'], ['<Super><Control>Down', 'bottom'], ['<Super><Control>f', 'fullscreen'],
    ['<Super>f', 'fullscreen'],
];
const ACCENT = '#0A84FF';
const ACCENT_PRESSED = '#0064D2';

// Custom-titlebar apps (Electron/Flutter) whose native right/left drawn buttons need a clean background mask
// underneath our 12px pixel-accurate macOS traffic lights.
const CUSTOM_TITLEBAR_MASKS = {
    // Live pixels, as in Chrome: the app darkens its title bar behind a picture, and a colour stands out there.
    // It draws its buttons on a box of 113 x 44 with a colour that does not follow: all of that is covered, from beside it.
    'com.anthropic.claude': {live: [{x: 0, y: 0, w: 114, h: 44, from: [117, 0, 4, 44]}], viewer: true},
    // Chrome: no coloured mask, see CHROME_DRAWN_BUTTONS.
    // Zoom's home window: its logo is where the dots go, its own buttons are on the right. Not its meetings.
    'zoom': {x: 0, y: 0, w: 112, h: 49, bg: '#dfe3e8', radiusTL: 16, rx: 172, ry: 0, rw: 172, rh: 49, rbg: '#dfe3e8',
        radiusTR: 16, title: 'zoom workplace', themed: true},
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
        ? 'background-color: rgba(36, 36, 38, 0.97); border: 1px solid rgba(255, 255, 255, 0.16); '
        : 'background-color: rgba(246, 246, 246, 0.97); border: 1px solid rgba(0, 0, 0, 0.14); ') +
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
/** A window of this size looks like one whose fullscreen failed, so it is no size to go back to. */
const nearlyFills = (frame, area) => frame.width >= area.width * 0.95 && frame.height >= area.height * 0.95;

/** allows_resize() alone says no for a window that is maximized or fullscreen right now. */
const canResize = w => Boolean(w.fullscreen) || isPartlyMaximized(w) || w.allows_resize?.() !== false;
/** The fingerprint dialog of Typhon Hello, a small window of Chrome or of Typhon Office: a card with its name only. */
const HELLO_TITLE = 'Typhon Hello';
const HELLO_BAR_H = 36;
const isHelloDialog = w => w.get_title() === HELLO_TITLE && w.get_frame_rect().width <= 520 &&
    /^(google-chrome|chrome-|crx_|typhon-(word|excel|powerpoint))/.test(wmClassOf(w));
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
const isFramedDialog = w => hasServerFrame(w) &&
    [Meta.WindowType.DIALOG, Meta.WindowType.MODAL_DIALOG, Meta.WindowType.UTILITY].includes(w.get_window_type());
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
        // Option/Alt held: "+", like Option-click on macOS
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

/** Layout glyph: a rounded screen, this window's tile in the accent colour, the other windows' tiles paler. */
const drawThumb = (cr, regions, st) => {
    const W = THUMB_W, H = THUMB_H;
    const fg = st.dark ? [1, 1, 1] : [0, 0, 0];
    const lit = st.hover || st.pressed;
    cr.setOperator(0);
    cr.paint();
    cr.setOperator(2);

    roundedRect(cr, 1, 1, W - 2, H - 2, 5);
    cr.setSourceRGBA(...fg, st.dark ? 0.08 : 0.05);
    cr.fillPreserve();
    cr.setLineWidth(1.2);
    cr.setSourceRGBA(...fg, lit ? 0.9 : 0.5);
    cr.stroke();

    const ix = 3.5, iy = 3.5, iw = W - 7, ih = H - 7;
    const g = 0.9; // gap between tiles
    regions.forEach(([fx, fy, fw, fh], i) => {
        const x = ix + fx * iw + (fx > 0 ? g : 0);
        const y = iy + fy * ih + (fy > 0 ? g : 0);
        const w = fw * iw - (fx > 0 ? g : 0) - (fx + fw < 1 ? g : 0);
        const h = fh * ih - (fy > 0 ? g : 0) - (fy + fh < 1 ? g : 0);
        roundedRect(cr, x, y, w, h, 2);
        cr.setSourceRGBA(...hexRgba(st.pressed ? ACCENT_PRESSED : ACCENT, i > 0 ? 0.45 : lit ? 1 : 0.88));
        cr.fill();
    });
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
 * cells = [{btn, name, setPressed}].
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
        const onAnchor = actorContains(pop._hit, sx, sy);
        let alt = false;
        try {
            alt = Boolean(ev.get_state() & Clutter.ModifierType.MOD1_MASK);
        } catch (_e) {}
        pop.close(onAnchor ? 'anchor-press' : 'outside-press');
        if (onAnchor && button === 1)
            pop._onAnchorClick?.();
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
    constructor({anchor, hit, w, openedBy, full, displays, onPick, onPoint, onAnchorClick, onClosed}) {
        this._anchor = anchor;
        this._hit = hit;
        this._openedBy = openedBy;
        this._onClosed = onClosed;
        this._onAnchorClick = onAnchorClick;
        this._onPick = onPick;
        this._onPoint = onPoint;
        this._w = w;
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

        const cellStyle = st =>
            'padding: 3px; margin: 0; border-radius: 8px; ' +
            (st.pressed
                ? 'background-color: rgba(10, 132, 255, 0.32);'
                : st.hover
                    ? `background-color: rgba(${fg}, ${dark ? 0.14 : 0.09});`
                    : 'background-color: transparent;');

        const makeCell = (id, text, paint) => {
            const st = {hover: false, pressed: false, dark};
            const btn = new St.Button({reactive: true, track_hover: true, can_focus: false, accessible_name: text, style: cellStyle(st)});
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
                this._point(id, st.hover);
            });
            // Presses / releases are handled by installPopoverInput (capture phase + hit-test).
            const setPressed = on => {
                st.pressed = on;
                refresh();
            };
            this._cells.push({id, btn, name: id, setPressed});
            return btn;
        };

        const heading = text => new St.Label({
            text,
            x_align: Clutter.ActorAlign.START,
            style: `font-size: 11px; font-weight: 600; color: rgba(${fg}, 0.55); padding: 2px 4px 0 4px;`,
        });
        // One text line of the menu ("Move to <display>"): highlighted like a macOS menu item.
        const makeRow = (id, text) => {
            const st = {hover: false, pressed: false};
            const style = () => {
                const on = st.hover || st.pressed;
                return 'padding: 4px 8px; margin: 0; border-radius: 6px; font-size: 13px; text-align: left; ' +
                    `color: ${on ? '#ffffff' : `rgba(${fg}, 0.92)`}; ` +
                    `background-color: ${st.pressed ? ACCENT_PRESSED : st.hover ? ACCENT : 'transparent'};`;
            };
            const label = new St.Label({text, x_expand: true, x_align: Clutter.ActorAlign.START});
            const btn = new St.Button({reactive: true, track_hover: true, can_focus: false, x_expand: true, child: label, style: style()});
            const refresh = () => {
                if (alive(btn))
                    btn.set_style(style());
            };
            btn.connect('notify::hover', () => {
                st.hover = btn.hover;
                if (!st.hover)
                    st.pressed = false;
                refresh();
                this._point(id, st.hover);
            });
            const setPressed = on => {
                st.pressed = on;
                refresh();
            };
            this._cells.push({id, btn, name: id, setPressed});
            return btn;
        };

        this._altLines = [];
        this._plainLines = [];
        for (const [title, ...lines] of TILE_SECTIONS) {
            this._panel.add_child(heading(title));
            for (const [n, items] of lines.entries()) {
                const line = new St.BoxLayout({style: 'spacing: 6px;', x_align: Clutter.ActorAlign.CENTER});
                for (const [id, caption, regions] of items)
                    line.add_child(makeCell(id, caption, (cr, st) => drawThumb(cr, regions, st)));
                this._panel.add_child(line);
                // One line at a time: Option/Alt turns the halves into the corners.
                if (lines.length > 1)
                    (n ? this._altLines : this._plainLines).push(line);
            }
        }
        const line = new St.Widget({
            height: 1,
            x_expand: true,
            style: `background-color: rgba(${fg}, ${dark ? 0.14 : 0.10}); margin: 3px 4px;`,
        });
        this._panel.add_child(line);
        if (full)
            this._panel.add_child(makeRow('fullscreen', 'Thoát toàn màn hình'));
        for (const {index, name} of displays)
            this._panel.add_child(makeRow(`display-${index}`, `Chuyển sang ${name}`));
        // With Option/Alt held, as on macOS.
        this._altRows = [makeRow('center', 'Căn giữa')];
        this._altRows.forEach(row => this._panel.add_child(row));
        if (!full && !displays.length)
            this._altRows.push(line); // nothing below it otherwise
        this._syncAlt(altHeld());

        // Every press / release: capture phase on the catcher + hit-test (see installPopoverInput).
        installPopoverInput(this);
        const isAlt = event => [Clutter.KEY_Alt_L, Clutter.KEY_Alt_R].includes(event.get_key_symbol());
        this._catcher.connect('key-release-event', (_a, event) => {
            if (isAlt(event))
                this._syncAlt(false);
            return Clutter.EVENT_PROPAGATE;
        });
        this._catcher.connect('key-press-event', (_a, event) => {
            if (isAlt(event))
                this._syncAlt(true);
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
        plog(`popover open by=${openedBy} cells=${this._cells.length} grab=${Boolean(this._grab)} ` +
            `panel=${this._panel.x},${this._panel.y}`);

        this._panel.opacity = 0;
        this._panel.translation_y = -4;
        this._panel.ease({opacity: 255, translation_y: 0, duration: 140, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    _syncAlt(on) {
        if (this._alt === on)
            return;
        this._alt = on;
        [...this._altRows, ...this._altLines].forEach(a => (a.visible = on));
        this._plainLines.forEach(a => (a.visible = !on));
        if (!this._cells.find(c => c.id === this._pointed)?.btn.mapped)
            this._point(this._pointed, false);
        if (this._gap)
            this._place(this._w);
    }

    /** The pointer is on the layout `id`, or has left it. */
    _point(id, on) {
        if (this._closed || (!on && this._pointed !== id))
            return;
        this._pointed = on ? id : null;
        this._onPoint?.(this._pointed);
    }

    _activate(id) {
        if (this._closed)
            return;
        this.close(`pick=${id}`);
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
        this._onPoint?.(null);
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

    /**
     * Dynamic Island over a fullscreen app. While the bar is away (`parked` true) the island goes by its own rules:
     * hidden, and down for an alert if its settings say so (`alerts-over-fullscreen`), else the alert waits.
     * Moving it from here as well left its alerts above the edge of the screen. With the bar down (false) it is
     * beside it; null: no fullscreen app.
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
        const fromY = alive(island) ? island.translation_y : 0;
        const fromOp = alive(island) ? island.opacity : 255;

        try {
            if (typeof ctrl.setSlidAway === 'function')
                ctrl.setSlidAway(parked === false ? false : null);
        } catch (e) {
            console.warn(`typhon-window-controls setSlidAway guard: ${e.message}`);
        }

        if (!alive(island))
            return;
        if (parked === true) {
            ctrl._syncFullscreen?.();
            return;
        }

        island.remove_all_transitions();
        island.translation_y = 0;
        if (parked === false && animate) {
            island.visible = true;
            island.translation_y = fromY;
            island.opacity = fromOp;
            island.ease({
                translation_y: 0,
                opacity: 255,
                duration: SLIDE_MS,
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
            });
        } else {
            island.opacity = 255;
            if (parked === null && !ctrl._destroying)
                ctrl._syncFullscreen?.();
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
        this._pointerWatch = null; // while a window is fullscreen
        this._edgeTiling = null;
        this._covers = null;
        this._unredirectOff = false;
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

        const themeCtx = St.ThemeContext.get_for_stage(global.stage);
        this._sigs.push(
            [global.display, global.display.connect('window-created', (_d, w) => this._track(w))],
            [global.window_manager, global.window_manager.connect('map', (_wm, actor) => {
                if (actor?.meta_window)
                    this._track(actor.meta_window);
            })],
            [global.display, global.display.connect('restacked', () => this._syncAll())],
            [global.display, global.display.connect('notify::focus-window', () => this._syncAll())],
            [global.display, global.display.connect('grab-op-end', (_d, w) => this._later(60, () => {
                const entry = this._entries.get(w);
                if (entry) {
                    entry.grabbed = false;
                    this._keepCovering(entry);
                    this._syncAll(); // dragged out of fullscreen, it goes back to its desktop now
                }
            }))],
            // The top bar gone or back, a covering window that is on top fills the display again.
            [global.display, global.display.connect('workareas-changed', () => {
                this._spaces?.keepWhole(this._covers);
                this._entries.forEach(entry => {
                    entry.coverTries = 0;
                    this._keepCovering(entry);
                });
            })],
            [Main.layoutManager, Main.layoutManager.connect('monitors-changed', () => this._later(300, () =>
                this._entries.forEach(entry => this._keepCovering(entry))))],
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
            // A click on the desktop, the Dock or the top bar closes the fingerprint dialog. One on another window
            // never comes here: the dialog itself notices that it lost the focus.
            [global.stage, global.stage.connect('captured-event', (_stage, event) => {
                if (event.type() === Clutter.EventType.BUTTON_PRESS || event.type() === Clutter.EventType.TOUCH_BEGIN)
                    this._leaveHello(event);
                return Clutter.EVENT_PROPAGATE;
            })],
            // What opened in the overview (at login) could not have the place of the top bar until now.
            [Main.overview, Main.overview.connect('hidden', () => {
                this._entries.forEach(entry => {
                    if (!this._coversNow(entry.w) || this._isCovering(entry.w))
                        return;
                    entry.coverTries = 0;
                    this._keepCovering(entry);
                    this._checkCovering(entry);
                });
            })],
            [global.workspace_manager, global.workspace_manager.connect('active-workspace-changed', () => {
                this._syncCovers();
                // each space has the room beside the bar again, or all of it, see Spaces.keepWhole()
                Main.layoutManager._queueUpdateRegions();
                this._syncFullscreen();
            })],
            // UI scale change: every dot is re-sized / re-positioned in _syncEntry.
            [themeCtx, themeCtx.connect('notify::scale-factor', () => this._syncAll())]
        );
        this._covers = new Covers();
        this._spaces = new Spaces();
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
        this._edgeTiling = new EdgeTiling({
            canTile: w => this._canTile(w),
            rectFor: (w, layout, monitor) => {
                const {x, y, width, height} = this._workArea(w, monitor);
                return layout === 'fill' ? global.display.get_monitor_geometry(monitor)
                    : this._tileRect({x, y, width, height}, TILE_REGIONS.get(layout)[0]);
            },
            tile: (w, layout, monitor) => this._tile(w, layout, monitor),
            formerSize: w => {
                const entry = this._entries.get(w);
                if (entry && this._covers.has(w))
                    return this._formerOfCovering(entry);
                return entry?.tiled ? entry.floating : null;
            },
            // the drag was cancelled: back in its tile, with the size it had before that
            retiled: (w, size) => {
                const entry = this._entries.get(w);
                if (this._covers.has(w))
                    return;
                if (entry?.uncovered) {
                    this._cover(entry, entry.uncovered);
                } else if (entry) {
                    entry.tiled = true;
                    entry.floating = size;
                }
            },
            untiled: w => {
                const entry = this._entries.get(w);
                if (!entry)
                    return;
                entry.tiled = false;
                entry.uncovered = this._covers.get(w);
                if (!entry.uncovered)
                    return;
                // Dragged out of fullscreen. The top bar comes back with that, and mutter then sizes the window anew
                // for the smaller work area, over the size it is given now: so once more after it.
                const {width, height} = this._formerOfCovering(entry);
                const {request} = entry;
                this._covers.remove(w);
                this._later(120, () => {
                    if (this._entries.get(w) !== entry || entry.request !== request || entry.tiled || this._isFull(w) ||
                        isPartlyMaximized(w))
                        return;
                    const f = w.get_frame_rect();
                    if (f.width !== width || f.height !== height)
                        w.move_resize_frame(true, f.x, f.y, width, height);
                });
            },
            grabbed: w => {
                const entry = this._entries.get(w);
                if (entry) {
                    entry.request = (entry.request ?? 0) + 1;
                    entry.grabbed = true;
                    entry.uncovered = null;
                }
                entry?.glide?.stop();
            },
        });
        this._keepSuperFromInputMethod();
        this._stillPreviews();
        this._grabKeys();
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
        this._releasePreview();
        this._keyboard = null;
        this._injections?.clear();
        this._injections = null;
        this._edgeTiling?.destroy();
        this._edgeTiling = null;
        this._preview?.destroy();
        this._preview = null;
        for (const action of this._keys.keys())
            global.display.ungrab_accelerator(action);
        this._keys.clear();

        for (const w of [...this._entries.keys()]) {
            const before = this._covers?.get(w);
            if (before && Main.sessionMode.isLocked) {
                // Extensions are off while the screen is locked: _track() takes it from here after that.
                w._typhonCover = before;
            } else if (before) {
                this._spaces.leave(w);
                const {x, y, width, height} = this._reachable(w, before.frame);
                w.move_resize_frame(true, x, y, width, height);
            }
            this._untrack(w);
        }
        this._syncFullscreen();
        this._covers?.destroy();
        this._covers = null;
        if (Main.sessionMode.isLocked)
            this._spaces?.save();
        this._spaces?.destroy();
        this._spaces = null;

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

    /** The same places by keyboard. */
    /** While text is typed, the input method gets each key first, and Unikey keeps letters and digits pressed
     * with Super to itself: Super+F and the like did nothing there. Keys with Super are never text. */
    _keepSuperFromInputMethod() {
        const proto = Object.getPrototypeOf(Main.inputMethod);
        this._injections = new InjectionManager();
        this._injections.overrideMethod(proto, 'vfunc_filter_key_event', filter => function (event) {
            // Super itself too: filtered, it would come after the key pressed with it
            const superKey = [Clutter.KEY_Super_L, Clutter.KEY_Super_R].includes(event.get_key_symbol());
            return superKey || event.get_state() & Clutter.ModifierType.MOD4_MASK ? false : filter.call(this, event);
        });
    }

    /** The overview's windows stay still under the pointer, as in Mission Control. GNOME grows the one pointed at and
     * shrinks it a moment after: one that fills the screen jumped each time the pointer went to the island and back.
     * While the pointer is on the island, that window also keeps its name and close button. */
    _stillPreviews() {
        const controls = this;
        const proto = WindowPreview.prototype;
        this._injections.overrideMethod(proto, 'showOverlay', show => function (animate) {
            show.call(this, animate);
            const container = this.window_container;
            container.remove_transition('scale-x');
            container.remove_transition('scale-y');
            container.set_scale(1, 1);
        });
        this._injections.overrideMethod(proto, 'hideOverlay', hide => function (animate) {
            const island = findIslandController()?._island;
            if (!animate || !this._overlayShown || !island?.hovered) {
                hide.call(this, animate);
                return;
            }
            controls._releasePreview();
            const id = island.connect('notify::hovered', () => {
                // Once the pointer has arrived where it went.
                controls._later(50, () => {
                    if (controls._keptPreview?.id !== id || island.hovered)
                        return;
                    controls._releasePreview();
                    const parts = [this, this._closeButton, this._icon, this._title];
                    if (!this._destroyed && !parts.some(part => part['has-pointer']))
                        this.hideOverlay(true);
                });
            });
            controls._keptPreview = {island, id};
        });
    }

    /** Waits no more for the pointer to leave the island. */
    _releasePreview() {
        const kept = this._keptPreview;
        this._keptPreview = null;
        if (kept && alive(kept.island))
            kept.island.disconnect(kept.id);
    }

    _grabKeys() {
        this._keys = new Map();
        for (const [keys, id] of TILE_KEYS) {
            const action = global.display.grab_accelerator(keys, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
            if (action === Meta.KeyBindingAction.NONE) { // taken by something the user set
                log(`typhon-window-controls: ${keys} is taken, not used for ${id}`);
                continue;
            }
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.NORMAL);
            this._keys.set(action, id);
        }
        this._sigs.push([global.display, global.display.connect('accelerator-activated', (_d, action) => {
            const id = this._keys.get(action);
            const w = global.display.focus_window;
            const entry = w && this._entries.get(w);
            if (!id || !entry || !this._canTile(w))
                return;
            if (id === 'fullscreen' || (id === 'restore' && this._isFull(w)))
                this._toggleFullscreen(w);
            else if (id !== 'restore' || entry.tiled)
                this._tile(w, id);
            else if (isPartlyMaximized(w))
                callMaxFn(w, 'unmaximize');
        })]);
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
        if (w.get_window_type() !== Meta.WindowType.NORMAL && !isFramedDialog(w))
            return;
        const actor = w.get_compositor_private();
        if (!actor || !alive(actor))
            return;

        const entry = this._build(w, actor);
        this._entries.set(w, entry);
        const before = w._typhonCover;
        if (before) {
            // It covered its display when the screen was locked, see disable().
            delete w._typhonCover;
            this._covers.add(w, before);
            this._keepCovering(entry);
        }
        this._spaces?.restore(w);
        this._syncEntry(entry);
        this._onMaximized(entry);
    }

    _maskSpec(w) {
        const cls = wmClassOf(w);
        const app = (w.get_gtk_application_id?.() || '').toLowerCase();
        const spec = CUSTOM_TITLEBAR_MASKS[cls] ?? CUSTOM_TITLEBAR_MASKS[app] ?? null;
        if (spec?.title && (hasServerFrame(w) || !(w.get_title() ?? '').toLowerCase().startsWith(spec.title)))
            return null;
        return spec;
    }

    /** Where the first dot goes for this window, or null to not decorate it. */
    _placementFor(w) {
        const cls = wmClassOf(w);
        const app = (w.get_gtk_application_id?.() || '').toLowerCase();
        let spec = PLACEMENT[cls] ?? PLACEMENT[app] ?? null;
        // Its login and meeting windows have the desktop's title bar.
        if (spec?.ownBarOnly && hasServerFrame(w))
            spec = null;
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
        return this._entries.get(w)?.look?.popup ? CHROME_POPUP : CHROME_TABSTRIP;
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
            // a second account is a second program, with a main window of its own
            if (o.get_pid?.() !== w.get_pid?.())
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
            // Its title bar is drawn by the desktop, without buttons: always these, whatever its size.
            if (hasServerFrame(w))
                return true;
            if (w.get_window_type() !== Meta.WindowType.NORMAL)
                return false;
            if (w.get_transient_for?.())
                return false;
            if (w.is_skip_taskbar?.())
                return false;
            const f = w.get_frame_rect();
            if (f.width < 160 || f.height < 100)
                return false;
            // A splash screen or floating thumbnail of an X11 app: no frame asked for, and small.
            if (w.get_client_type?.() === Meta.WindowClientType.X11 && !isDecorated(w) && !isCsd(w) &&
                (f.width < 400 || f.height < 300))
                return false;
            // Floating always-on-top Picture-in-Picture / mini call windows (e.g. Meet PiP, YouTube PiP)
            // have their own compact header controls and must not be covered by macOS traffic lights.
            if (w.is_above?.() && f.width < 600)
                return false;
            // fixed-size small popups (pickers, mini players, login boxes)
            // (not GTK's: its title bar keeps the buttons' room, so it has them)
            if (!w.get_gtk_application_id?.() && w.allows_resize && !w.allows_resize() && f.width < 560 && f.height < 560)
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

    /** Fullscreen: the pointer at the top edge brings the dots (macOS), leaving the top takes them away. */
    _onFsPointer(x, y) {
        for (const entry of this._entries.values()) {
            if (!entry.w.fullscreen)
                continue;
            const f = entry.w.get_frame_rect();
            const inside = x >= f.x && x < f.x + f.width && y >= f.y;
            const near = inside && y <= f.y + FS_KEEP_H * uiScale();
            const atTop = inside && y <= f.y + 1;
            if (!atTop && entry.fsRestId) {
                GLib.source_remove(entry.fsRestId);
                entry.fsRestId = 0;
            } else if (atTop && !entry.fsShown && !entry.fsRestId) {
                // The watcher tells of movement only: a pointer that rests there says no more.
                entry.fsRestId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, FS_REST_MS, () => {
                    entry.fsRestId = 0;
                    if (entry.w.fullscreen) {
                        entry.fsShown = true;
                        this._syncEntry(entry);
                    }
                    return GLib.SOURCE_REMOVE;
                });
            }
            if (near && entry.fsHideId) {
                GLib.source_remove(entry.fsHideId);
                entry.fsHideId = 0;
            } else if (!near && entry.fsShown && !entry.fsHideId) {
                entry.fsHideId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, FS_HIDE_MS, () => {
                    if (entry.menu)
                        return GLib.SOURCE_CONTINUE;
                    entry.fsHideId = 0;
                    entry.fsShown = false;
                    this._syncEntry(entry);
                    return GLib.SOURCE_REMOVE;
                });
            }
        }
    }

    /** The pointer is watched only while there is a fullscreen window to show dots on. */
    _syncFullscreen() {
        const full = [...this._entries.values()].filter(e =>
            e.w.fullscreen && !e.w.minimized && e.w.showing_on_its_workspace() &&
            e.w.located_on_workspace(global.workspace_manager.get_active_workspace()));
        if (full.length && !this._pointerWatch) {
            this._pointerWatch = getPointerWatcher().addWatch(FS_POINTER_MS, (x, y) => this._onFsPointer(x, y));
        } else if (!full.length && this._pointerWatch) {
            this._pointerWatch.remove();
            this._pointerWatch = null;
        }
        // A fullscreen window can go to the screen without being composited, and then without its dots.
        const off = full.some(e => alive(e.box) && e.box.visible);
        if (off !== this._unredirectOff) {
            this._unredirectOff = off;
            if (off)
                global.compositor.disable_unredirect();
            else
                global.compositor.enable_unredirect();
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
                reactive: false,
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
            // Around the dot, what takes the pointer: a 12px circle alone is easily missed.
            const hit = new St.Widget({name: 'typhon-tl-hit', reactive: true, style: BARE_BUTTON_STYLE});
            box.add_child(hit);
            // `btn` is what the popover hangs from.
            lights[role] = {btn: area, area, hit, state, def, index, hover: false, pressed: false, enabled: true};
        });

        const entry = {
            w,
            actor,
            box,
            lights,
            sf: 0,
            leftMask: null,
            rightMask: null,
            chromeCover: null,
            look: null,         // Chrome: {drawn, popup}, see _lookAtChrome()
            lookKey: '',
            lookId: 0,
            maskSpec: null,
            pressHoldId: 0,
            hoverHoldId: 0,
            groupHover: false,
            groupLeaveId: 0,
            hoverArmed: true,
            menu: null,
            wsigs: [],
            skipped: undefined,
            plate: null,
            fsShown: false,     // fullscreen: brought by the pointer at the top edge
            fsHideId: 0,
            fsRestId: 0,
            barOut: false,      // the fullscreen title bar is out, or on its way
            floating: null,     // frame before it was tiled
            tiled: false,
            alt: false,         // Option/Alt currently held while the group is hovered
            altPollId: 0,
            altClick: false,    // green pressed with Alt: release = fullscreen, no menu
        };

        // Pressed on a dot and let go elsewhere: the release still comes here.
        const isOver = (a, event) => {
            try {
                return actorContains(a, ...event.get_coords());
            } catch (_e) {
                return false;
            }
        };

        for (const [role, light] of Object.entries(lights)) {
            const a = light.hit;
            const setHover = inside => {
                if (light.hover === inside)
                    return;
                light.hover = inside;
                // Let go off the dot, its release never comes: without this it stays pressed, and the menu shut.
                if (inside && light.pressed && !(global.get_pointer()[2] & Clutter.ModifierType.BUTTON1_MASK)) {
                    light.pressed = false;
                    if (role === 'maximize')
                        this._cancelPressHold(entry);
                }
                this._onDotHover(entry, role);
            };
            a.connect('enter-event', (_a, ev) => {
                setHover(isOver(a, ev)); // a held button left behind gets an enter too
                return Clutter.EVENT_PROPAGATE;
            });
            a.connect('motion-event', (_a, ev) => {
                setHover(isOver(a, ev));
                return Clutter.EVENT_PROPAGATE;
            });
            a.connect('leave-event', () => {
                if (role === 'maximize')
                    entry.hoverArmed = true;
                setHover(false);
                return Clutter.EVENT_PROPAGATE;
            });
            a.connect('button-press-event', (_a, ev) => {
                if (ev.get_button() !== 1 || !light.enabled)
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
                const over = isOver(a, ev);
                this._onDotRelease(entry, role, over, coords);
                if (!over && this._entries.get(entry.w) === entry)
                    setHover(false);
                return Clutter.EVENT_STOP;
            });
        }

        entry.wsigs = [
            w.connect('position-changed', () => {
                this._noteFloating(entry);
                this._keepCovering(entry);
                this._syncAll();
            }),
            w.connect('size-changed', () => {
                this._noteFloating(entry);
                this._keepCovering(entry);
                if (!this._covers?.has(w))
                    this._onMaximized(entry); // maximized before it had a size
                this._syncAll();
            }),
            w.connect('notify::fullscreen', () => {
                entry.fsShown = false;
                entry.menu?.close('fullscreen-changed');
                this._keepCovering(entry);
                if (!entry.ownBefore)
                    this._onMaximized(entry);
                this._syncEntry(entry);
                const before = entry.ownBefore;
                if (before && !w.fullscreen) {
                    entry.ownBefore = null;
                    this._later(0, () => {
                        if (this._entries.get(w) === entry && !this._isFull(w))
                            this._putBack(entry, before, true);
                    });
                }
            }),
            w.connect('notify::maximized-horizontally', () => {
                this._onMaximized(entry);
                this._syncEntry(entry);
            }),
            w.connect('notify::maximized-vertically', () => {
                // Tiled to a half by the keyboard: that ends fullscreen. A whole maximize is for _onMaximized().
                this._later(0, () => {
                    if (this._covers?.has(w) && isPartlyMaximized(w) && !isMaximized(w)) {
                        entry.floating = this._formerOfCovering(entry);
                        this._covers.remove(w);
                        this._syncAll();
                    }
                });
                this._syncEntry(entry);
            }),
            w.connect('notify::minimized', () => {
                this._syncAll();
                if (w.minimized)
                    this._spaces?.minimized(w);
            }),
            w.connect('notify::appears-focused', () => !w.minimized && this._refreshVisuals(entry)),
            w.connect('notify::wm-class', () => this._syncEntry(entry)),
            w.connect('notify::title', () => (entry.barOut || entry.hello !== isHelloDialog(w)) && this._syncEntry(entry)),
            w.connect('workspace-changed', () => this._syncAll()),
            w.connect('unmanaging', () => this._untrack(w)),
        ];

        entry.plate = new St.Widget({name: 'typhon-tl-mask', reactive: true, visible: false});
        entry.plateTitle = new St.Label({name: 'typhon-tl-title'});
        entry.plateTitle.clutter_text.set({ellipsize: Pango.EllipsizeMode.END});
        entry.plate.add_child(entry.plateTitle);
        actor.add_child(entry.plate);
        actor.add_child(box);
        this._noteFloating(entry);
        return entry;
    }

    _onDotHover(entry, role) {
        const green = entry.lights.maximize;
        if (role === 'maximize') {
            if (green.hover && green.enabled && !entry.menu && !green.pressed && entry.hoverArmed) {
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
            entry.hoverArmed = false; // clicked: no menu until the pointer comes again
            // Option/Alt-click: fullscreen on release, no popover.
            entry.altClick = altHeld();
            if (entry.altClick) {
                this._refreshVisuals(entry);
                return;
            }
            // Press-hold (>= PRESS_HOLD_MS) opens the popover; a quick click toggles full screen.
            entry.pressHoldId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, PRESS_HOLD_MS, () => {
                entry.pressHoldId = 0;
                if (this._entries.get(entry.w) !== entry || !light.hover)
                    return GLib.SOURCE_REMOVE;
                light.pressed = false;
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
                    this._toggleFullscreen(w);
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
            } else if (wasPressed && inside) {
                this._toggleFullscreen(w); // held, but moved off the dot and back
            }
        } else if (wasPressed && inside && light.enabled) {
            if (role === 'close') {
                this._closeWindow(entry).catch(e => logError(e, 'typhon-window-controls: close'));
            } else if (role === 'minimize') {
                if (w.can_minimize?.() !== false)
                    w.minimize();
            }
        }
        this._refreshVisuals(entry);
    }

    /** Red. With a picture open over the whole app (its title bar is almost black then) it closes that first. */
    async _closeWindow(entry) {
        const {w} = entry;
        const again = GLib.get_monotonic_time() - (entry.viewerClosedAt ?? -Infinity) < 3 * GLib.USEC_PER_SEC;
        if (entry.maskSpec?.viewer && !again) {
            const f = w.get_frame_rect();
            const c = await this._pickColor(f.x + 118, f.y + 3).catch(() => null);
            if (!this._entries.has(w))
                return;
            if (c && Math.max(c.red, c.green, c.blue) <= 10) {
                entry.viewerClosedAt = GLib.get_monotonic_time();
                w.activate(global.get_current_time());
                this._keyboard ??= global.stage.get_context().get_backend().get_default_seat()
                    .create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
                for (const state of [Clutter.KeyState.PRESSED, Clutter.KeyState.RELEASED])
                    this._keyboard.notify_keyval(GLib.get_monotonic_time(), Clutter.KEY_Escape, state);
                return;
            }
        }
        w.delete(global.get_current_time());
    }

    _ensureCustomMasks(entry) {
        const spec = this._maskSpec(entry.w);
        entry.maskSpec = spec;
        if (!spec) {
            entry.leftMask?.hide();
            entry.rightMask?.hide();
            return;
        }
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

    _leaveHello(event) {
        const target = global.stage.get_event_actor(event);
        for (const {w, hello, actor} of [...this._entries.values()]) {
            if (hello && alive(actor) && !(target && actor.contains(target)))
                w.delete(global.get_current_time());
        }
    }

    /** Chrome's title bar on the fingerprint dialog: covered by the dialog's own colour, with the name in the middle. */
    _syncHelloBar(entry, on, ox, oy, frame, sf) {
        if (!on) {
            entry.helloBar?.hide();
            return;
        }
        // It takes the clicks: the buttons below it are not to be hit.
        entry.helloBar ??= new St.Label({name: 'typhon-tl-hello', text: HELLO_TITLE, reactive: true});
        const bar = entry.helloBar;
        if (!bar.get_parent())
            entry.actor.add_child(bar);
        bar.set_style(`background-color: ${this._dark ? '#1e1e20' : '#f6f6f8'}; color: #ff375f; font-size: 13px; ` +
            `font-weight: 700; text-align: center; padding-top: 11px; border-radius: 12px 12px 0 0;`);
        bar.set_position(Math.round(ox), Math.round(oy));
        bar.set_size(frame.width, HELLO_BAR_H * sf);
        entry.actor.set_child_above_sibling(bar, null);
        bar.show();
    }

    /** Looks at a Chrome window when it is new, and after a change of focus or theme. */
    _scheduleLook(entry, isChrome) {
        const key = isChrome ? `${entry.w.appears_focused} ${this._dark}` : '';
        if (key === entry.lookKey)
            return;
        entry.lookKey = key;
        if (entry.lookId)
            GLib.source_remove(entry.lookId);
        entry.lookId = 0;
        const next = i => {
            entry.lookId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, CHROME_LOOK_MS[i], () => {
                entry.lookId = 0;
                this._lookAtChrome(entry).catch(() => {});
                if (i + 1 < CHROME_LOOK_MS.length)
                    next(i + 1);
                return GLib.SOURCE_REMOVE;
            });
        };
        if (isChrome)
            next(0);
    }

    /**
     * Nothing but its pixels tells a Chrome pop-up from a window with tabs, or whether its own buttons are drawn or clear.
     * Read from the buffer it hands in itself, so the dots and the cover are not in the picture.
     */
    async _lookAtChrome(entry) {
        const {w, actor} = entry;
        if (!alive(actor) || !actor.mapped || w.minimized)
            return;
        const texture = actor.get_texture()?.get_texture()?.get_plane(0);
        if (!texture)
            return;
        const frame = w.get_frame_rect(), buf = w.get_buffer_rect();
        const scale = texture.get_width() / buf.width;
        const stream = Gio.MemoryOutputStream.new_resizable();
        const pixbuf = await Shell.Screenshot.composite_to_stream(texture,
            Math.round((frame.x - buf.x) * scale), Math.round((frame.y - buf.y) * scale),
            Math.ceil(CHROME_LOOK_W * scale), Math.ceil(CHROME_LOOK_H * scale), 1, null, 0, 0, 1, stream);
        stream.close(null);
        if (this._entries.get(w) !== entry || !alive(actor))
            return;
        const data = pixbuf.get_pixels(), row = pixbuf.get_rowstride(), n = pixbuf.get_n_channels();
        const at = (px, py) => data.subarray(Math.floor(py * scale) * row + Math.floor(px * scale) * n).subarray(0, n);
        const differ = (a, b) => Math.max(...[0, 1, 2].map(i => Math.abs(a[i] - b[i])));
        const bar = at(7, 14);
        if (n === 4 && bar[3] < 255)
            return;     // nothing painted yet
        let drawn = false;
        for (let py = 11; py < 23 && !drawn; py++) {
            for (let px = 9; px < 66 && !drawn; px++)
                drawn = differ(at(px, py), bar) > 40;
        }
        // The title bar of a pop-up ends 27 px down, a row of tabs reaches beyond 34.
        const look = {drawn, popup: differ(at(7, 31), bar) > 3};
        if (look.drawn === entry.look?.drawn && look.popup === entry.look?.popup)
            return;
        entry.look = look;
        this._syncEntry(entry);
    }

    /** Covers the buttons an app draws itself with live pixels of its window, see CHROME_DRAWN_BUTTONS. */
    _syncChromeButtons(entry, pieces, ox, oy, sf) {
        // The window's own surfaces: whatever is not one of ours.
        const ours = [entry.box, entry.plate, entry.backdrop, entry.leftMask, entry.rightMask, entry.chromeCover, entry.helloBar];
        const source = pieces ? entry.actor.get_children().find(c => !ours.includes(c)) : null;
        if (!source) {
            entry.chromeCover?.hide();
            return;
        }
        if (!entry.chromeCover) {
            entry.chromeCover = new Clutter.Actor({name: 'typhon-tl-mask'});
            pieces.forEach((_piece, i) => {
                // The first one also keeps clicks from the hidden buttons.
                const piece = new Clutter.Actor({clip_to_allocation: true, reactive: i === 0});
                piece.add_child(new Clutter.Clone());
                entry.chromeCover.add_child(piece);
            });
            entry.actor.insert_child_below(entry.chromeCover, entry.box);
        }
        pieces.forEach(({x, y, w, h, from: [fx, fy, fw, fh]}, i) => {
            const piece = entry.chromeCover.get_child_at_index(i);
            const clone = piece.get_first_child();
            piece.set_position(x * sf, y * sf);
            piece.set_size(w * sf, h * sf);
            if (clone.source !== source)
                clone.source = source;
            clone.set_scale(w / fw, h / fh);
            clone.set_position(-Math.round(ox + fx * sf) * w / fw, -Math.round(oy + fy * sf) * h / fh);
        });
        entry.chromeCover.set_position(Math.round(ox), Math.round(oy));
        // An X11 window puts its surface back on top when it gets a new one. The dots go above this in _syncEntry().
        entry.actor.set_child_above_sibling(entry.chromeCover, null);
        entry.chromeCover.show();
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
        // Off every display there is nothing to read, and GNOME Shell crashes trying (a window partly off screen).
        if (!Main.layoutManager.monitors.some(m => x >= m.x && x < m.x + m.width && y >= m.y && y < m.y + m.height))
            return Promise.resolve(null);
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
                const px = Math.floor(x), py = Math.floor(y);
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
            // An app with a light and a dark theme: any colour will do while nothing can be in front of it.
            const usable = top && (near(top, fallback) || (spec.themed && global.display.focus_window === entry.w));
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
        this._syncCovers();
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
            light.hit.set_size((DOT + GAP) * sf, HIT_H * sf);
            light.hit.set_position(Math.round((light.index * (DOT + GAP) - GAP / 2) * sf), Math.round((DOT - HIT_H) / 2 * sf));
            light.area.queue_repaint();
        }
    }

    _syncEntry(entry) {
        const {w, actor, box, lights} = entry;
        if (!alive(actor) || !alive(box))
            return;

        if (w.minimized) {
            // Nothing changes on a window on its way to the Dock: its buttons go along as they were.
            entry.menu?.close('minimized');
            this._forgetPointer(entry);
            this._syncFullscreen();
            return;
        }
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

        // Per-app placement (PLACEMENT table); null = app is not decorated at all.
        this._logWindowOnce(w);
        const place = this._placementFor(w);
        const covers = this._covers.has(w) && !full;
        this._syncBackdrop(entry, covers, ox, oy, frame);
        const hello = isHelloDialog(w);
        entry.hello = hello;
        let show = !hello && !skipped && place !== null && this._eligible(w) &&
            !this._shadowed(entry) && this._isMainOfClass(entry);

        // Fullscreen: no title bar of the window's own, so the dots come with a piece of it, and only on demand.
        const ownBar = full && FULLSCREEN_TITLEBAR_APPS.some(id => wmClassOf(w).includes(id));
        if (full && !ownBar && !entry.fsShown && !entry.menu)
            show = false;
        const plateVis = show && full && !ownBar;
        const leaving = this._slideTitleBar(entry, plateVis, full && !ownBar, FS_PLATE_H * sf);
        if (plateVis) {
            entry.plate.set_style(`background-color: ${this._dark ? 'rgb(40, 40, 42)' : 'rgb(236, 236, 236)'};`);
            entry.plate.set_position(Math.round(ox), Math.round(oy));
            entry.plate.set_size(frame.width, FS_PLATE_H * sf);
            // Beside the dots, not in the middle: that is the island's place when an alert comes.
            const label = entry.plateTitle;
            label.set_style(`font-size: 13px; font-weight: 600; color: ${this._dark ? 'rgba(255, 255, 255, 0.85)' : 'rgba(0, 0, 0, 0.8)'};`);
            label.set_text(w.get_title() ?? '');
            // Measured anew: with the size of the last title set, that size is what it would answer.
            label.set_size(-1, -1);
            const from = (2 * LEFT + GROUP_W) * sf;
            const [, natW] = label.get_preferred_width(-1);
            const [, natH] = label.get_preferred_height(-1);
            label.set_size(Math.min(natW, Math.max(0, frame.width * 0.3 - from)), natH);
            label.set_position(from, Math.round((FS_PLATE_H * sf - natH) / 2));
            if (entry.plate.get_parent() === actor)
                actor.set_child_above_sibling(entry.plate, null);
        }

        // Custom-drawn titlebar masks: shown exactly when the dots are shown.
        const maskVis = show && !full && Boolean(entry.maskSpec);
        if (maskVis && !entry.maskWasVis)
            this._scheduleMaskSample(entry, 250);
        entry.maskWasVis = maskVis;
        if (entry.leftMask && entry.maskSpec) {
            entry.leftMask.visible = maskVis;
            if (maskVis) {
                entry.leftMask.set_position(Math.round(ox + entry.maskSpec.x), Math.round(oy + entry.maskSpec.y));
                if (entry.leftMask.get_parent() === actor)
                    actor.set_child_above_sibling(entry.leftMask, null);
            }
        }
        if (entry.rightMask && entry.maskSpec) {
            entry.rightMask.visible = maskVis;
            if (maskVis) {
                entry.rightMask.set_position(
                    Math.round(ox + frame.width - entry.maskSpec.rx),
                    Math.round(oy + entry.maskSpec.ry)
                );
                if (entry.rightMask.get_parent() === actor)
                    actor.set_child_above_sibling(entry.rightMask, null);
            }
        }

        this._syncHelloBar(entry, hello && !wmClassOf(w).startsWith('typhon-'), ox, oy, frame, sf);
        const chrome = place === CHROME_TABSTRIP || place === CHROME_POPUP;
        this._scheduleLook(entry, chrome && show && !full);
        const pieces = !chrome ? entry.maskSpec?.live : entry.look?.drawn ? CHROME_DRAWN_BUTTONS : CHROME_CLEAR_BUTTONS;
        this._syncChromeButtons(entry, show && !full && pieces, ox, oy, sf);

        box.visible = show || leaving;
        if (show) {
            const maxed = Boolean(full || isMaximized(w));
            let topY = plateVis ? TOP : maxed ? place.yMax : place.y;
            // Top-left corner guard (windowed only; known mask apps such as Claude keep
            // their tuned spot): push the cluster down below the panel band.
            if (!full && !covers && !entry.maskSpec)
                topY += this._cornerShiftY(w, frame, topY, sf);
            box.set_position(
                Math.round(ox + (plateVis ? LEFT : place.x) * sf),
                Math.round(oy + topY * sf)
            );
        } else {
            entry.menu?.close('dots-hidden');
            this._forgetPointer(entry);
        }

        // As on macOS: no minimizing out of fullscreen, no green for a window of fixed size.
        lights.minimize.enabled = !full && !covers && w.can_minimize?.() !== false;
        lights.maximize.enabled = canResize(w);
        for (const light of [lights.minimize, lights.maximize]) {
            if (!light.enabled)
                light.pressed = false;
        }

        if (box.get_parent() === actor && actor.get_last_child() !== box)
            actor.set_child_above_sibling(box, null);

        this._refreshVisuals(entry);
        this._syncFullscreen();
    }

    /**
     * The title bar over a fullscreen app comes down with its dots, and goes up with them. True while it is
     * still on its way up, when the dots have to stay visible.
     */
    _slideTitleBar(entry, out, full, height) {
        const {plate, box} = entry;
        const parts = [plate, box];
        if (!full) {
            // out of fullscreen: the window has its own title bar, the dots are at their place at once
            entry.barOut = false;
            plate.visible = false;
            parts.forEach(a => a.remove_all_transitions());
            box.translation_y = plate.translation_y = 0;
            return false;
        }
        if (out === entry.barOut)
            return !out && plate.visible;
        entry.barOut = out;
        if (out && !plate.visible)
            parts.forEach(a => (a.translation_y = -height));
        // Both shown before they ease: a hidden actor jumps to the end instead.
        plate.visible = box.visible = true;
        const settle = () => {
            if (entry.barOut || !alive(plate) || !alive(box))
                return;
            plate.visible = box.visible = false;
            this._syncFullscreen();
        };
        const how = {translation_y: out ? 0 : -height, mode: Clutter.AnimationMode.EASE_OUT_CUBIC, duration: SLIDE_MS};
        box.ease(how);
        plate.ease({...how, onComplete: settle});
        return !out && plate.visible;
    }

    /** Hidden dots get no leave event: without this they would still count as hovered when they come back. */
    _forgetPointer(entry) {
        this._cancelHoverHold(entry);
        this._cancelPressHold(entry);
        this._cancelGroupLeave(entry);
        this._stopAltPoll(entry);
        entry.groupHover = false;
        entry.hoverArmed = true;
        entry.altClick = false;
        for (const light of Object.values(entry.lights))
            light.hover = light.pressed = false;
    }

    _refreshVisuals(entry) {
        this._scheduleMaskSample(entry);
        const {w, box, lights} = entry;
        if (!alive(box))
            return;

        const full = this._isFull(w);
        const groupHovered = entry.groupHover || Object.values(lights).some(l => l.hover) || Boolean(entry.menu);
        const focused = Boolean(w.has_focus?.() || global.display.focus_window === w || w.appears_focused);
        const grey = this._dark ? UNFOCUSED.dark : UNFOCUSED.light;
        // Option/Alt while hovering (windowed only): green shows "+" (zoom), like macOS.
        const plus = groupHovered && !full && entry.alt && !entry.menu;

        for (const [role, light] of Object.entries(lights)) {
            if (!alive(light.area))
                continue;

            let fill, edge;
            const pressedNow = light.pressed && light.hover;
            if (!light.enabled || (!focused && !groupHovered)) {
                // Disabled, or unfocused window: solid macOS grey, no colour edge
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
            // - Fullscreen: red × and green inward triangles; a disabled dot shows NO symbol
            light.state.kind = (groupHovered && light.enabled) ? light.def.kind : null;
            light.state.inward = full;
            light.state.plus = role === 'maximize' && plus;
            const key = `${fill}|${edge}|${light.state.kind}|${full}|${light.state.plus}|${light.state.ink}|${entry.sf}`;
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

    /** Whether `w` has the display to itself: covering it (the green button), or in the app's own fullscreen. */
    _isFull(w) {
        return Boolean(w.fullscreen) || Boolean(this._covers?.has(w));
    }

    _toggleFullscreen(w, name = 'fullscreen-toggle') {
        const target = !this._isFull(w);
        const entry = this._entries.get(w);
        if (!entry)
            return;
        try {
            if (target) {
                this._cover(entry);
                w.activate(global.get_current_time());
            } else {
                // Out of the app's own first: while in it, its size cannot be changed.
                const own = Boolean(w.fullscreen);
                if (own)
                    w.unmake_fullscreen();
                this._uncover(entry, own);
            }
        } catch (e) {
            this._logAction(name, false, `err=${e.message}`);
            return;
        }
        this._later(700, () => {
            if (!this._entries.has(w))
                return;
            this._logAction(name, this._isFull(w) === target, `fullscreen=${this._isFull(w)} own=${Boolean(w.fullscreen)}`);
        });
    }

    _isCovering(w) {
        const f = w.get_frame_rect();
        const m = global.display.get_monitor_geometry(w.get_monitor());
        return f.x === m.x && f.y === m.y && f.width === m.width && f.height === m.height;
    }

    /** Makes the window as large as its display, see covers.js. `before` is where it goes back to. */
    _cover(entry, before = null) {
        const {w} = entry;
        const maximized = isPartlyMaximized(w);
        before ??= {frame: maximized ? entry.floating ?? null : w.get_frame_rect(), tiled: Boolean(entry.tiled)};
        entry.uncovered = null;
        entry.ownBefore = null;
        const request = entry.request = (entry.request ?? 0) + 1;
        entry.coverTries = 0;
        if (maximized)
            callMaxFn(w, 'unmaximize');
        this._covers.add(w, before);
        const apply = () => {
            if (!this._covers?.has(w) || !this._entries.has(w) || w.fullscreen)
                return;
            const m = this._staysCovering(w) ? global.display.get_monitor_geometry(w.get_monitor()) : this._workArea(w);
            // as if by hand: only then may it lie under the place of the top bar
            w.move_resize_frame(true, m.x, m.y, m.width, m.height);
        };
        this._glide(entry, apply);
        this._syncAll();
        // Out of maximized, the app's own size can come after the one asked for.
        this._later(200, () => this._keepCovering(entry));
        // Its own space once it fills the display: nothing is seen of the move then.
        this._later(GLIDE_MS + 150, () => {
            if (this._entries.get(w) === entry && this._coversNow(w) && !entry.grabbed && entry.request === request)
                this._spaces.enter(w);
        });
        this._checkCovering(entry);
    }

    /** One that cannot take that size (a largest size, whole lines of text) goes fullscreen its own way. That can hide
     * its title bar, so only after a second round, and never for the room the top bar has in the overview. */
    _checkCovering(entry, again = false) {
        const {w, request} = entry;
        this._later(1200, () => {
            if (this._entries.get(w) !== entry || !this._coversNow(w) || w.fullscreen || entry.grabbed ||
                entry.request !== request || this._isCovering(w) || Main.overview.visible)
                return;
            if (again) {
                this._ownFullscreen(entry);
                return;
            }
            entry.coverTries = 0;
            this._keepCovering(entry);
            this._checkCovering(entry, true);
        });
    }

    _ownFullscreen(entry) {
        const f = entry.w.get_frame_rect();
        this._logAction('cover', false, `own fullscreen instead, got=${f.x},${f.y} ${f.width}x${f.height}`);
        entry.ownBefore = this._covers.get(entry.w);
        this._covers.remove(entry.w);
        entry.w.make_fullscreen();
    }

    /** For a window maximized since it opened: no former size is known, so a common one. */
    _commonFrame(wa) {
        return {
            x: Math.round(wa.x + wa.width / 6), y: Math.round(wa.y + wa.height / 6),
            width: Math.round(wa.width * 2 / 3), height: Math.round(wa.height * 2 / 3),
        };
    }

    /** The frame a window that covers its display had as an ordinary, untiled one. */
    _formerOfCovering(entry) {
        const before = this._covers.get(entry.w);
        return this._reachable(entry.w, (before.tiled ? null : before.frame) ?? entry.floating);
    }

    /** The place `frame`, or one within reach if the display it was on is gone. */
    _reachable(w, frame) {
        const wa = this._workArea(w);
        if (!frame || nearlyFills(frame, wa))
            return this._commonFrame(wa);
        const cx = frame.x + frame.width / 2;
        const cy = frame.y + frame.height / 2;
        if (Main.layoutManager.monitors.some(m => cx >= m.x && cx < m.x + m.width && cy >= m.y && cy < m.y + m.height))
            return frame;
        const width = Math.min(frame.width, wa.width);
        const height = Math.min(frame.height, wa.height);
        return {
            x: Math.max(wa.x, Math.min(frame.x, wa.x + wa.width - width)),
            y: Math.max(wa.y, Math.min(frame.y, wa.y + wa.height - height)),
            width, height,
        };
    }

    /** Back from covering the display to the place it had. `own`: it also just left the app's own fullscreen. */
    _uncover(entry, own = false) {
        const before = this._covers.get(entry.w);
        if (!before)
            return;
        this._covers.remove(entry.w);
        this._putBack(entry, before, own);
    }

    _putBack(entry, before, own) {
        const {w} = entry;
        const {x, y, width, height} = this._reachable(w, before.frame);
        entry.tiled = before.tiled;
        if (isPartlyMaximized(w))
            callMaxFn(w, 'unmaximize');
        const request = entry.request = (entry.request ?? 0) + 1;
        const apply = () => w.move_resize_frame(true, x, y, width, height);
        // The size from before the app's own fullscreen can come after this one.
        if (own) {
            this._later(140, () => {
                if (this._entries.get(w) === entry && entry.request === request && !this._isFull(w))
                    apply();
            });
        }
        this._glide(entry, apply);
        this._syncAll();
    }

    /** Whether `w` covers its display and is on top there. Under another window it is an ordinary one below the
     * top bar, which is back then. */
    _coversNow(w) {
        return Boolean(this._covers?.has(w)) && this._covers.on(w.get_monitor()) === w;
    }

    /** On another workspace it keeps the size too, or it would change on the way back in. */
    _staysCovering(w) {
        return Boolean(this._covers?.has(w)) && !w.minimized && this._covers.isOnTop(w);
    }

    /** Something (another work area, another display, out of a video) moved a window that covers its display. */
    _keepCovering(entry) {
        const {w} = entry;
        if (this._entries.get(w) !== entry || !this._staysCovering(w) || entry.coverId || entry.grabbed)
            return;
        if (this._isCovering(w)) {
            entry.coverTries = 0;
            return;
        }
        entry.coverId = this._later(40, () => {
            entry.coverId = 0;
            if (this._entries.get(w) !== entry || !this._staysCovering(w) || entry.grabbed || w.fullscreen ||
                isPartlyMaximized(w) || this._isCovering(w) || (entry.coverTries ?? 0) >= COVER_TRIES)
                return;
            entry.coverTries = (entry.coverTries ?? 0) + 1;
            const m = global.display.get_monitor_geometry(w.get_monitor());
            w.move_resize_frame(true, m.x, m.y, m.width, m.height);
        });
    }

    /** Maximized, a window would stop below the top bar. There is no such state here: it covers its display, however it
     * was asked for (opened that way, a double click on its title bar, the app itself). From there it goes back. */
    _onMaximized(entry) {
        const {w} = entry;
        if (!isMaximized(w))
            return;
        this._later(0, () => {
            if (this._entries.get(w) !== entry || !this._covers || !isMaximized(w) || w.fullscreen || entry.grabbed)
                return;
            if (!this._covers.has(w)) {
                // always on top or a dialog, the top bar would lie over it
                if (this._canTile(w) && this._covers.canCover(w)) {
                    entry.tiled = false;
                    this._cover(entry);
                }
                return;
            }
            const now = GLib.get_monotonic_time();
            const byUser = this._onTitleBar(w);
            if (!byUser) {
                entry.remaxed = (entry.remaxed ?? []).filter(at => now - at < REMAX_MS * 1000);
                entry.remaxed.push(now);
                if (entry.remaxed.length > REMAX_TRIES) {
                    this._ownFullscreen(entry);
                    return;
                }
            }
            callMaxFn(w, 'unmaximize');
            if (byUser)
                this._uncover(entry);
            else
                this._later(200, () => this._keepCovering(entry));
        });
    }

    /** Whether the user is at the title bar of `w` right now. Clicks on a window never reach the shell's stage. */
    _onTitleBar(w) {
        const [px, py] = global.get_pointer();
        const {x, y, width} = w.get_frame_rect();
        return px >= x && px < x + width && py >= y && py < y + TITLE_BAR_H * uiScale() &&
            global.backend.get_core_idle_monitor().get_idletime() < USER_ASKED_MS;
    }

    /** Which displays are covered now. */
    _syncCovers() {
        if (!this._covers)
            return;
        this._covers.sync();
        for (const [w, entry] of this._entries) {
            // It was sized for below the top bar while another window was over it.
            const covering = this._staysCovering(w);
            if (covering && !entry.covering) {
                entry.coverTries = 0;
                this._keepCovering(entry);
                this._checkCovering(entry);
            }
            entry.covering = covering;
            if (!this._covers.has(w) && !w.fullscreen && !entry.grabbed && !entry.ownBefore)
                this._spaces.leave(w);
        }
        this._spaces.sync();
    }

    /** A window with rounded corners would show what is behind it in the corners of the display. */
    _syncBackdrop(entry, on, x, y, frame) {
        if (!on) {
            if (alive(entry.backdrop))
                entry.backdrop.destroy();
            entry.backdrop = null;
            return;
        }
        if (!alive(entry.backdrop)) {
            entry.backdrop = new St.Widget({name: 'typhon-cover-backdrop', style: 'background-color: black;'});
            for (let i = 0; i < 4; i++)
                entry.backdrop.add_child(new St.Widget());
            entry.actor.insert_child_at_index(entry.backdrop, 0);
        }
        const halfW = Math.round(frame.width / 2), halfH = Math.round(frame.height / 2);
        entry.backdrop.set_position(x, y);
        entry.backdrop.set_size(frame.width, frame.height);
        entry.backdrop.get_children().forEach((part, i) => {
            part.set_position(i % 2 * halfW, Math.floor(i / 2) * halfH);
            part.set_size(halfW, halfH);
        });
        this._scheduleTint(entry);
    }

    /** The backdrop takes the window's own colours, at its top and its bottom, so the display has square corners:
     * one part a corner, as a side bar has its own colour. */
    _scheduleTint(entry) {
        entry.tintId ??= this._later(350, async () => {
            entry.tintId = null;
            const {w} = entry;
            for (const i of [0, 1, 2, 3]) {
                if (!alive(entry.backdrop) || !this._coversNow(w))
                    return;
                if (Main.overview.visible || entry.glide || entry.menu) {
                    this._scheduleTint(entry); // something else is in the way of its colours just now
                    return;
                }
                const f = w.get_frame_rect();
                const c = await this._pickColor(i % 2 ? f.x + f.width - 1 - CORNER_SAMPLE_X : f.x + CORNER_SAMPLE_X,
                    i > 1 ? f.y + f.height - 3 : f.y + 2);
                if (c && alive(entry.backdrop))
                    entry.backdrop.get_child_at_index(i).set_style(`background-color: rgb(${c.red}, ${c.green}, ${c.blue});`);
            }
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
    _workArea(w, mi = w.get_monitor()) {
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

    /** Displays the window can be sent to, by the name shown in the menu. */
    _otherDisplays(w) {
        const here = w.get_monitor();
        const others = Main.layoutManager.monitors.filter(m => m.index !== here);
        return others.map(({index}) => ({
            index,
            name: others.length > 1 ? `màn hình ${index + 1}`
                : index === Main.layoutManager.primaryIndex ? 'màn hình chính' : 'màn hình ngoài',
        }));
    }

    /** A layout region (fractions) in pixels, with the same margin around and between the windows. */
    _tileRect(wa, [fx, fy, fw, fh]) {
        const g = TILE_GAP * uiScale();
        const at = (start, length, f) => Math.round(start + g + f * (length - g));
        const x = at(wa.x, wa.width, fx);
        const y = at(wa.y, wa.height, fy);
        return {
            x, y,
            width: at(wa.x, wa.width, fx + fw) - g - x,
            height: at(wa.y, wa.height, fy + fh) - g - y,
        };
    }

    /** Remember where a window is while nothing arranges it. */
    _noteFloating(entry) {
        const {w} = entry;
        if (entry.tiled || this._isFull(w) || isPartlyMaximized(w))
            return;
        const f = w.get_frame_rect();
        const wa = this._workArea(w);
        if (f.width > 0 && f.height > 0 && !nearlyFills(f, wa))
            entry.floating = f;
    }

    _canTile(w) {
        const entry = this._entries.get(w);
        return Boolean(entry) && canResize(w) && this._eligible(w);
    }

    /** Menu option `id` for window `w`. Tiles are fractions of the work area (screen minus the top bar and dock). */
    _tile(w, id, monitor = w.get_monitor()) {
        try {
            const entry = this._entries.get(w);
            if (id.startsWith('display-')) {
                const target = Number(id.slice('display-'.length));
                w.move_to_monitor(target);
                this._later(300, () => this._logAction(id, this._entries.has(w) && w.get_monitor() === target));
                return;
            }
            const now = global.get_current_time();
            const wa = this._workArea(w, monitor);
            const covered = this._covers.get(w);
            const before = covered ?? entry?.ownBefore;
            if (id === 'fill' && covered && w.get_monitor() === monitor) {
                entry.coverTries = 0;
                this._keepCovering(entry);
                w.activate(now);
                return;
            }
            if (before) {
                // Arranged straight from fullscreen: "former size" is the one before that.
                entry.ownBefore = null;
                if (!before.tiled && before.frame)
                    entry.floating = this._reachable(w, before.frame);
            }
            this._covers.remove(w);
            // back on its desktop first: a layout for several windows takes the others from there
            this._spaces.leave(w);
            if (id === 'center') {
                // a tile or the whole screen has nothing to centre: the size from before that
                const arranged = Boolean(before) || entry.tiled || isPartlyMaximized(w);
                const size = arranged ? entry.floating ?? this._commonFrame(wa) : w.get_frame_rect();
                entry.tiled = false;
                this._applyFrame(w, id, () => {
                    const area = this._workArea(w, monitor); // see below
                    const width = Math.min(size.width, area.width);
                    const height = Math.min(size.height, area.height);
                    return {
                        x: Math.round(area.x + (area.width - width) / 2),
                        y: Math.round(area.y + (area.height - height) / 2), width, height,
                    };
                }, true, Boolean(before));
                w.activate(now);
                return;
            }
            if (id === 'restore') {
                const rect = entry?.floating;
                if (!rect)
                    return;
                // dragged to an edge, it was half off the screen by then
                const x = Math.max(wa.x, Math.min(rect.x, wa.x + wa.width - rect.width));
                const y = Math.max(wa.y, Math.min(rect.y, wa.y + wa.height - rect.height));
                this._applyFrame(w, id, () => ({x, y, width: rect.width, height: rect.height}), true);
                entry.tiled = false;
                w.activate(now);
                return;
            }
            if (id === 'fill') {
                if (w.fullscreen)
                    w.unmake_fullscreen();
                if (w.get_monitor() !== monitor)
                    w.move_to_monitor(monitor);
                // from a tile or dragged up out of fullscreen: the size it had before that
                const frame = (covered?.tiled ? null : covered?.frame) ?? entry.floating ?? w.get_frame_rect();
                entry.tiled = false;
                this._cover(entry, {frame, tiled: false});
                w.activate(now);
                return;
            }
            const regions = TILE_REGIONS.get(id);
            if (!regions) {
                this._logAction(id, false, 'err=unknown-layout');
                return;
            }
            const windows = [w, ...this._recentWindows(w)].slice(0, regions.length);
            windows.forEach((win, i) => {
                const e = this._entries.get(win);
                e.floating ??= this._commonFrame(wa);
                e.tiled = true;
                // measured when it is applied: out of fullscreen, the top bar takes its room back a moment later
                this._applyFrame(win, i ? `${id}/${i + 1}` : id,
                    () => this._tileRect(this._workArea(win, monitor), regions[i]), true, Boolean(before));
                if (i)
                    win.raise();
            });
            w.activate(now);
        } catch (e) {
            this._logAction(id, false, `err=${e.message}`);
        }
    }

    /** Shows where the layout `id` of the menu puts the window; null: nothing is pointed at. */
    _previewTile(w, id) {
        const region = TILE_REGIONS.get(id)?.[0];
        if (!region) {
            this._preview?.close();
            return;
        }
        if (!this._preview)
            this._preview = newTilePreview();
        openTilePreview(this._preview, w, id === 'fill' ? global.display.get_monitor_geometry(w.get_monitor()) : this._tileRect(this._workArea(w), region),
            w.get_monitor());
        // the window it is for is in the way here, unlike in a drag
        global.window_group.set_child_above_sibling(this._preview, null);
    }

    /** Other windows on the same display and workspace that can be tiled, most recently used first. */
    _recentWindows(w) {
        const monitor = w.get_monitor();
        return global.display.get_tab_list(Meta.TabList.NORMAL, w.get_workspace())
            .filter(o => o !== w && !o.minimized && !this._isFull(o) && o.get_monitor() === monitor && this._canTile(o));
    }

    /** `rectFor()` is where it goes. `settling`: the state it was in is still being left, so ask again. */
    _applyFrame(w, layout, rectFor, prepare, settling = false) {
        const resizable = canResize(w);
        const changed = (prepare ? this._prepareTile(w) : false) || settling;
        const target = () => {
            const rect = rectFor();
            if (resizable)
                return rect;
            // can only move: keep the current size, place it at the target's corner
            const {width, height} = w.get_frame_rect();
            return {x: rect.x, y: rect.y, width, height};
        };
        const entry = this._entries.get(w);
        const request = entry ? entry.request = (entry.request ?? 0) + 1 : 0;
        const apply = () => {
            // moved by hand or arranged again meanwhile
            if (!entry || this._entries.get(w) !== entry || entry.request !== request)
                return;
            const {x, y, width, height} = target();
            w.move_resize_frame(true, x, y, width, height);
        };
        this._glide(entry, apply);
        // Leaving fullscreen / maximized is async on Wayland: the client's ack of the
        // restore can land after our request and put the old size back. Re-apply once.
        if (changed)
            this._later(140, apply);
        // An app with a minimum size larger than the tile (Zalo, Calculator) refuses it and stays where it was:
        // put it at the tile's corner, pushed back inside the work area.
        this._later(320, () => {
            if (!entry || this._entries.get(w) !== entry || entry.request !== request)
                return;
            const {x, y, width, height} = target();
            const f = w.get_frame_rect();
            if (f.width <= width + 4 && f.height <= height + 4)
                return;
            const wa = this._workArea(w);
            w.move_frame(true, Math.max(wa.x, Math.min(x, wa.x + wa.width - f.width)),
                Math.max(wa.y, Math.min(y, wa.y + wa.height - f.height)));
        });
        this._verifyTile(w, layout, target, resizable ? '' : 'not-resizable(move-only)');
    }

    /** `apply` gives the window another place and size: let it glide there, as GNOME Shell does for maximizing. */
    _glide(entry, apply) {
        const {w, actor} = entry;
        const from = w.get_frame_rect();
        if (!St.Settings.get().enable_animations || w.minimized || !w.showing_on_its_workspace() ||
            actor.__animationInfo || !actor.visible || !from.width || !from.height) {
            apply();
            return;
        }
        entry.glide?.stop();
        let content = null;
        try {
            content = actor.paint_to_content(from);
        } catch (_e) {}
        const old = content && new St.Widget({content, reactive: false});
        if (old) {
            old.set_offscreen_redirect(Clutter.OffscreenRedirect.ALWAYS);
            old.set_position(from.x, from.y);
            old.set_size(from.width, from.height);
        }
        const glide = {ids: [], timer: 0};
        const stop = glide.stop = () => {
            if (entry.glide !== glide)
                return;
            entry.glide = null;
            glide.ids.splice(0).forEach(id => w.disconnect(id));
            if (glide.timer)
                GLib.source_remove(glide.timer);
            old?.destroy();
            if (alive(actor) && glide.moving) {
                actor.remove_all_transitions();
                actor.set_scale(1, 1);
                actor.translation_x = 0;
                actor.translation_y = 0;
            }
        };
        const start = () => {
            if (glide.moving || entry.glide !== glide)
                return;
            const to = w.get_frame_rect();
            if (to.equal(from))
                return;
            // another animation (out of maximized) already does it
            if (actor.__animationInfo || !alive(actor)) {
                stop();
                return;
            }
            glide.moving = true;
            const buf = w.get_buffer_rect();
            const sx = from.width / to.width;
            const sy = from.height / to.height;
            const how = {duration: GLIDE_MS, mode: Clutter.AnimationMode.EASE_OUT_CUBIC};
            actor.set_pivot_point(0, 0);
            actor.set_scale(sx, sy);
            actor.translation_x = from.x - buf.x - sx * (to.x - buf.x);
            actor.translation_y = from.y - buf.y - sy * (to.y - buf.y);
            if (old) {
                global.window_group.insert_child_above(old, actor);
                old.ease({x: to.x, y: to.y, scale_x: 1 / sx, scale_y: 1 / sy, opacity: 0, ...how});
            }
            actor.ease({scale_x: 1, scale_y: 1, translation_x: 0, translation_y: 0, ...how, onStopped: stop});
        };
        entry.glide = glide;
        // On Wayland the new frame comes once the app has drawn itself at the new size.
        glide.ids = [w.connect('size-changed', start), w.connect('position-changed', start)];
        glide.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 600, () => {
            glide.timer = 0;
            if (!glide.moving)
                stop();
            return GLib.SOURCE_REMOVE;
        });
        apply();
        start();
    }

    _verifyTile(w, layout, target, note = '') {
        this._later(450, () => {
            if (!this._entries.has(w)) {
                this._logAction(layout, false, 'err=window-gone-before-verify');
                return;
            }
            const f = w.get_frame_rect();
            const rect = target();
            const ok = Math.abs(f.x - rect.x) <= 4 && Math.abs(f.y - rect.y) <= 4 &&
                Math.abs(f.width - rect.width) <= 48 && Math.abs(f.height - rect.height) <= 48;
            this._logAction(layout, ok,
                `want=${rect.x},${rect.y} ${rect.width}x${rect.height} got=${f.x},${f.y} ${f.width}x${f.height}${note ? ` ${note}` : ''}`);
        });
    }

    _openMenu(entry, openedBy = 'press') {
        const {w, lights} = entry;
        if (entry.menu || !alive(lights.maximize.btn) || !entry.box.visible || !lights.maximize.enabled)
            return;
        this._cancelHoverHold(entry);
        this._cancelPressHold(entry);

        const full = this._isFull(w);
        let pop = null;
        const onClosed = () => {
            if (entry.menu === pop)
                entry.menu = null;
            if (this._entries.get(w) !== entry)
                return;
            // Closed over the dot, it must not open again at once; closed elsewhere, the next hover opens it.
            entry.hoverArmed = !actorContains(lights.maximize.hit, ...global.get_pointer());
            entry.groupHover = false;
            for (const l of Object.values(lights)) {
                l.pressed = false;
                l.hover = false;
            }
            this._refreshVisuals(entry);
        };

        pop = new TilePopover({
            anchor: lights.maximize.btn,
            hit: lights.maximize.hit,
            w,
            openedBy,
            full,
            displays: full ? [] : this._otherDisplays(w),
            // The filled thumbnail is the whole display too: under the top bar it looked like a failed fullscreen.
            onPick: id => id === 'fullscreen' || (id === 'fill' && !full) ? this._toggleFullscreen(w)
                : this._tile(w, id),
            onPoint: id => this._previewTile(w, id),
            onAnchorClick: () => this._toggleFullscreen(w),
            onClosed,
        });
        entry.menu = pop;
        this._refreshVisuals(entry);
    }

    _untrack(w) {
        const entry = this._entries.get(w);
        if (!entry)
            return;
        entry.glide?.stop();
        this._entries.delete(w);
        this._covers?.remove(w);
        if (!Main.sessionMode.isLocked)
            this._spaces?.closed(w);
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
        if (entry.lookId) {
            GLib.source_remove(entry.lookId);
            entry.lookId = 0;
        }
        if (entry.fsHideId) {
            GLib.source_remove(entry.fsHideId);
            entry.fsHideId = 0;
        }
        if (entry.fsRestId) {
            GLib.source_remove(entry.fsRestId);
            entry.fsRestId = 0;
        }
        for (const actor of [entry.box, entry.plate, entry.backdrop, entry.leftMask, entry.rightMask, entry.chromeCover, entry.helloBar]) {
            if (alive(actor)) {
                try { actor.get_parent()?.remove_child(actor); } catch (_e) {}
                try { actor.destroy(); } catch (_e) {}
            }
        }
        // the other windows of the app may get their dots back
        this._syncAll();
        this._syncFullscreen();
    }
}
