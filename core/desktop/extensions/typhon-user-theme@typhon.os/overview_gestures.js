// SPDX-License-Identifier: GPL-3.0-or-later
// Touchpad swipes, each doing one thing:
//   three fingers up/down   the overview (windows, workspaces) and back; nothing in the app menu
//   three fingers sideways  the next workspace (GNOME's own gesture)
//   four fingers up/down    the app menu and back, nothing else on screen; sideways does nothing
//
// GNOME keeps desktop (0), overview (1) and app menu (2) on one line, so a swipe to the menu went through the
// overview, and the menu kept a strip of workspaces on top. Here the menu is reached directly and stands alone.

import Clutter from 'gi://Clutter';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {ControlsState} from 'resource:///org/gnome/shell/ui/overviewControls.js';

const {HIDDEN, WINDOW_PICKER, APP_GRID} = ControlsState;
// As GNOME's swipe tracker, which decides on the same event as this does.
const DIRECTION_THRESHOLD = 16;
const SCROLLING = 1; // State in GNOME's swipeTracker.js
// Fingers never leave the touchpad all at once: what is left of a four-finger swipe is no new swipe.
const FINGERS_LEAVING_MS = 400;

export class OverviewGestures {
    constructor() {
        this._fingers = 3;
        this._swipe = {dx: 0, dy: 0, decided: false, blocked: false};
        this._fourEnded = -Infinity;
        this._direct = false; // between desktop and menu, without the overview
        this._patched = [];
        this._stageId = global.stage.connect('captured-event::touchpad', (_stage, event) => this._onTouchpad(event));

        const controls = Main.overview._overview?.controls;
        if (!controls)
            return;
        this._controls = controls;
        this._state = controls._stateAdjustment;
        const self = this;

        this._patch(controls, 'gestureBegin', () => tracker => self._gestureBegin(tracker));
        this._patch(this._state, 'getStateTransitionParams', orig => function () {
            return self._transitionParams(orig.call(this));
        });
        this._patch(controls, '_getThumbnailsBoxParams', orig => function () {
            return self._skipsOverview() ? [0, 1, 0] : orig.call(this);
        });
        this._patch(controls, '_update', orig => function () {
            orig.call(this);
            self._syncWorkspaces();
        });
        // The menu takes the room of the workspace strip.
        this._patch(controls.layout_manager, '_getAppDisplayBoxForState', orig => function (state, box, search, dash, strip, ...rest) {
            const none = strip.copy();
            none.set_size(strip.get_width(), 0);
            return orig.call(this, state, box, search, dash, none, ...rest);
        });
        // A swipe down on the desktop ends without having shown anything: GNOME then throws on hiding it.
        this._patch(Main.overview, '_changeShownState', orig => function (state) {
            if (this._shownState === 'HIDDEN' && (state === 'HIDING' || state === 'HIDDEN'))
                return;
            orig.call(this, state);
        });
        this._hiddenId = Main.overview.connect('hidden', () => (this._direct = false));
        // A swipe held at its end until the fingers lift changes no value any more.
        this._progressId = this._state.connect('notify::gesture-in-progress', () => this._syncWorkspaces());
        controls.layout_manager.layout_changed();
    }

    _patch(object, name, wrap) {
        const own = Object.hasOwn(object, name) ? object[name] : null;
        this._patched.push([object, name, own]);
        object[name] = wrap(object[name]);
    }

    _onTouchpad(event) {
        if (event.type() !== Clutter.EventType.TOUCHPAD_SWIPE)
            return Clutter.EVENT_PROPAGATE;
        const fingers = event.get_touchpad_gesture_finger_count();
        const phase = event.get_gesture_phase();
        if (phase === Clutter.TouchpadGesturePhase.BEGIN) {
            const since = event.get_time() - this._fourEnded;
            const leftover = fingers < 4 && since >= 0 && since < FINGERS_LEAVING_MS;
            this._swipe = {dx: 0, dy: 0, decided: leftover, blocked: leftover};
        }
        if (fingers < 3)
            return Clutter.EVENT_PROPAGATE;
        // A finger joined or left.
        if (phase === Clutter.TouchpadGesturePhase.CANCEL) {
            if (fingers >= 4)
                this._fourEnded = event.get_time();
            this._dropMomentum();
        }
        this._fingers = fingers;

        const swipe = this._swipe;
        if (!swipe.decided) {
            const [dx, dy] = event.get_gesture_motion_delta_unaccelerated();
            swipe.dx += dx;
            swipe.dy += dy;
            swipe.decided = Math.hypot(swipe.dx, swipe.dy) >= DIRECTION_THRESHOLD;
            const sideways = Math.abs(swipe.dx) > Math.abs(swipe.dy);
            // The menu opens and closes with four fingers only.
            swipe.blocked = swipe.decided && (fingers >= 4 ? sideways : !sideways && this._settled() === APP_GRID);
        }
        return swipe.blocked ? Clutter.EVENT_STOP : Clutter.EVENT_PROPAGATE;
    }

    /** GNOME would finish a cancelled swipe on its momentum; it settles on the nearest place instead. */
    _dropMomentum() {
        const trackers = [Main.overview._swipeTracker, Main.wm._workspaceAnimation?._swipeTracker,
            this._controls?._workspacesDisplay?._swipeTracker, this._controls?._appDisplay?._swipeTracker];
        for (const tracker of trackers) {
            if (tracker?._state === SCROLLING)
                tracker._history.reset();
        }
    }

    /** Where the overview is, or is on its way to. */
    _settled() {
        const transition = this._state?.get_transition('value');
        return transition ? transition.get_interval().peek_final_value() : Math.round(this._state?.value ?? HIDDEN);
    }

    _gestureBegin(tracker) {
        const value = this._state.value;
        const settled = this._settled();

        let points;
        if (settled === APP_GRID)
            points = this._direct || value === APP_GRID ? [HIDDEN, APP_GRID] : [HIDDEN, WINDOW_PICKER, APP_GRID];
        else if (this._fingers >= 4)
            points = settled === WINDOW_PICKER ? [HIDDEN, WINDOW_PICKER, APP_GRID] : [HIDDEN, APP_GRID];
        else
            points = [HIDDEN, WINDOW_PICKER];
        this._direct = !points.includes(WINDOW_PICKER);

        this._state.remove_transition('value');
        tracker.confirmSwipe(global.screen_height, points, value, settled);
        this._controls.prepareToEnterOverview();
        this._state.gestureInProgress = true;
    }

    /** One stretch from desktop to menu, where GNOME would stop over at the overview. */
    _transitionParams(params) {
        if (!this._direct || !params.transitioning)
            return params;
        const target = this._state.get_transition('value')?.get_interval().peek_final_value();
        if (target === WINDOW_PICKER)
            return params;
        const progress = params.currentState / APP_GRID;
        return target === HIDDEN
            ? {...params, initialState: APP_GRID, finalState: HIDDEN, progress: 1 - progress}
            : {...params, initialState: HIDDEN, finalState: APP_GRID, progress};
    }

    _skipsOverview() {
        const {initialState, finalState} = this._state.getStateTransitionParams();
        return Math.abs(finalState - initialState) === APP_GRID;
    }

    /** The workspaces fade out on the way to the menu, and are gone (not clickable) once there. */
    _syncWorkspaces() {
        const display = this._controls._workspacesDisplay;
        const {initialState, finalState, currentState} = this._state.getStateTransitionParams();
        if (currentState === APP_GRID && finalState === APP_GRID && !this._state.gestureInProgress) {
            display.hide();
            return;
        }
        if (!display.visible && Main.overview.visible)
            display.show();
        if (this._controls._searchController.searchActive)
            return;
        const from = Math.min(initialState, finalState);
        const toMenu = Math.max(initialState, finalState) === APP_GRID
            ? (currentState - from) / (APP_GRID - from) : 0;
        display.remove_transition('opacity');
        display.opacity = Math.round(255 * Math.max(0, 1 - 1.6 * toMenu));
    }

    destroy() {
        global.stage.disconnect(this._stageId);
        if (this._hiddenId)
            Main.overview.disconnect(this._hiddenId);
        for (const [object, name, own] of this._patched.reverse()) {
            if (own)
                object[name] = own;
            else
                delete object[name];
        }
        if (this._controls) {
            this._state.disconnect(this._progressId);
            this._controls._workspacesDisplay.opacity = 255;
            this._controls.layout_manager.layout_changed();
        }
    }
}
