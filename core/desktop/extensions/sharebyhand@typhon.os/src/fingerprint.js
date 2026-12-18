// SPDX-License-Identifier: GPL-3.0-or-later
// Biometric & PAM authentication status watcher for Isle Dynamic Island.
// Listens to:
// 1. System D-Bus (net.reactivated.Fprint.Device) for Touch ID / fingerprint prompts, retries & matches.
// 2. Atomic PAM event file (/dev/shm/isle-auth-event) written by pam_isle_notify.so for instant password/sudo/unlock auth.
// 3. Fallback auth journal stream (SYSLOG_FACILITY=10) for interactive terminal sudo/polkit sessions.

import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

const FPRINT_BUS = 'net.reactivated.Fprint';
const DEVICE_IFACE = 'net.reactivated.Fprint.Device';
const PROPS_IFACE = 'org.freedesktop.DBus.Properties';
const AUTH_EVENT_PATH = '/dev/shm/isle-auth-event';
const WEB_AUTH_EVENT_PATH = '/dev/shm/isle-web-auth-event';

const SUCCESS_GLOW = [
    [0.19, 0.83, 0.36],
    [0.20, 0.90, 0.58],
    [0.16, 0.92, 0.82],
];

const SCAN_GLOW = [
    [0.16, 0.92, 0.82],
    [0.18, 0.54, 1.00],
    [0.35, 0.75, 1.00],
];

const RETRY_MESSAGES = {
    'verify-retry-scan': 'Quét lại nhẹ nhàng',
    'verify-swipe-too-short': 'Chạm giữ lâu hơn chút',
    'verify-finger-not-centered': 'Đặt ngón tay giữa cảm biến',
    'verify-remove-and-retry': 'Nhấc ngón tay rồi chạm lại',
};

const IGNORED_SERVICES = new Set([
    'cron',
    'systemd-user',
    'gdm-launch-environment',
]);

export function readRecentAuthEvent(maxAgeMs = 8000, path = AUTH_EVENT_PATH) {
    try {
        const file = Gio.File.new_for_path(path);
        const [ok, bytes] = file.load_contents(null);
        if (!ok || !bytes?.length)
            return null;
        const text = new TextDecoder().decode(bytes).trim();
        if (!text)
            return null;
        const data = JSON.parse(text);
        const tsMs = Number(data.ts_ms || 0);
        if (!tsMs || Math.abs(Date.now() - tsMs) > maxAgeMs)
            return null;
        return data;
    } catch {
        return null;
    }
}

export function lockSuccessAlert(method = 'password') {
    const isTouch = method === 'touchid';
    return {
        key: 'lock-auth-success',
        priority: 'instant',
        transient: true,
        closable: false,
        checkDraw: true,
        tone: 'good',
        glow: SUCCESS_GLOW,
        title: isTouch ? 'Touch ID' : 'Unlocked',
        subtitle: 'Authenticated',
        duration: 1350,
    };
}

export class FingerprintMonitor extends Signals.EventEmitter {
    constructor() {
        super();
        this._bus = Gio.DBus.system;
        this._subs = [];
        this._timers = new Set();
        this._needed = false;
        this._present = false;
        this._matched = false;
        this._fails = 0;
        this._devPath = null;
        this._lastSuccessAt = 0;
        this._lastEventSeqByPath = new Map();
        this._altKeyToggle = false;
        this._fileMonitor = null;
        this._journalProc = null;
        this._journalCancel = null;
        this._pendingSudoTtyAt = 0;

        this._subs.push(
            this._bus.signal_subscribe(
                FPRINT_BUS, PROPS_IFACE, 'PropertiesChanged', null, null,
                Gio.DBusSignalFlags.NONE,
                (_c, _s, path, _i, _sig, params) => this._onProps(path, params)
            ),
            this._bus.signal_subscribe(
                FPRINT_BUS, DEVICE_IFACE, 'VerifyStatus', null, null,
                Gio.DBusSignalFlags.NONE,
                (_c, _s, path, _i, _sig, params) => this._onVerify(path, params)
            ),
            this._bus.signal_subscribe(
                FPRINT_BUS, DEVICE_IFACE, 'VerifyFingerSelected', null, null,
                Gio.DBusSignalFlags.NONE,
                (_c, _s, path) => this._onSessionStart(path)
            )
        );

        this._setupEventFileMonitor();
        this._setupJournalFallback();
    }

    _clearTimers() {
        for (const id of this._timers)
            GLib.source_remove(id);
        this._timers.clear();
    }

    _after(ms, fn) {
        const id = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._timers.delete(id);
            fn();
            return GLib.SOURCE_REMOVE;
        });
        this._timers.add(id);
        return id;
    }

    _setupEventFileMonitor() {
        try {
            const existing = readRecentAuthEvent(60000);
            if (existing?.seq)
                this._lastEventSeq = Math.max(this._lastEventSeq, Number(existing.seq));

            const dir = Gio.File.new_for_path('/dev/shm');
            this._fileMonitor = dir.monitor_directory(Gio.FileMonitorFlags.NONE, null);
            this._fileMonitor.connect('changed', (_mon, file, _other, eventType) => {
                const name = file?.get_basename();
                if (name !== 'isle-auth-event' && name !== 'isle-web-auth-event')
                    return;
                if (eventType === Gio.FileMonitorEvent.CREATED ||
                    eventType === Gio.FileMonitorEvent.CHANGED ||
                    eventType === Gio.FileMonitorEvent.CHANGES_DONE_HINT ||
                    eventType === Gio.FileMonitorEvent.ATTRIBUTE_CHANGED)
                    this._onAuthEventFile(name === 'isle-web-auth-event' ? WEB_AUTH_EVENT_PATH : AUTH_EVENT_PATH);
            });
        } catch (e) {
            console.warn(`Isle: auth file monitor unavailable: ${e.message}`);
        }
    }

    _onAuthEventFile(path = AUTH_EVENT_PATH) {
        const ev = readRecentAuthEvent(4000, path);
        if (!ev)
            return;
        const seq = Number(ev.seq || ev.ts_ms || 0);
        const prevSeq = this._lastEventSeqByPath.get(path) || 0;
        if (seq && seq <= prevSeq)
            return;
        this._lastEventSeqByPath.set(path, seq);

        const service = String(ev.service || '');
        if (IGNORED_SERVICES.has(service))
            return;

        const isTouch = service === 'gdm-fingerprint' || ev.method === 'touchid';
        const isGdm = service.startsWith('gdm-') || service === 'login';
        const isSudo = service === 'sudo' || service === 'sudo-i' || service === 'su';
        const isChrome = service === 'chrome';

        globalThis.__isleAuthMethod = isTouch ? 'touchid' : 'password';
        globalThis.__isleAuthVerifiedAt = Date.now();

        // On lockscreen unlock, skip mid-teardown alert so Desktop shows ONE smooth uninterrupted animation.
        if (isGdm && Main.sessionMode.isLocked)
            return;
        if (isGdm && !Main.sessionMode.isLocked && (Date.now() - (globalThis.__isleLastUnlockShownAt || 0)) < 2200)
            return;

        this._emitSuccess({
            method: isTouch ? 'touchid' : 'password',
            title: isTouch ? 'Touch ID' : (isChrome ? 'Chrome Auth' : (isGdm ? 'Unlocked' : (isSudo ? 'Sudo Auth' : 'Authenticated'))),
        });
    }

    _setupJournalFallback() {
        try {
            this._journalCancel = new Gio.Cancellable();
            this._journalProc = Gio.Subprocess.new(
                ['journalctl', '--follow', '--lines=0', '--output=json', 'SYSLOG_FACILITY=10'],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE
            );
            const stream = new Gio.DataInputStream({
                base_stream: this._journalProc.get_stdout_pipe(),
                close_base_stream: true,
            });
            const readNext = () => {
                stream.read_line_async(GLib.PRIORITY_DEFAULT, this._journalCancel, (src, res) => {
                    try {
                        const [line] = src.read_line_finish_utf8(res);
                        if (line === null)
                            return;
                        this._handleJournalLine(line);
                        readNext();
                    } catch {
                        // Cancelled on destroy or journalctl not permitted
                    }
                });
            };
            readNext();
        } catch {
            // Optional fallback only
        }
    }

    _handleJournalLine(line) {
        if (!line)
            return;
        let entry;
        try {
            entry = JSON.parse(line);
        } catch {
            return;
        }
        const comm = String(entry._COMM || entry.SYSLOG_IDENTIFIER || '');
        const msg = String(entry.MESSAGE || '');
        if (!msg)
            return;

        // Track interactive terminal sudo command line (`TTY=pts/X` or `TTY=ttyX`, never `TTY=unknown`)
        if (comm === 'sudo') {
            if (/TTY=(pts\/\d+|tty\d+)\s*;/.test(msg) && !msg.includes('password is required') && !msg.includes('authentication failure')) {
                this._pendingSudoTtyAt = Date.now();
                return;
            }
            if (msg.includes('session opened for user') && (Date.now() - this._pendingSudoTtyAt) < 2500) {
                this._pendingSudoTtyAt = 0;
                this._emitSuccess({
                    method: (Date.now() - (globalThis.__isleAuthVerifiedAt || 0) < 2000 && globalThis.__isleAuthMethod === 'touchid')
                        ? 'touchid' : 'password',
                    title: 'Xác thực sudo',
                });
                return;
            }
        }

        // Interactive su / pkexec / polkit agent success
        if ((comm === 'pkexec' || comm.includes('polkit')) &&
            (msg.includes('successfully authenticated') || msg.includes('executing command'))) {
            this._emitSuccess({method: 'password', title: 'Đã xác thực'});
        }
    }

    _emitSuccess({method = 'password', title = 'Đã xác thực'} = {}) {
        const now = Date.now();
        // Deduplicate overlapping signals (e.g. fprintd D-Bus + PAM notify + journalctl within the same auth)
        if (now - this._lastSuccessAt < 1650)
            return;

        const stillShowingPrevious = (now - this._lastSuccessAt) < 2450;
        this._lastSuccessAt = now;
        this._matched = true;
        this._matchedAt = now;
        this._fails = 0;
        this._clearTimers();

        // If transitioning from waiting fingerprint prompt, reuse 'fingerprint' key for seamless in-place morph;
        // if a brand-new auth happens while an older success banner is fading, alternate key so CheckGlyph replays cleanly.
        let key = 'fingerprint';
        if (stillShowingPrevious) {
            this._altKeyToggle = !this._altKeyToggle;
            key = this._altKeyToggle ? 'auth-success-alt' : 'fingerprint';
        }

        this.emit('alert', {
            key,
            priority: 'instant',
            transient: true,
            closable: false,
            checkDraw: true,
            tone: 'good',
            glow: SUCCESS_GLOW,
            title: method === 'touchid' && title === 'Xác thực sudo' ? 'Touch ID' : title,
            subtitle: 'Xác thực thành công',
            duration: 2350,
        });

        // Hold long enough for full 1080ms 3D gyroscope -> circle -> checkmark animation + iOS settle
        this._after(2300, () => {
            this._matched = false;
            if (!this._needed && key === 'fingerprint')
                this.emit('withdraw');
        });
    }

    _onSessionStart(path) {
        if (this._matched)
            return;
        this._devPath = path;
        if (!this._needed) {
            this._needed = true;
            this.emit('alert', this._waitingAlert());
        }
    }

    _onProps(path, params) {
        const [iface, changed] = params.deepUnpack();
        if (iface !== DEVICE_IFACE)
            return;
        this._devPath = path;

        if ('finger-needed' in changed) {
            const needed = Boolean(changed['finger-needed']);
            const prev = this._needed;
            this._needed = needed;
            if (needed && !prev && !this._matched) {
                this._clearTimers();
                this.emit('alert', this._waitingAlert());
            } else if (!needed && prev && !this._matched) {
                // Grace window so password submission in pam_touchid_sudo seamlessly morphs into success glyph
                this._after(260, () => {
                    if (!this._needed && !this._matched) {
                        this._fails = 0;
                        this.emit('withdraw');
                    }
                });
            }
        }

        if ('finger-present' in changed) {
            const present = Boolean(changed['finger-present']);
            this._present = present;
            if (present && this._needed && !this._matched) {
                this.emit('alert', {
                    key: 'fingerprint',
                    priority: 'instant',
                    transient: true,
                    closable: false,
                    icon: 'isle-fingerprint-symbolic',
                    tone: 'break',
                    glow: SCAN_GLOW,
                    motion: 'pulse',
                    title: 'Đang quét vân tay…',
                    subtitle: 'Giữ yên ngón tay',
                    duration: 8000,
                });
            }
        }
    }

    _onVerify(_path, params) {
        const [result, done] = params.deepUnpack();

        if (result === 'verify-match') {
            globalThis.__isleAuthMethod = 'touchid';
            globalThis.__isleAuthVerifiedAt = Date.now();
            this._emitSuccess({method: 'touchid', title: 'Touch ID'});
            return;
        }

        if (this._matched)
            return;
        this._clearTimers();

        if (result in RETRY_MESSAGES) {
            this.emit('alert', {
                key: 'fingerprint',
                priority: 'instant',
                transient: true,
                closable: false,
                icon: 'isle-fingerprint-symbolic',
                tone: 'warn',
                motion: 'bounce',
                title: 'Cần quét lại',
                subtitle: RETRY_MESSAGES[result],
                duration: 4500,
            });
            return;
        }

        if (result === 'verify-no-match') {
            this._fails++;
            if (done && this._fails >= 5) {
                this._fails = 0;
                this.emit('alert', {
                    key: 'fingerprint',
                    priority: 'instant',
                    transient: true,
                    closable: false,
                    icon: 'isle-lock-symbolic',
                    tone: 'bad',
                    motion: 'shake',
                    nudge: true,
                    title: 'Hết lượt thử vân tay',
                    subtitle: 'Chuyển sang nhập mật khẩu',
                    duration: 2600,
                });
            } else {
                this.emit('alert', {
                    key: 'fingerprint',
                    priority: 'instant',
                    transient: true,
                    closable: false,
                    icon: 'isle-fingerprint-symbolic',
                    tone: 'bad',
                    motion: 'shake',
                    nudge: true,
                    title: 'Vân tay không khớp',
                    subtitle: done ? 'Chạm lại hoặc nhập mật khẩu' : 'Thử chạm lại',
                    duration: 4000,
                });
            }
            return;
        }

        if (result === 'verify-disconnected' || result === 'verify-unknown-error') {
            this._matched = false;
            this.emit('alert', {
                key: 'fingerprint',
                priority: 'instant',
                transient: true,
                closable: false,
                icon: 'isle-lock-symbolic',
                tone: 'warn',
                title: 'Dùng mật khẩu',
                subtitle: 'Không đọc được cảm biến',
                duration: 2400,
            });
        }
    }

    _waitingAlert() {
        return {
            key: 'fingerprint',
            priority: 'instant',
            transient: true,
            closable: false,
            sticky: true,
            icon: 'isle-fingerprint-symbolic',
            tone: 'neutral',
            glow: SCAN_GLOW,
            motion: 'pulse',
            title: 'Touch ID',
            subtitle: 'Đặt ngón tay lên cảm biến',
            duration: 15000,
        };
    }

    destroy() {
        this._clearTimers();
        for (const id of this._subs)
            this._bus.signal_unsubscribe(id);
        this._subs = [];
        if (this._fileMonitor) {
            this._fileMonitor.cancel();
            this._fileMonitor = null;
        }
        if (this._journalCancel) {
            this._journalCancel.cancel();
            this._journalCancel = null;
        }
        if (this._journalProc) {
            try {
                this._journalProc.force_exit();
            } catch {
                // Already exited
            }
            this._journalProc = null;
        }
    }
}
