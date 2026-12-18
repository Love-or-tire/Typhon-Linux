// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// An on-demand GeoClue client for GNOME Shell. The client is stopped as soon as the Weather page is left.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

const BUS = 'org.freedesktop.GeoClue2';
const MANAGER_PATH = '/org/freedesktop/GeoClue2/Manager';
const CLIENT_IFACE = 'org.freedesktop.GeoClue2.Client';
const LOCATION_IFACE = 'org.freedesktop.GeoClue2.Location';
const PROPERTIES_IFACE = 'org.freedesktop.DBus.Properties';
const LOCATION_TIMEOUT_MS = 1800;
const CALL_TIMEOUT_MS = 1800;

function call(connection, path, iface, method, signature, values, replyType, timeout = CALL_TIMEOUT_MS) {
    return new Promise((resolve, reject) => {
        connection.call(BUS, path, iface, method, new GLib.Variant(signature, values),
            new GLib.VariantType(replyType), Gio.DBusCallFlags.NONE, timeout, null, (bus, result) => {
                try {
                    resolve(bus.call_finish(result));
                } catch (error) {
                    reject(error);
                }
            });
    });
}

/** Streams neighborhood-accurate locations while active, with a threshold to avoid noisy updates. */
export class LocationWatcher {
    constructor(onLocation) {
        this._onLocation = onLocation;
        this._connection = null;
        this._clientPath = null;
        this._locationSignal = 0;
        this._locationTimeout = 0;
        this._firstLocation = null;
        this._rejectFirstLocation = null;
        this._latestLocation = null;
        this._stopped = false;
    }

    async start() {
        this._connection = await new Promise((resolve, reject) => {
            Gio.bus_get(Gio.BusType.SYSTEM, null, (source, result) => {
                try {
                    resolve(Gio.bus_get_finish(result));
                } catch (error) {
                    reject(error);
                }
            });
        });

        const response = await call(this._connection, MANAGER_PATH, 'org.freedesktop.GeoClue2.Manager',
            'GetClient', '()', [], '(o)');
        this._clientPath = response.get_child_value(0).get_string()[0];

        // The system policy explicitly grants GNOME Shell access. Set the application identity before Start.
        await this._setProperty('DesktopId', new GLib.Variant('s', 'org.gnome.Shell'));
        await this._setProperty('RequestedAccuracyLevel', new GLib.Variant('u', 5)); // Neighborhood accuracy.
        await this._setProperty('DistanceThreshold', new GLib.Variant('u', 2000));
        await this._setProperty('TimeThreshold', new GLib.Variant('u', 300));

        this._locationSignal = this._connection.signal_subscribe(BUS, CLIENT_IFACE, 'LocationUpdated',
            this._clientPath, null, Gio.DBusSignalFlags.NONE,
            (_connection, _sender, _path, _interface, _signal, parameters) => {
                const [, locationPath] = parameters.deep_unpack();
                this._readLocation(locationPath).catch(() => {});
            });

        await call(this._connection, this._clientPath, CLIENT_IFACE, 'Start', '()', [], '()', LOCATION_TIMEOUT_MS);
        if (this._stopped)
            throw new Error('Location monitoring stopped.');
        if (!this._latestLocation) {
            await new Promise((resolve, reject) => {
                this._firstLocation = resolve;
                this._rejectFirstLocation = reject;
                this._locationTimeout = GLib.timeout_add(GLib.PRIORITY_DEFAULT, LOCATION_TIMEOUT_MS, () => {
                    this._locationTimeout = 0;
                    this._rejectFirstLocation = null;
                    reject(new Error('GNOME Location did not return a position. Check Location Services in Settings.'));
                    return GLib.SOURCE_REMOVE;
                });
            });
        }
        if (this._locationTimeout) {
            GLib.source_remove(this._locationTimeout);
            this._locationTimeout = 0;
        }
    }

    _setProperty(name, value) {
        return call(this._connection, this._clientPath, PROPERTIES_IFACE, 'Set', '(ssv)',
            [CLIENT_IFACE, name, value], '()');
    }

    async _readLocation(path) {
        if (this._stopped)
            return;
        const response = await call(this._connection, path, PROPERTIES_IFACE, 'GetAll', '(s)',
            [LOCATION_IFACE], '(a{sv})');
        const location = response.get_child_value(0).deep_unpack();
        const latitude = Number(location.Latitude);
        const longitude = Number(location.Longitude);
        if (this._stopped || !Number.isFinite(latitude) || !Number.isFinite(longitude))
            return;
        this._latestLocation = {latitude, longitude};
        this._onLocation(this._latestLocation);
        this._firstLocation?.();
        this._firstLocation = null;
        this._rejectFirstLocation = null;
    }

    stop() {
        this._stopped = true;
        if (this._rejectFirstLocation) {
            this._rejectFirstLocation(new Error('Location monitoring stopped.'));
            this._rejectFirstLocation = null;
            this._firstLocation = null;
        }
        if (this._locationTimeout) {
            GLib.source_remove(this._locationTimeout);
            this._locationTimeout = 0;
        }
        if (!this._connection)
            return;
        if (this._locationSignal) {
            this._connection.signal_unsubscribe(this._locationSignal);
            this._locationSignal = 0;
        }
        if (this._clientPath)
            this._connection.call(BUS, this._clientPath, CLIENT_IFACE, 'Stop', new GLib.Variant('()', []),
                null, Gio.DBusCallFlags.NONE, 2000, null, () => {});
        this._connection = null;
    }
}
