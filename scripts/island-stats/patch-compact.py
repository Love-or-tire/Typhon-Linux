#!/usr/bin/env python3
"""Add CPU · RAM · temperature to the resting Dynamic Island. Usage: patch-compact.py <extension dir>"""
import sys, pathlib, shutil
ext = pathlib.Path(sys.argv[1]); here = pathlib.Path(__file__).parent
p = ext / 'src/compact.js'; s = p.read_text()
if 'systemStats' in s:
    sys.exit('already patched')
def rep(old, new):
    global s
    assert s.count(old) == 1, old[:60]
    s = s.replace(old, new)
rep("import {watchClock} from './wallClock.js';",
    "import {watchClock} from './wallClock.js';\nimport {systemStats} from './systemStats.js';")
rep("""        this._barQuickCluster.add_child(this._weatherBtn);
        this._barQuickCluster.add_child(this._aiBtn);
""", """        this._barQuickCluster.add_child(this._weatherBtn);
        this._barQuickCluster.add_child(this._aiBtn);
        // Typhon: CPU · RAM · temperature, resting on the right when no activity holds it.
        this._statsBox = new St.BoxLayout({style_class: 'isle-compact-stats', y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._statLabels = {};
        for (const key of ['cpu', 'memory', 'temperature']) {
            const label = new St.Label({style_class: `isle-compact-stat isle-compact-stat-${key}`, y_align: Clutter.ActorAlign.CENTER, text: '–'});
            label.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
            this._statLabels[key] = label;
            this._statsBox.add_child(label);
        }
        this._barQuickCluster.add_child(this._statsBox);
        this._unwatchStats = systemStats().watch(state => this._onStats(state));
""")
rep("""        this._barQuickCluster.visible = false;
        let right = second""", """        this._barQuickCluster.visible = false;
        this._statsBox.visible = false;
        let right = second""")
rep("""        this._privacyDots.update(dots);
        if (this._right.child !== right)""", """        // Typhon: nothing else on the right, the system's load rests there.
        if (!right && !primary) {
            this._statsBox.visible = true;
            this._barQuickCluster.visible = true;
            right = this._barQuickCluster;
        }
        this._privacyDots.update(dots);
        if (this._right.child !== right)""")
rep("""    _onDestroy() {
        this._stopClock();""", """    /** Typhon: new readings; refitted only when shown, and only if the text's width changed. */
    _onStats({cpu, memory, temperature}) {
        const set = (key, text) => {
            if (this._statLabels[key].text !== text)
                this._statLabels[key].text = text;
        };
        set('cpu', cpu === null ? 'CPU –' : `CPU ${cpu}%`);
        set('memory', memory === null ? 'RAM –' : `RAM ${memory}%`);
        set('temperature', temperature === null ? '–°' : `${temperature}°`);
        this._statLabels.temperature.set_style_class_name(
            `isle-compact-stat isle-compact-stat-temperature${temperature >= 85 ? ' isle-compact-stat-hot' : ''}`);
        if (this._statsBox.visible && this.get_stage()) {
            const before = this.preferredWidth;
            this._fit();
            if (this.preferredWidth !== before)
                this.emit('width-changed');
        }
    }

    _onDestroy() {
        this._unwatchStats?.();
        this._unwatchStats = null;
        this._stopClock();""")
p.write_text(s)
shutil.copy(here / 'systemStats.js', ext / 'src/systemStats.js')
with open(ext / 'stylesheet.css', 'a') as css:
    css.write('''
/* Typhon: CPU · RAM · temperature on the resting island. Tabular figures keep its width still as the numbers change. */
.isle-compact-stats { spacing: 7px; padding: 0 2px; }
.isle-compact-stat { font-size: 11.5px; font-weight: 600; font-feature-settings: "tnum"; color: rgba(255,255,255,0.78); }
.isle-compact-in-bar .isle-compact-stat { font-size: 11px; }
.isle-compact-stat-temperature { color: rgba(255,255,255,0.92); }
.isle-compact-stat-hot { color: #ff6961; }
''')
print('patched', ext)
