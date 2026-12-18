// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// GNOME's notifications via the island, which replaces the clock where GNOME shows them. Hides GNOME's
// banners and emits `banner` by GNOME's rules; Do Not Disturb is GNOME's own "show banners" setting.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as MessageTray from 'resource:///org/gnome/shell/ui/messageTray.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

/** GNOME's calendar reminders, whose window Isle's own event alerts stand in for: Evolution's, and since
 * GNOME 51 the shell's calendar server's own, with the same ids. */
const CALENDAR_REMINDERS = ['org.gnome.Evolution-alarm-notify', 'org.gnome.Shell.CalendarServer'];

/** Short-lived toasts already destroyed by GNOME or the app, so their timers do not destroy them again. */
const disposedToasts = new WeakSet();

/** Signals: `changed` (the list), `seen-changed` (only what is seen), `updated` (one changed in place),
 * `banner` (notification: show it, then acknowledge it) and `dnd-changed`. */
export class NotificationCenter extends Signals.EventEmitter {
    /** `isleSettings` says whether GNOME keeps its own banners (`gnome-banners`). */
    constructor(isleSettings) {
        super();
        this._tray = Main.messageTray;
        this._sources = new Map();
        this._saved = [];
        this._ephemeralTimers = [];

        this._settings = new Gio.Settings({schema_id: 'org.gnome.desktop.notifications'});
        this._settingsChanged = this._settings.connect('changed::show-banners', () => this.emit('dnd-changed'));

        this._isleSettings = isleSettings;
        /** Whether Isle's own event alert stands in for the calendar reminder with this id, as (id) => boolean. */
        this.remindsOf = null;
        this._bannersChanged = isleSettings.connect('changed::gnome-banners', () => this._syncBanners());
        this._syncBanners();
        this._eventAlertsChanged = isleSettings.connect('changed::event-alerts', () => {
            for (const source of this._sources.keys())
                this._dropReminders(source);
        });

        for (const source of this._tray.getSources())
            this._watch(source);
        this._sourceAdded = this._tray.connect('source-added', (_tray, source) => this._watch(source));
        this._sourceRemoved = this._tray.connect('source-removed', (_tray, source) => this._unwatch(source));
    }

    /** All notifications (live + retained important app notifications like Zalo/Facebook/Chrome), newest first. */
    get notifications() {
        const live = [...this._sources.keys()].flatMap(source => source.notifications);
        const liveKeys = new Set(live.map(n => `${n.title ?? ''}|${n.body ?? ''}`));
        const kept = this._saved.filter(s => !liveKeys.has(`${s.title ?? ''}|${s.body ?? ''}`));
        return [...live, ...kept].sort((a, b) => {
            try {
                if (b.datetime && a.datetime)
                    return b.datetime.compare(a.datetime);
            } catch (_e) {}
            return 0;
        });
    }

    /** How many are not seen yet. */
    get unseenCount() {
        return this.notifications.filter(notification => !notification.acknowledged).length;
    }

    /** Whether the unread dot shows. */
    get hasUnseen() {
        return this.notifications.some(n => !n.acknowledged);
    }

    /** Do Not Disturb: GNOME's "show banners" turned off. */
    get dnd() {
        return !this._settings.get_boolean('show-banners');
    }

    /** Writes GNOME's own setting, so the top bar's switch agrees. */
    set dnd(on) {
        this._settings.set_boolean('show-banners', !on);
    }

    /** Marks one notification as read after the user opens it or chooses one of its actions. */
    acknowledge(notification) {
        if (notification.acknowledged)
            return;
        notification.acknowledged = true;
        this.emit('seen-changed');
    }

    /** Dismisses every notification, including retained important app notifications. */
    clearAll() {
        this._saved = [];
        for (const source of this._sources.keys()) {
            for (const notification of [...source.notifications])
                notification.destroy(MessageTray.NotificationDestroyedReason.DISMISSED);
        }
        this.emit('changed');
    }

    _isDisposableToast(source, notification) {
        const text = `${source?.policy?.id ?? ''} ${source?.title ?? ''} ${notification?.title ?? ''}`.toLowerCase();
        return /(screenshot|screen recorded|chụp màn hình|claude|codex|antigravity|gemini|ai agent|copilot|cursor)/.test(text);
    }

    _isImportantApp(source, notification) {
        if (this._isDisposableToast(source, notification))
            return false;
        const meta = `${source?.policy?.id ?? ''} ${source?.title ?? ''} ${source?.app?.get_id?.() ?? ''} ${notification?.title ?? ''}`.toLowerCase();
        return /(zalo|facebook|messenger|chrome|chromium|telegram|discord|whatsapp|slack|mail|thunderbird|viber|skype|teams)/.test(meta)
            || Boolean(notification?.isTransient);
    }

    _retainNotification(source, notification) {
        const key = `${notification.title ?? ''}|${notification.body ?? ''}`;
        if (!notification.title && !notification.body)
            return;
        this._saved = this._saved.filter(s => `${s.title ?? ''}|${s.body ?? ''}` !== key);
        const center = this;
        const snapshot = {
            id: notification.id,
            title: notification.title ?? source?.title ?? 'Notification',
            body: notification.body ?? '',
            useBodyMarkup: Boolean(notification.useBodyMarkup),
            datetime: notification.datetime ?? GLib.DateTime.new_now_local(),
            gicon: notification.gicon ?? source?.icon ?? null,
            source: {
                title: source?.title ?? '',
                icon: source?.icon ?? null,
                app: source?.app ?? null,
                policy: source?.policy ?? {id: ''},
            },
            actions: [],
            acknowledged: Boolean(notification.acknowledged),
            urgency: notification.urgency ?? MessageTray.Urgency.NORMAL,
            _typhonSaved: true,
            activate() {
                activateNotificationTarget(null, {
                    app: this.source.app,
                    policyId: this.source.policy?.id ?? '',
                    sourceTitle: this.source.title,
                    title: this.title,
                });
            },
            destroy() {
                center._saved = center._saved.filter(s => s !== snapshot);
                center.emit('changed');
            },
        };
        this._saved.unshift(snapshot);
        if (this._saved.length > 99)
            this._saved.length = 99;
    }

    /** Whether GNOME shows its own banners (as the user chose); else the island does. */
    get _gnomeBanners() {
        return this._isleSettings.get_boolean('gnome-banners');
    }

    /** Blocks or unblocks GNOME's banners to match the setting. */
    _syncBanners() {
        if (this._gnomeBanners && this._blocking)
            this._unblockBanners();
        else if (!this._gnomeBanners && !this._blocking)
            this._blockBanners();
    }

    // GNOME's banners are hidden by keeping the tray's `bannerBlocked` set. The calendar and overview set
    // it too, so their requests are remembered and applied again when the extension stops.
    _blockBanners() {
        this._blocking = true;
        const tray = this._tray;
        // The tray only has a setter, so read the field behind it.
        this._requestedBlock = tray._bannerBlocked;
        const center = this;
        Object.defineProperty(tray, 'bannerBlocked', {
            configurable: true,
            get() {
                // Keep our own suppression active while remembering changes GNOME or another extension asks for.
                // Returning only _requestedBlock lets GNOME's own banner appear alongside Isle's.
                return center._blocking || center._requestedBlock;
            },
            set(blocked) {
                center._requestedBlock = blocked;
            },
        });
        tray._bannerBlocked = true;
        tray._updateState();
    }

    // Drops the override and hands the tray back the block others asked for.
    _unblockBanners() {
        this._blocking = false;
        delete this._tray.bannerBlocked;
        this._tray._bannerBlocked = !this._requestedBlock;
        this._tray.bannerBlocked = this._requestedBlock;
    }

    /** Follows a source's notifications coming, going and asking for banners. */
    _watch(source) {
        if (this._sources.has(source))
            return;
        const ids = [
            source.connect('notification-added', (_source, notification) => {
                if (this._standsInFor(source, notification)) {
                    // Once GNOME queued its banner, which this takes back too.
                    Promise.resolve().then(() => notification.destroy(MessageTray.NotificationDestroyedReason.EXPIRED));
                    return;
                }
                if (this._isImportantApp(source, notification)) {
                    this._retainNotification(source, notification);
                } else if (this._isDisposableToast(source, notification)) {
                    // Destroyed meanwhile (dismissed, or replaced): GJS warns "already disposed" on a second destroy,
                    // which a try/catch cannot stop, so it is not called again.
                    const gone = notification.connect('destroy', () => {
                        disposedToasts.add(notification);
                        notification.disconnect(gone);
                    });
                    const tid = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 15, () => {
                        if (!disposedToasts.has(notification)) {
                            try {
                                notification.destroy(MessageTray.NotificationDestroyedReason.EXPIRED);
                            } catch (_e) {}
                        }
                        return GLib.SOURCE_REMOVE;
                    });
                    this._ephemeralTimers.push(tid);
                }
                this._added = notification;
                this.emit('changed');
            }),
            source.connect('notification-removed', () => this.emit('changed')),
            source.connect('notification-request-banner', (_source, notification) => {
                if (!this._standsInFor(source, notification))
                    this._onBannerRequest(notification);
            }),
        ];
        this._sources.set(source, ids);
        this._dropReminders(source);
        this.emit('changed');
    }

    /** Whether `notification` is a calendar reminder Isle's own event alert stands in for: clicked, they
     * opened a window of their own, and came on top of Isle's, which has the meeting's Join. Under Do Not
     * Disturb Isle alerts of nothing, so the reminder stays; see `CalendarPage.remindsOf` for which others. */
    _standsInFor(source, notification) {
        const app = source.policy?.id ?? source.app?.get_id?.()?.replace(/\.desktop$/, '');
        if (!CALENDAR_REMINDERS.includes(app) || !this._isleSettings.get_boolean('event-alerts') || this.dnd)
            return false;
        // Their id: the calendar, the event, its recurrence (if any) and the alarm's time, a line each.
        return Boolean(this.remindsOf?.(String(notification.id ?? '')));
    }

    /** Takes away the calendar reminders already there that Isle's event alerts stand in for. */
    _dropReminders(source) {
        for (const notification of [...source.notifications]) {
            if (this._standsInFor(source, notification))
                notification.destroy(MessageTray.NotificationDestroyedReason.EXPIRED);
        }
    }

    /** Stops following a source that went away. */
    _unwatch(source) {
        const ids = this._sources.get(source);
        if (!ids)
            return;
        ids.forEach(id => source.disconnect(id));
        this._sources.delete(source);
        this.emit('changed');
    }

    /** A banner asked for one already listed means it was updated in place: `updated` once complete. */
    _onBannerRequest(notification) {
        const updated = notification !== this._added;
        this._added = null;
        this._onBanner(notification);
        if (updated) {
            Promise.resolve().then(() => {
                if (this._listed(notification))
                    this.emit('updated');
            });
        }
    }

    /** Whether it is still in the list, not dismissed meanwhile. */
    _listed(notification) {
        const source = notification.source;
        return this._sources.has(source) && source.notifications.includes(notification);
    }

    /** The same rules GNOME applies before showing a banner. */
    _onBanner(notification) {
        if (this._gnomeBanners || notification.acknowledged)
            return;
        const sourceId = (notification.source?.policy?.id ?? notification.source?.app?.get_id?.() ?? notification.source?.title ?? '').toLowerCase();
        const isZalo = sourceId.includes('zalo');
        if (!isZalo && notification.urgency === MessageTray.Urgency.LOW)
            return;
        const critical = notification.urgency === MessageTray.Urgency.CRITICAL;
        if (!critical && !isZalo && !notification.source.policy.showBanners)
            return;
        if (isZalo && this.dnd)
            return;
        // An app updating one sets its text before its buttons: shown once the update is complete.
        Promise.resolve().then(() => {
            if (this._listed(notification) && !notification.acknowledged)
                this.emit('banner', notification);
        });
    }

    /** Disconnects everything and gives GNOME its banners back. */
    destroy() {
        // Tell no one about changes made while tearing down.
        this.disconnectAll();
        this._tray.disconnect(this._sourceAdded);
        this._tray.disconnect(this._sourceRemoved);
        for (const source of [...this._sources.keys()])
            this._unwatch(source);
        this._settings.disconnect(this._settingsChanged);
        this._isleSettings.disconnect(this._bannersChanged);
        this._isleSettings.disconnect(this._eventAlertsChanged);
        if (this._blocking)
            this._unblockBanners();
    }
}

/** Plain text of a notification body that may contain Pango markup. */
export function plainBody(notification) {
    const body = notification.body ?? '';
    if (!notification.useBodyMarkup)
        return body;
    // Only <b>, <i> and <u> are tags, as GNOME reads them: "Ann <ann@example.com>" keeps its address.
    return body
        .replace(/<\/?[biu]>/g, '')
        .replace(/&lt;/g, '<')
        .replace(/&gt;/g, '>')
        .replace(/&quot;/g, '"')
        .replace(/&apos;/g, "'")
        .replace(/&amp;/g, '&');
}

/** The notification's icon, falling back to its app's. */
export function notificationIcon(notification) {
    return notification.gicon ?? notification.source?.icon ?? null;
}

/** Activates the notification and guarantees raising/focusing its source app window on Wayland. */
export function activateNotificationTarget(notification, hint = {}) {
    const app = notification?.source?.app ?? hint.app ?? null;
    const policyId = (notification?.source?.policy?.id ?? hint.policyId ?? '').toLowerCase();
    const sourceTitle = (notification?.source?.title ?? hint.sourceTitle ?? '').toLowerCase();
    const titleHint = (notification?.title ?? hint.title ?? '').toLowerCase();

    if (notification) {
        try {
            notification.activate();
        } catch (_e) {}
    }

    let win = null;
    try {
        const appWins = app?.get_windows?.() ?? [];
        if (appWins.length)
            win = appWins[0];
        if (!win) {
            const needle = [policyId, sourceTitle, titleHint].find(s => s && s.length >= 2) ?? '';
            if (needle) {
                for (const a of Shell.AppSystem.get_default().get_running()) {
                    const aid = (a.get_id?.() ?? '').toLowerCase();
                    const aname = (a.get_name?.() ?? '').toLowerCase();
                    if (aid.includes(needle) || needle.includes(aid.replace(/\.desktop$/, '')) ||
                        (aname && (aname.includes(needle) || needle.includes(aname)))) {
                        const ws = a.get_windows?.() ?? [];
                        if (ws.length) {
                            win = ws[0];
                            break;
                        }
                    }
                }
            }
        }
        if (!win) {
            const needle = [policyId, sourceTitle].find(s => s && s.length >= 2) ?? '';
            if (needle) {
                const actors = global.get_window_actors?.() ?? [];
                for (let i = actors.length - 1; i >= 0; i--) {
                    const mw = actors[i]?.meta_window;
                    if (!mw)
                        continue;
                    const wm = (mw.get_wm_class?.() ?? '').toLowerCase();
                    const mt = (mw.get_title?.() ?? '').toLowerCase();
                    if (wm.includes(needle) || mt.includes(needle)) {
                        win = mw;
                        break;
                    }
                }
            }
        }
        if (win)
            Main.activateWindow(win, global.get_current_time?.() ?? 0);
    } catch (_e) {}
}
