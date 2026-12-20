// SPDX-License-Identifier: GPL-3.0-or-later
// Typhon: CPU, memory and temperature for the resting island, in place of a separate panel monitor.
//
// One shared reader, ticking every 2 s while something listens and stopped otherwise. Each tick reads three small
// kernel pseudo-files (/proc/stat, /proc/meminfo, one sysfs temperature): the kernel fills them in memory, so the
// reads never wait on a disk and cost far less than one frame.

import GLib from 'gi://GLib';

const INTERVAL_S = 2;
const decoder = new TextDecoder();

function readText(path) {
    try {
        const [ok, bytes] = GLib.file_get_contents(path);
        return ok ? decoder.decode(bytes) : null;
    } catch {
        return null;
    }
}

/** The CPU package's sensor, chosen once by kind (zone numbers change between boots), best first. */
function findTemperatureFile() {
    const zones = [];
    for (let i = 0; i < 64; i++) {
        const type = readText(`/sys/class/thermal/thermal_zone${i}/type`);
        if (type === null)
            break;
        zones.push({type: type.trim(), file: `/sys/class/thermal/thermal_zone${i}/temp`});
    }
    for (const want of ['x86_pkg_temp', 'TCPU', 'cpu-thermal', 'cpu_thermal', 'acpitz']) {
        const zone = zones.find(z => z.type === want);
        if (zone)
            return zone.file;
    }
    // AMD and some Intel desktops: the hwmon driver's first (package / Tctl) input.
    for (let i = 0; i < 32; i++) {
        const name = readText(`/sys/class/hwmon/hwmon${i}/name`)?.trim();
        if (name === undefined)
            continue;
        if (['coretemp', 'k10temp', 'zenpower'].includes(name))
            return `/sys/class/hwmon/hwmon${i}/temp1_input`;
    }
    return zones[0]?.file ?? null;
}

class SystemStats {
    constructor() {
        this._listeners = new Set();
        this._prev = null;
        this._tempFile = undefined;
        this._source = 0;
        this.state = {cpu: null, memory: null, temperature: null};
    }

    /** Calls `callback(state)` now and after every tick; returns the function that stops it. */
    watch(callback) {
        this._listeners.add(callback);
        if (!this._source) {
            this._tick();
            this._source = GLib.timeout_add_seconds(GLib.PRIORITY_LOW, INTERVAL_S, () => {
                this._tick();
                return GLib.SOURCE_CONTINUE;
            });
        }
        callback(this.state);
        return () => {
            this._listeners.delete(callback);
            if (!this._listeners.size && this._source) {
                GLib.source_remove(this._source);
                this._source = 0;
                this._prev = null;
            }
        };
    }

    _readDaemon() {
        const raw = readText('/dev/shm/typhon-sysmon.json');
        if (!raw)
            return null;
        try {
            const d = JSON.parse(raw);
            if (!d || typeof d.ts_ms !== 'number' || Math.abs(Date.now() - d.ts_ms) > 5000)
                return null;
            return {
                cpu: typeof d.cpu === 'number' ? d.cpu : null,
                memory: typeof d.ram === 'number' ? d.ram : null,
                temperature: typeof d.temp === 'number' ? d.temp : null,
            };
        } catch {
            return null;
        }
    }

    _tick() {
        this.state = this._readDaemon() ?? {cpu: this._cpu(), memory: this._memory(), temperature: this._temperature()};
        for (const listener of this._listeners) {
            try {
                listener(this.state);
            } catch (e) {
                console.error('typhon systemStats listener:', e);
            }
        }
    }

    /** Busy share of all CPUs since the last tick, 0 to 100. */
    _cpu() {
        const line = readText('/proc/stat')?.split('\n', 1)[0];
        if (!line?.startsWith('cpu '))
            return null;
        const f = line.trim().split(/\s+/).slice(1).map(Number);
        const idle = f[3] + (f[4] || 0);
        const total = f.slice(0, 8).reduce((a, b) => a + b, 0);
        const prev = this._prev;
        this._prev = {idle, total};
        if (!prev || total <= prev.total)
            return this.state.cpu;
        return Math.round(100 * (1 - (idle - prev.idle) / (total - prev.total)));
    }

    /** Memory in use (total less available, as `free` counts it), 0 to 100. */
    _memory() {
        const text = readText('/proc/meminfo');
        if (!text)
            return null;
        const kb = key => Number(new RegExp(`^${key}:\\s+(\\d+)`, 'm').exec(text)?.[1]);
        const total = kb('MemTotal'), available = kb('MemAvailable');
        return total && Number.isFinite(available) ? Math.round(100 * (1 - available / total)) : null;
    }

    /** The CPU package's temperature in whole °C. */
    _temperature() {
        if (this._tempFile === undefined)
            this._tempFile = findTemperatureFile();
        const milli = this._tempFile ? Number(readText(this._tempFile)) : NaN;
        return Number.isFinite(milli) && milli > 0 ? Math.round(milli / 1000) : null;
    }
}

let shared = null;

/** The one reader the island and anything else share. */
export function systemStats() {
    shared ??= new SystemStats();
    return shared;
}
