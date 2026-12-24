// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Notifications: phone-style grouped list — messaging apps grouped per thread/group,
// general apps grouped per app, 1 clean menu icon per card, right-side chevron to expand older items.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {isMessagingApp, notificationGroupKey} from '../alerts.js';
import {VERTICAL, px} from '../compat.js';
import * as Format from '../format.js';
import {activateNotificationTarget, notificationIcon, plainBody} from '../notifications.js';
import {Lines, WrapLayout, icon, iconButton, isSymbolic, label, ownIcon, pillButton, setButtonIcon, wrapLines} from '../widgets.js';
import {Page} from './page.js';

const MAX_ACTIONS = 3;
const BODY_LINES = 3;
const CHILD_BODY_LINES = 2;

function appMenuIcon(notification) {
    return notification.source?.app?.get_icon?.() ?? notification.source?.icon ?? notificationIcon(notification);
}

function notificationBadge(gicon) {
    gicon = gicon ? ownIcon(gicon) : icon('dialog-information-symbolic');
    if (!isSymbolic(gicon))
        return new St.Icon({gicon, icon_size: 20, y_align: Clutter.ActorAlign.CENTER});
    return new St.Bin({
        style_class: 'isle-notification-glyph',
        child: new St.Icon({gicon, icon_size: 12}),
        y_align: Clutter.ActorAlign.CENTER,
    });
}

function buildGroups(notifications) {
    const map = new Map();
    for (const item of notifications) {
        const key = notificationGroupKey(item);
        let group = map.get(key);
        if (!group) {
            group = {key, items: []};
            map.set(key, group);
        }
        group.items.push(item);
    }
    return [...map.values()];
}

export const NotificationsPage = GObject.registerClass(
class NotificationsPage extends Page {
    _init(daemon, center, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-notifications',
            layout_manager: new Clutter.BoxLayout({orientation: Clutter.Orientation.VERTICAL}),
            height,
        });
        this.name = 'notifications';
        this._center = center;

        this.add_child(this._buildBar());
        this.add_child(this._buildDndNote());
        this.add_child(this._buildList());

        this._centerHandlers = [
            center.connect('changed', () => this._onListChanged()),
            center.connect('updated', () => this._onListChanged({seen: false})),
            center.connect('seen-changed', () => this.emit('news-changed')),
            center.connect('dnd-changed', () => this._updateDnd()),
        ];
        this._expandedGroups = new Set();
        this._rows = [];
        this._seenOnUpdate = true;
        this._stale = true;
        this._updateDnd();
        this.connect('destroy', () => this._onDestroy());
    }

    get relevant() {
        return this._center.hasUnseen;
    }

    get hasNews() {
        return this._center.hasUnseen || (this._center.notifications?.length ?? 0) > 0;
    }

    get unseenCount() {
        return this._center.notifications?.length ?? 0;
    }

    _buildBar() {
        const bar = new St.BoxLayout({style_class: 'isle-notifications-bar'});
        bar.add_child(label('Notifications', 'isle-notifications-heading', {x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
        this._dndButton = iconButton('isle-bell', 'isle-button-round isle-button-small isle-dnd-toggle', () => {
            this._center.dnd = !this._center.dnd;
        }, {size: 13, accessibleName: 'Do Not Disturb'});
        this._dndButton.y_align = Clutter.ActorAlign.CENTER;
        this._clearButton = pillButton('Clear', 'isle-pill-small isle-notifications-clear', () => {
            this._expandedGroups.clear();
            this._center.clearAll();
        });
        this._clearButton.y_align = Clutter.ActorAlign.CENTER;
        bar.add_child(this._dndButton);
        bar.add_child(this._clearButton);
        return bar;
    }

    _buildDndNote() {
        this._dndNote = new St.BoxLayout({style_class: 'isle-notifications-dnd-note', visible: false});
        this._dndNote.add_child(new St.Icon({gicon: icon('isle-moon'), icon_size: 10, opacity: 130, y_align: Clutter.ActorAlign.CENTER}));
        const text = label('Do Not Disturb: new ones wait here; urgent ones still show', 'isle-notifications-dnd-text',
            {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        text.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._dndNote.add_child(text);
        return this._dndNote;
    }

    _buildList() {
        this._list = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-list'});
        this._scroll = new St.ScrollView({
            style_class: 'isle-task-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        this._scroll.set_child(this._list);

        this._empty = new St.BoxLayout({...VERTICAL, style_class: 'isle-empty', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER, x_expand: true});
        this._empty.add_child(new St.Icon({gicon: icon('isle-bell'), icon_size: 24, style_class: 'isle-empty-icon', x_align: Clutter.ActorAlign.CENTER}));
        this._empty.add_child(label('No notifications', 'isle-empty-title', {x_align: Clutter.ActorAlign.CENTER}));
        this._empty.add_child(label('You’re all caught up', 'isle-empty-hint', {x_align: Clutter.ActorAlign.CENTER}));

        const column = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        column.add_child(this._scroll);
        column.add_child(this._empty);
        return column;
    }

    _onListChanged({seen = true} = {}) {
        this._stale = true;
        this._seenOnUpdate &&= seen;
        if (this.active) {
            this.later('update', 0, () => {
                if (this._stale)
                    this._update({seen: this._seenOnUpdate});
            }, {keep: true});
        }
        this.markCold();
        this.emit('news-changed');
    }

    _update({seen = true} = {}) {
        this._stale = false;
        this._seenOnUpdate = true;
        const notifications = this._center.notifications;
        const groups = buildGroups(notifications);
        const activeKeys = new Set(groups.map(g => g.key));
        for (const key of [...this._expandedGroups]) {
            if (!activeKeys.has(key))
                this._expandedGroups.delete(key);
        }

        this._clearButton.visible = groups.length > 0;
        this._list.destroy_all_children();
        this._rows = [];

        for (const group of groups) {
            const row = this._groupRow(group);
            this._rows.push(row);
            this._list.add_child(row.actor);
        }

        this._empty.visible = groups.length === 0;
        this._scroll.visible = groups.length > 0;

        // NotificationCenter has acknowledge(notification) per item, not acknowledgeAll(): read each one.
        if (this.active && seen) {
            for (const notification of notifications)
                this._center.acknowledge(notification);
        }
    }

    _bodyText(notification) {
        return plainBody(notification).replace(/\s+/g, ' ').trim();
    }

    _displayTitle(notification) {
        const sourceTitle = (notification.source?.title ?? '').replace(/\s+/g, ' ').trim();
        const sourceId = (notification.source?.policy?.id ?? notification.source?.app?.get_id?.() ?? sourceTitle).toLowerCase();
        const isZalo = sourceId.includes('zalo');
        const rawTitle = (notification.title ?? '').replace(/\s+/g, ' ').trim();
        if (isZalo && rawTitle && rawTitle.toLowerCase() !== 'zalo')
            return `Zalo · ${rawTitle}`;
        if (!isMessagingApp(notification) && sourceTitle && rawTitle &&
            rawTitle.toLowerCase() !== sourceTitle.toLowerCase())
            return `${sourceTitle} · ${rawTitle}`;
        return (rawTitle || sourceTitle || '').replace(/\s+/g, ' ').trim();
    }

    _updateDnd() {
        const on = this._center.dnd;
        if (on)
            this._dndButton.add_style_pseudo_class('checked');
        else
            this._dndButton.remove_style_pseudo_class('checked');
        setButtonIcon(this._dndButton, on ? 'isle-moon' : 'isle-bell');
        this._dndNote.visible = on;
    }

    _activateNotification(notification) {
        const metaHint = {
            app: notification.source?.app ?? null,
            policyId: notification.source?.policy?.id ?? '',
            sourceTitle: notification.source?.title ?? '',
            title: notification.title ?? '',
        };
        try {
            notification.activate();
        } catch (_e) {
            // Ignore
        }
        activateNotificationTarget(null, metaHint);
        this._center.dismiss(notification);
        this.emit('request-close');
    }

    _groupRow(group) {
        const newest = group.items[0];
        const older = group.items.slice(1);
        const hasMore = older.length > 0;
        let expanded = hasMore && this._expandedGroups.has(group.key);

        const groupBox = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-group', x_expand: true});

        const cardRow = new St.BoxLayout({
            style_class: 'isle-notification-row',
            x_expand: true,
            reactive: true,
            track_hover: true,
        });

        const leftInner = new St.BoxLayout({style_class: 'isle-notification-open-inner', x_expand: true});
        const badge = notificationBadge(appMenuIcon(newest));
        leftInner.add_child(badge);

        const title = label(this._displayTitle(newest), 'isle-notification-title');
        title.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        const texts = new St.BoxLayout({...VERTICAL, style_class: 'isle-notification-texts', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        texts.add_child(title);

        const text = this._bodyText(newest);
        if (text) {
            const body = label(text, 'isle-notification-body', {y_align: Clutter.ActorAlign.FILL});
            wrapLines(body, Pango.EllipsizeMode.END);
            texts.add_child(new Lines(body, BODY_LINES));
        }
        leftInner.add_child(texts);

        const tall = texts.get_n_children() > 1;
        if (tall)
            badge.y_align = texts.y_align = Clutter.ActorAlign.START;

        const openBtn = new St.Button({
            style_class: 'isle-notification-open',
            child: leftInner,
            x_expand: true,
            x_align: Clutter.ActorAlign.FILL,
            can_focus: true,
        });
        openBtn.connect('clicked', () => this._activateNotification(newest));
        cardRow.add_child(openBtn);

        const rightBox = new St.BoxLayout({
            style_class: 'isle-notification-right',
            y_align: tall ? Clutter.ActorAlign.START : Clutter.ActorAlign.CENTER,
        });

        const corner = new St.Widget({
            layout_manager: new Clutter.BinLayout(),
            y_align: Clutter.ActorAlign.CENTER,
        });
        const time = label(Format.ago(newest.datetime), 'isle-notification-time', {x_align: Clutter.ActorAlign.END});
        corner.add_child(time);

        const tools = new St.BoxLayout({style_class: 'isle-notification-tools', x_align: Clutter.ActorAlign.END, opacity: 0, visible: false});
        const dismiss = iconButton('isle-close-symbolic', 'isle-button-flat isle-notification-dismiss',
            () => {
                this._expandedGroups.delete(group.key);
                for (const item of [...group.items])
                    this._center.dismiss(item);
            }, {size: 10, accessibleName: 'Dismiss group'});
        dismiss.y_align = Clutter.ActorAlign.CENTER;
        tools.add_child(dismiss);
        corner.add_child(tools);
        rightBox.add_child(corner);

        let stackHint = null;
        let childrenBox = null;
        const childTimes = [];

        if (hasMore) {
            const expandInner = new St.BoxLayout({style: 'spacing: 4px;', y_align: Clutter.ActorAlign.CENTER});
            const countLabel = label(`+${older.length}`, '', {y_align: Clutter.ActorAlign.CENTER});
            const chevronIcon = new St.Icon({
                // icon(name) gives a Gio.Icon; ownIcon takes one already made, and a string would fail St.Icon.gicon.
                gicon: icon(expanded ? 'isle-chevron-up-symbolic' : 'isle-chevron-down-symbolic'),
                icon_size: 11,
                y_align: Clutter.ActorAlign.CENTER,
            });
            expandInner.add_child(countLabel);
            expandInner.add_child(chevronIcon);

            const expandBtn = new St.Button({
                style_class: 'isle-notification-expand',
                child: expandInner,
                y_align: Clutter.ActorAlign.CENTER,
                can_focus: true,
                accessible_name: 'Show more messages',
            });

            stackHint = new St.Widget({
                style_class: 'isle-notification-stack-hint',
                x_expand: true,
                visible: !expanded,
            });

            childrenBox = new St.BoxLayout({
                ...VERTICAL,
                style_class: 'isle-notification-children',
                x_expand: true,
                visible: expanded,
            });

            for (const item of older)
                childrenBox.add_child(this._childRow(item, childTimes));

            expandBtn.connect('clicked', () => {
                expanded = !expanded;
                if (expanded)
                    this._expandedGroups.add(group.key);
                else
                    this._expandedGroups.delete(group.key);
                chevronIcon.gicon = icon(expanded ? 'isle-chevron-up-symbolic' : 'isle-chevron-down-symbolic');
                childrenBox.visible = expanded;
                stackHint.visible = !expanded;
            });

            rightBox.add_child(expandBtn);
        }

        cardRow.add_child(rightBox);
        cardRow.connect('notify::hover', () => {
            tools.show();
            tools.ease({opacity: cardRow.hover ? 255 : 0, duration: 120,
                onComplete: () => (tools.visible = cardRow.hover)});
            time.ease({opacity: cardRow.hover ? 0 : 255, duration: 120});
        });

        groupBox.add_child(cardRow);

        const actions = (newest.actions ?? []).slice(0, MAX_ACTIONS);
        if (actions.length) {
            const buttons = new St.Widget({style_class: 'isle-notification-actions', x_expand: true,
                style: 'padding: 4px 10px 4px 36px;',
                layout_manager: new WrapLayout(px(6))});
            for (const action of actions) {
                buttons.add_child(pillButton(action.label, 'isle-pill-small isle-notification-action', () => {
                    action.activate();
                    this._center.dismiss(newest);
                    this.emit('request-close');
                }));
            }
            groupBox.add_child(buttons);
        }

        if (stackHint)
            groupBox.add_child(stackHint);
        if (childrenBox)
            groupBox.add_child(childrenBox);

        return {actor: groupBox, time, datetime: newest.datetime, childTimes};
    }

    _childRow(notification, childTimes) {
        const rowBox = new St.BoxLayout({
            style_class: 'isle-notification-child-row',
            x_expand: true,
            reactive: true,
            track_hover: true,
        });

        const rawTitle = (notification.title ?? '').replace(/\s+/g, ' ').trim();
        const rawBody = this._bodyText(notification);
        const bodyStr = (!isMessagingApp(notification) && rawTitle && rawBody)
            ? `${rawTitle}: ${rawBody}`
            : (rawBody || (rawTitle || notification.source?.title || '').replace(/\s+/g, ' ').trim());

        const body = label(bodyStr, 'isle-notification-child-body', {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        wrapLines(body, Pango.EllipsizeMode.END);
        const lines = new Lines(body, CHILD_BODY_LINES);
        lines.x_expand = true;

        const openBtn = new St.Button({
            style_class: 'isle-notification-child-open',
            child: lines,
            x_expand: true,
            x_align: Clutter.ActorAlign.FILL,
            can_focus: true,
        });
        openBtn.connect('clicked', () => this._activateNotification(notification));
        rowBox.add_child(openBtn);

        const corner = new St.Widget({
            style_class: 'isle-notification-child-right',
            layout_manager: new Clutter.BinLayout(),
            y_align: Clutter.ActorAlign.CENTER,
        });
        const time = label(Format.ago(notification.datetime), 'isle-notification-time', {x_align: Clutter.ActorAlign.END});
        corner.add_child(time);
        childTimes.push({label: time, datetime: notification.datetime});

        const tools = new St.BoxLayout({style_class: 'isle-notification-tools', x_align: Clutter.ActorAlign.END, opacity: 0, visible: false});
        const dismiss = iconButton('isle-close-symbolic', 'isle-button-flat isle-notification-dismiss',
            () => this._center.dismiss(notification), {size: 9, accessibleName: 'Dismiss'});
        dismiss.y_align = Clutter.ActorAlign.CENTER;
        tools.add_child(dismiss);
        corner.add_child(tools);
        rowBox.add_child(corner);

        rowBox.connect('notify::hover', () => {
            tools.show();
            tools.ease({opacity: rowBox.hover ? 255 : 0, duration: 120,
                onComplete: () => (tools.visible = rowBox.hover)});
            time.ease({opacity: rowBox.hover ? 0 : 255, duration: 120});
        });
        return rowBox;
    }

    get warmsOpen() {
        return true;
    }

    warmUp() {
        if (this._stale)
            this._update();
    }

    set sharing(sharing) {
        if (sharing === Boolean(this._sharing))
            return;
        this._sharing = sharing;
        if (this.active)
            this._update();
        else
            this._stale = true;
        this.markCold();
    }

    onActivate() {
        // NotificationCenter has no acknowledgeAll(): mark each one read.
        for (const n of this._center.notifications ?? []) this._center.acknowledge(n);
        if (this._stale) {
            this._update();
        } else {
            for (const row of this._rows) {
                row.time.text = Format.ago(row.datetime);
                for (const ct of row.childTimes)
                    ct.label.text = Format.ago(ct.datetime);
            }
        }
    }

    _onDestroy() {
        this._centerHandlers.forEach(id => this._center.disconnect(id));
    }
});
