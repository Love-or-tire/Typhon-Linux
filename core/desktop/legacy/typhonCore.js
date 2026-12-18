import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from './main.js';
import * as PanelMenu from './panelMenu.js';

const CORE_DIR = '/usr/share/typhon/core';
const MODULES = [
    'typhon-theme',
    'typhon-blur',
    'typhon-dock',
    'typhon-tray',
    'typhon-tiling',
    'typhon-desktop',
    'typhon-lamp',
    'airdrop',
];

const loaded = [];
const cssFiles = [];
let applyingStylesheets = false;
let statsIndicator = null;
let statsTimerId = 0;
let prevIdle = 0;
let prevTotal = 0;

function applyStylesheets() {
    if (applyingStylesheets)
        return;
    const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
    if (!theme)
        return;
    applyingStylesheets = true;
    try {
        for (const cssFile of cssFiles) {
            try {
                theme.load_stylesheet(cssFile);
            } catch (e) {
                logError(e, `TyphonCore stylesheet ${cssFile.get_path()}`);
            }
        }
    } finally {
        applyingStylesheets = false;
    }
}

function readText(path) {
    try {
        const [ok, bytes] = GLib.file_get_contents(path);
        return ok ? new TextDecoder().decode(bytes) : '';
    } catch (_e) {
        return '';
    }
}

function readCpuPercent() {
    const line = readText('/proc/stat').split('\n')[0] ?? '';
    const parts = line.trim().split(/\s+/).slice(1).map(Number);
    if (parts.length < 4)
        return 0;
    const idle = parts[3] + (parts[4] ?? 0);
    const total = parts.reduce((a, b) => a + b, 0);
    const dIdle = idle - prevIdle;
    const dTotal = total - prevTotal;
    prevIdle = idle;
    prevTotal = total;
    if (dTotal <= 0)
        return 0;
    return Math.round(100 * (1 - dIdle / dTotal));
}

function readRamPercent() {
    const text = readText('/proc/meminfo');
    let total = 0;
    let avail = 0;
    for (const line of text.split('\n')) {
        if (line.startsWith('MemTotal:'))
            total = parseInt(line.split(/\s+/)[1], 10) || 0;
        else if (line.startsWith('MemAvailable:'))
            avail = parseInt(line.split(/\s+/)[1], 10) || 0;
    }
    if (total <= 0)
        return 0;
    return Math.round(100 * (1 - avail / total));
}

function readTempC() {
    let maxMilli = 0;
    for (let i = 0; i < 12; i++) {
        const raw = readText(`/sys/class/thermal/thermal_zone${i}/temp`).trim();
        if (!raw)
            continue;
        const val = parseInt(raw, 10);
        if (!Number.isNaN(val) && val > maxMilli && val < 130000)
            maxMilli = val;
    }
    return maxMilli > 0 ? Math.round(maxMilli / 1000) : 0;
}

function readBattery() {
    try {
        const dir = Gio.File.new_for_path('/sys/class/power_supply');
        const enumerator = dir.enumerate_children('standard::name', Gio.FileQueryInfoFlags.NONE, null);
        try {
            let info;
            while ((info = enumerator.next_file(null)) !== null) {
                const name = info.get_name();
                if (!name.startsWith('BAT'))
                    continue;
                const base = `/sys/class/power_supply/${name}`;
                const cap = parseInt(readText(`${base}/capacity`).trim(), 10);
                const status = readText(`${base}/status`).trim();
                if (!Number.isNaN(cap))
                    return {cap, charging: status === 'Charging' || status === 'Full' || status === 'Not charging'};
            }
        } finally {
            try {
                enumerator.close(null);
            } catch (_e) {}
        }
    } catch (_e) {}
    return null;
}

const NEON_PURPLE = '#D946FF';
const BAT_CYAN = '#00E5FF';
const BAT_URANIUM = '#39FF14';
const BAT_SAVER = '#FFA500';
const BAT_LOW = '#FF2E2E';

function readPowerProfile() {
    try {
        const res = Gio.DBus.system.call_sync(
            'org.freedesktop.UPower.PowerProfiles',
            '/org/freedesktop/UPower/PowerProfiles',
            'org.freedesktop.DBus.Properties',
            'Get',
            new GLib.Variant('(ss)', ['org.freedesktop.UPower.PowerProfiles', 'ActiveProfile']),
            null,
            Gio.DBusCallFlags.NONE,
            500,
            null
        );
        const [val] = res.deep_unpack();
        return val.deep_unpack();
    } catch (_e) {
        return 'balanced';
    }
}

function enforceRightPanelOrder() {
    const leftBox = Main.panel._leftBox;
    const activities = Main.panel.statusArea.activities?.container;
    if (leftBox && activities && activities.get_parent() === leftBox)
        leftBox.set_child_at_index(activities, 0);

    const rightBox = Main.panel._rightBox;
    if (!rightBox)
        return;

    const allowedKeys = ['typhon-stats', 'keyboard', 'quickSettings'];
    const allowedActors = new Set();

    for (const key of allowedKeys) {
        const ind = Main.panel.statusArea[key];
        if (ind?.container)
            allowedActors.add(ind.container);
    }

    for (const child of rightBox.get_children()) {
        if (!allowedActors.has(child))
            child.visible = false;
    }

    let idx = 0;
    for (const key of allowedKeys) {
        const ind = Main.panel.statusArea[key];
        const actor = ind?.container;
        if (actor && actor.get_parent() === rightBox) {
            rightBox.set_child_at_index(actor, idx);
            idx++;
        }
    }
}

function updateBatteryIndicatorStyle(bat) {
    const qs = Main.panel.statusArea.quickSettings;
    const sys = qs?._system;
    if (!qs)
        return;

    if (qs._indicators) {
        const tintPurple = actor => {
            if (sys && (actor === sys._indicator || actor === sys._percentageLabel))
                return;
            if (actor instanceof St.Icon || actor instanceof St.Label)
                actor.set_style(`color: ${NEON_PURPLE}; text-shadow: 0 1px 2px rgba(0,0,0,0.95), 0 0 1px rgba(0,0,0,0.95); icon-shadow: 0 1px 2px rgba(0,0,0,0.95);`);
            if (actor.get_children) {
                for (const child of actor.get_children())
                    tintPurple(child);
            }
        };
        tintPurple(qs._indicators);
    }

    if (!sys || !bat)
        return;

    let color = BAT_URANIUM;
    if (bat.charging)
        color = BAT_CYAN;
    else if (bat.cap < 20)
        color = BAT_LOW;
    else if (readPowerProfile() === 'power-saver')
        color = BAT_SAVER;

    const style = `color: ${color}; text-shadow: 0 1px 2px rgba(0,0,0,0.95), 0 0 1px rgba(0,0,0,0.95); icon-shadow: 0 1px 2px rgba(0,0,0,0.95);`;
    if (sys._indicator)
        sys._indicator.set_style(style);
    if (sys._percentageLabel)
        sys._percentageLabel.set_style(`${style} font-variant-numeric: tabular-nums;`);
}

const VITALS_ICON_DIR = '/usr/share/typhon/core/typhon-vitals/icons/original';

function makeNeonStatIcon(filename) {
    return new St.Icon({
        gicon: Gio.icon_new_for_string(`${VITALS_ICON_DIR}/${filename}`),
        icon_size: 16,
        y_align: Clutter.ActorAlign.CENTER,
        style_class: 'system-status-icon',
        style: `color: ${NEON_PURPLE}; padding: 0 2px 0 0;`,
    });
}

function initTopbarStats() {
    if (statsIndicator)
        return;
    statsIndicator = new PanelMenu.Button(0.0, 'TyphonStats', true);
    statsIndicator.set_style('background-color: transparent; border: none; box-shadow: none;');
    const box = new St.BoxLayout({
        y_align: Clutter.ActorAlign.CENTER,
        style: 'spacing: 4px; padding: 0 4px;',
    });
    const textStyle = `color: ${NEON_PURPLE}; text-shadow: 0 1px 2px rgba(0,0,0,0.95), 0 0 1px rgba(0,0,0,0.95); font-variant-numeric: tabular-nums;`;

    const cpuIcon = makeNeonStatIcon('cpu-symbolic.svg');
    const cpuLabel = new St.Label({text: '--%', y_align: Clutter.ActorAlign.CENTER, style: textStyle});
    const sep1 = new St.Label({text: '·', y_align: Clutter.ActorAlign.CENTER, style: `${textStyle} padding: 0 2px;`});
    const ramIcon = makeNeonStatIcon('memory-symbolic.svg');
    const ramLabel = new St.Label({text: '--%', y_align: Clutter.ActorAlign.CENTER, style: textStyle});
    const tempLabel = new St.Label({text: '· --°C', y_align: Clutter.ActorAlign.CENTER, style: `${textStyle} padding-left: 2px;`});

    box.add_child(cpuIcon);
    box.add_child(cpuLabel);
    box.add_child(sep1);
    box.add_child(ramIcon);
    box.add_child(ramLabel);
    box.add_child(tempLabel);
    statsIndicator.add_child(box);
    Main.panel.addToStatusArea('typhon-stats', statsIndicator, 0, 'right');

    const update = () => {
        const cpu = readCpuPercent();
        const ram = readRamPercent();
        const temp = readTempC();
        cpuLabel.text = `${cpu}%`;
        ramLabel.text = `${ram}%`;
        if (temp > 0) {
            tempLabel.visible = true;
            tempLabel.text = `· ${temp}°C`;
        } else {
            tempLabel.visible = false;
        }

        enforceRightPanelOrder();
        const bat = readBattery();
        updateBatteryIndicatorStyle(bat);
        return GLib.SOURCE_CONTINUE;
    };
    update();
    statsTimerId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 3, update);
}

export async function init() {
    if (Main.sessionMode.isGreeter)
        return;

    const themeContext = St.ThemeContext.get_for_stage(global.stage);
    themeContext.connect('changed', () => applyStylesheets());

    for (const name of MODULES) {
        const dirPath = `${CORE_DIR}/${name}`;
        const dir = Gio.File.new_for_path(dirPath);
        if (!dir.query_exists(null))
            continue;

        try {
            const metaFile = dir.get_child('metadata.json');
            const [, metaBytes] = metaFile.load_contents(null);
            const metadata = JSON.parse(new TextDecoder().decode(metaBytes));
            metadata.dir = dir;
            metadata.path = dirPath;

            const cssFile = dir.get_child('stylesheet.css');
            if (cssFile.query_exists(null))
                cssFiles.push(cssFile);

            const extUri = dir.get_child('extension.js').get_uri();
            const mod = await import(extUri);
            const ExtClass = mod.default;
            if (!ExtClass)
                continue;

            const instance = new ExtClass(metadata);
            await Promise.resolve(instance.enable());
            loaded.push({name, instance});
            log(`TyphonCore: enabled ${name}`);
        } catch (e) {
            logError(e, `TyphonCore failed to load ${name}`);
        }
    }

    applyStylesheets();
    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 800, () => {
        applyStylesheets();
        return GLib.SOURCE_REMOVE;
    });

    try {
        initTopbarStats();
    } catch (e) {
        logError(e, 'TyphonStats init failed');
    }
}
