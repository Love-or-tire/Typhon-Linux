// Typhon window controls: loader.
//
// The real code lives in window-controls.js and is imported with a cache-busting
// query each time the extension is enabled. GNOME Shell caches ES modules by URI, so
// a plain static import would keep running the OLD window-controls.js after an
// edit until the next login. macos_unifier.js in typhon-user-theme uses the same trick.
//
// v3: generation token. enable() can be called twice in a row (seen in the journal:
// two "loader v2 enable" lines with no disable between). Each call started its own
// async import and BOTH resolved, leaking a second controller that drew a second,
// stacked set of traffic lights on every window. Only the newest import may install.

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

export default class TyphonWindowControls extends Extension {
    enable() {
        this._gen = (this._gen ?? 0) + 1;
        const gen = this._gen;
        this._enabled = true;
        // Tear down any controller still alive from a previous enable().
        this._controls?.disable();
        this._controls = null;
        log('typhon-window-controls: loader v3 enable');
        const uri = this.dir.get_child('window-controls.js').get_uri();
        import(`${uri}?t=${Date.now()}`)
            .then(mod => {
                if (!this._enabled || gen !== this._gen)
                    return;
                this._controls?.disable();
                this._controls = new mod.MacOSWindowControls();
                this._controls.enable();
            })
            .catch(err => console.error('typhon-window-controls load error:', err));
    }

    disable() {
        this._enabled = false;
        this._gen = (this._gen ?? 0) + 1;
        this._controls?.disable();
        this._controls = null;
    }
}
