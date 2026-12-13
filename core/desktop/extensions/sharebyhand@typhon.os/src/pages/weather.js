// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Real-time Weather for Dynamic Isle:
// - Stale-while-revalidate local cache for instant <5ms open
// - Parallel IP Geo + GeoClue2 + Reverse Geocoding (real city/district name, not stuck on HCM)
// - Interactive toolbar: Auto GPS/IP, quick cities, inline city search, Refresh (↻), Overview / Details tabs
// - 12h scrollable hourly + 7-day forecast + UV, humidity, wind direction, pressure, visibility, sunrise/sunset.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import Soup from 'gi://Soup';
import St from 'gi://St';

import {VERTICAL} from '../compat.js';
import {LocationWatcher} from '../location.js';
import {label, pillButton} from '../widgets.js';
import {Page} from './page.js';

const SESSION = new Soup.Session({timeout: 8});
const REFRESH_MS = 5 * 60 * 1000; // Real-time refresh every 5 minutes
const CACHE_PATH = GLib.build_filenamev([GLib.get_user_cache_dir(), 'isle-weather-cache.json']);

const QUICK_CITIES = [
    {label: '📍 Tự động', auto: true},
    {label: 'Hà Nội', query: 'Hanoi'},
    {label: 'TP.HCM', query: 'Ho Chi Minh City'},
    {label: 'Đà Nẵng', query: 'Da Nang'},
];

const WEATHER = {
    0: ['Trời quang', '☀'], 1: ['Ít mây', '🌤'], 2: ['Có mây', '⛅'], 3: ['Nhiều mây', '☁'],
    45: ['Sương mù', '〰'], 48: ['Sương muối', '〰'],
    51: ['Mưa phùn nhẹ', '🌦'], 53: ['Mưa phùn', '🌦'], 55: ['Mưa phùn dày', '🌧'],
    56: ['Mưa phùn lạnh', '🌧'], 57: ['Mưa phùn đóng băng', '🌧'],
    61: ['Mưa nhẹ', '🌧'], 63: ['Mưa vừa', '🌧'], 65: ['Mưa lớn', '🌧'],
    66: ['Mưa đá nhẹ', '🌧'], 67: ['Mưa đá lớn', '🌧'],
    71: ['Tuyết nhẹ', '❄'], 73: ['Tuyết vừa', '❄'], 75: ['Tuyết dày', '❄'], 77: ['Mưa tuyết', '❄'],
    80: ['Mưa rào nhẹ', '🌦'], 81: ['Mưa rào', '🌧'], 82: ['Mưa rào lớn', '🌧'],
    85: ['Tuyết rào nhẹ', '🌨'], 86: ['Tuyết rào lớn', '🌨'],
    95: ['Dông', '⛈'], 96: ['Dông, mưa đá', '⛈'], 99: ['Dông lớn', '⛈'],
};

function request(url) {
    return new Promise((resolve, reject) => {
        const message = Soup.Message.new('GET', url);
        if (!message) {
            reject(new Error('URL thời tiết không hợp lệ'));
            return;
        }
        SESSION.send_and_read_async(message, GLib.PRIORITY_DEFAULT, null, (session, result) => {
            try {
                const bytes = session.send_and_read_finish(result);
                if (message.status_code < 200 || message.status_code >= 300)
                    throw new Error(`Máy chủ thời tiết trả về ${message.status_code}`);
                resolve(JSON.parse(new TextDecoder().decode(bytes.get_data())));
            } catch (error) {
                reject(error);
            }
        });
    });
}

function readCache() {
    try {
        const [ok, bytes] = GLib.file_get_contents(CACHE_PATH);
        if (!ok)
            return null;
        return JSON.parse(new TextDecoder().decode(bytes));
    } catch {
        return null;
    }
}

function writeCache(obj) {
    try {
        GLib.file_set_contents(CACHE_PATH, JSON.stringify(obj));
    } catch {}
}

const degrees = value => Number.isFinite(Number(value)) ? `${Math.round(Number(value))}°` : '—';
const condition = code => WEATHER[Number(code)] ?? ['Thời tiết', '☁'];
const windDir = deg => {
    if (!Number.isFinite(Number(deg)))
        return '';
    const dirs = ['B', 'ĐB', 'Đ', 'ĐN', 'N', 'TN', 'T', 'TB'];
    return dirs[Math.round(((Number(deg) % 360) / 45)) % 8];
};
const uvLevel = uv => {
    const v = Number(uv);
    if (!Number.isFinite(v))
        return '—';
    if (v < 3)
        return `${Math.round(v)} (Thấp)`;
    if (v < 6)
        return `${Math.round(v)} (TB)`;
    if (v < 8)
        return `${Math.round(v)} (Cao)`;
    if (v < 11)
        return `${Math.round(v)} (Rất cao)`;
    return `${Math.round(v)} (Cực cao)`;
};
const hm = iso => (/T(\d{2}:\d{2})/.exec(String(iso ?? ''))?.[1] ?? '—');

const weatherIcon = (code, isDay) => {
    code = Number(code);
    if (code === 0)
        return isDay ? 'weather-clear-symbolic' : 'weather-clear-night-symbolic';
    if (code === 1 || code === 2)
        return isDay ? 'weather-few-clouds-symbolic' : 'weather-few-clouds-night-symbolic';
    if (code === 3)
        return 'weather-overcast-symbolic';
    if (code === 45 || code === 48)
        return 'weather-fog-symbolic';
    if (code >= 51 && code <= 67 || code >= 80 && code <= 82)
        return 'weather-showers-symbolic';
    if (code >= 71 && code <= 77 || code >= 85 && code <= 86)
        return 'weather-snow-symbolic';
    return 'weather-storm-symbolic';
};

export const WeatherPage = GObject.registerClass(
{
    Signals: {
        'weather-status': {param_types: [GObject.TYPE_STRING, GObject.TYPE_STRING, GObject.TYPE_STRING]},
    },
}, class WeatherPage extends Page {
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-weather',
            layout_manager: new Clutter.BinLayout(),
            height,
        });
        this.name = 'weather';
        this._settings = settings;
        this._requestId = 0;
        this._forecastRequestId = 0;
        this._locationWatcher = null;
        this._coordinates = null;
        this._statusEnabled = false;
        this._viewTab = 'overview'; // 'overview' | 'details'
        this._searchOpen = false;
        this._lastPlace = null;
        this._lastData = null;
        this._updatedAt = null;

        this._root = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-root', x_expand: true, y_expand: true});
        this._content = new St.BoxLayout({style_class: 'isle-weather-layout', x_expand: true, y_expand: true});
        this._root.add_child(this._content);
        this.add_child(this._root);

        this._settingsChanged = ['weather-location', 'weather-auto-location'].map(key => settings.connect(`changed::${key}`, () => {
            if (this.active || this._statusEnabled)
                this._load();
        }));
        this.connect('destroy', () => {
            this._requestId++;
            this._stopLocation();
            this._settingsChanged.forEach(id => settings.disconnect(id));
        });

        // Instant render from local cache if available (0ms cold-start!)
        const cached = readCache();
        if (cached?.place && cached?.data) {
            this._lastPlace = cached.place;
            this._lastData = cached.data;
            this._updatedAt = cached.updatedAt || null;
            this._render(cached.place, cached.data);
        } else {
            this._showMessage('Đang cập nhật thời tiết…');
        }
    }

    onActivate() {
        // Revalidate in background if older than 2 minutes or never loaded this session
        const stale = !this._updatedAt || (Date.now() - this._updatedAt) > 120000;
        if (stale)
            this._load();
    }

    startStatusUpdates() {
        if (this._statusEnabled)
            return;
        this._statusEnabled = true;
        this._load();
    }

    onDeactivate() {
        this._searchOpen = false;
        if (this._statusEnabled)
            return;
        this._requestId++;
        this._forecastRequestId++;
        this._stopLocation();
        this.cancel('refresh');
    }

    _stopLocation() {
        this._locationWatcher?.stop();
        this._locationWatcher = null;
    }

    _scheduleRefresh() {
        this.later('refresh', REFRESH_MS, () => {
            if (this._coordinates && (this.active || this._statusEnabled))
                this._fetchForecast(this._requestId, ...this._coordinates);
        }, {keep: this._statusEnabled});
    }

    async _reverseName(latitude, longitude, fallback = 'Vị trí hiện tại') {
        try {
            const r = await request(
                `https://api.bigdatacloud.net/data/reverse-geocode-client?latitude=${latitude}&longitude=${longitude}&localityLanguage=vi`
            );
            const locality = (r?.locality || r?.city || '').trim();
            const admin = (r?.principalSubdivision || '').trim();
            if (locality && admin && !admin.includes(locality))
                return `${locality}, ${admin}`;
            return locality || admin || fallback;
        } catch {
            return fallback;
        }
    }

    async _load() {
        const requestId = ++this._requestId;
        this._stopLocation();
        this._coordinates = null;
        const auto = this._settings.get_boolean('weather-auto-location');
        if (!auto) {
            await this._loadCity(requestId);
            return;
        }

        // Race IP geolocation (fast ~150ms) & GeoClue2 GPS/Wi-Fi in parallel — never block on HCM!
        let gotLocation = false;
        const ipPromise = this._loadIpLocation(requestId).then(ok => {
            if (ok)
                gotLocation = true;
            return ok;
        });

        const watcher = new LocationWatcher(async location => {
            if (requestId !== this._requestId || !(this.active || this._statusEnabled))
                return;
            gotLocation = true;
            const name = await this._reverseName(location.latitude, location.longitude);
            if (requestId === this._requestId)
                this._fetchForecast(requestId, location.latitude, location.longitude, name);
        });
        this._locationWatcher = watcher;
        try {
            await watcher.start();
        } catch {
            watcher.stop();
            if (this._locationWatcher === watcher)
                this._locationWatcher = null;
            const ipOk = await ipPromise;
            if (!ipOk && !gotLocation && requestId === this._requestId)
                await this._loadCity(requestId);
        }
    }

    async _loadIpLocation(requestId) {
        try {
            const geo = await request('https://get.geojs.io/v1/ip/geo.json');
            if (requestId !== this._requestId)
                return true;
            const latitude = Number(geo?.latitude);
            const longitude = Number(geo?.longitude);
            if (!Number.isFinite(latitude) || !Number.isFinite(longitude))
                return false;
            const city = (typeof geo?.city === 'string' && geo.city.trim())
                ? geo.city.trim()
                : await this._reverseName(latitude, longitude);
            await this._fetchForecast(requestId, latitude, longitude, city);
            return true;
        } catch {
            return false;
        }
    }

    async _loadCity(requestId, overrideName = null) {
        const city = (overrideName ?? this._settings.get_string('weather-location')).trim() || 'Ho Chi Minh City';
        if (!this._lastData)
            this._showMessage(`Đang tải thời tiết ${city}…`);
        try {
            const found = await request(`https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(city)}&count=1&language=vi&format=json`);
            if (requestId !== this._requestId)
                return;
            const place = found.results?.[0];
            if (!place)
                throw new Error(`Không tìm thấy địa điểm “${city}”`);
            const labelName = place.admin1 && place.admin1 !== place.name
                ? `${place.name}, ${place.admin1}`
                : place.name;
            await this._fetchForecast(requestId, place.latitude, place.longitude, labelName);
        } catch (error) {
            if (requestId !== this._requestId)
                return;
            if (!this._lastData)
                this._showMessage(error.message || 'Không thể tải dữ liệu thời tiết', true);
        }
    }

    async _fetchForecast(requestId, latitude, longitude, name) {
        const forecastRequestId = ++this._forecastRequestId;
        const coordinates = [latitude, longitude, name];
        const parameters = {
            latitude,
            longitude,
            current: 'temperature_2m,relative_humidity_2m,apparent_temperature,is_day,precipitation,weather_code,wind_speed_10m,wind_direction_10m,surface_pressure,uv_index,visibility',
            hourly: 'temperature_2m,precipitation_probability,weather_code,uv_index',
            daily: 'weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,uv_index_max,sunrise,sunset',
            forecast_days: '7',
            timezone: 'auto',
        };
        const query = Object.entries(parameters)
            .map(([key, value]) => `${encodeURIComponent(key)}=${encodeURIComponent(value)}`).join('&');
        try {
            const data = await request(`https://api.open-meteo.com/v1/forecast?${query}`);
            if (requestId !== this._requestId || forecastRequestId !== this._forecastRequestId)
                return;
            this._coordinates = coordinates;
            this._lastPlace = {name};
            this._lastData = data;
            this._updatedAt = Date.now();
            writeCache({place: {name}, data, updatedAt: this._updatedAt});
            this._render({name}, data);
            this._scheduleRefresh();
        } catch (error) {
            if (requestId === this._requestId && forecastRequestId === this._forecastRequestId && !this._lastData)
                this._showMessage(error.message || 'Không thể tải dữ liệu thời tiết', true);
        }
    }

    _selectQuickCity(item) {
        if (item.auto) {
            this._settings.set_boolean('weather-auto-location', true);
        } else {
            this._settings.set_boolean('weather-auto-location', false);
            this._settings.set_string('weather-location', item.query);
        }
        this._searchOpen = false;
        this._load();
    }

    _showMessage(message, failed = false, hint = null) {
        this._content.destroy_all_children();
        const box = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-message', x_expand: true, y_expand: true,
            x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        box.add_child(label(message, failed ? 'isle-weather-error' : 'isle-weather-muted'));
        if (hint)
            box.add_child(label(hint, 'isle-weather-muted'));
        if (failed) {
            const retry = new St.Button({label: 'Thử lại', style_class: 'isle-weather-retry', x_align: Clutter.ActorAlign.CENTER});
            retry.connect('clicked', () => this._load());
            box.add_child(retry);
        }
        this._content.add_child(box);
    }

    _buildToolbar(place) {
        const bar = new St.BoxLayout({style_class: 'isle-weather-toolbar', x_expand: true});
        const auto = this._settings.get_boolean('weather-auto-location');
        const curCity = this._settings.get_string('weather-location');

        for (const item of QUICK_CITIES) {
            const active = item.auto ? auto : (!auto && curCity.toLowerCase() === item.query.toLowerCase());
            const btn = pillButton(item.label,
                `isle-pill-small isle-weather-chip${active ? ' is-active' : ''}`,
                () => this._selectQuickCity(item));
            bar.add_child(btn);
        }

        const searchBtn = pillButton('🔍', `isle-pill-small isle-weather-chip${this._searchOpen ? ' is-active' : ''}`, () => {
            this._searchOpen = !this._searchOpen;
            if (this._lastPlace && this._lastData)
                this._render(this._lastPlace, this._lastData);
            this.emit('request-keyboard', this._searchOpen);
        });
        bar.add_child(searchBtn);

        const spacer = new St.Widget({x_expand: true});
        bar.add_child(spacer);

        const viewBtn = pillButton(this._viewTab === 'overview' ? 'Chi tiết ▾' : 'Tổng quan ▾',
            'isle-pill-small isle-weather-chip', () => {
                this._viewTab = this._viewTab === 'overview' ? 'details' : 'overview';
                if (this._lastPlace && this._lastData)
                    this._render(this._lastPlace, this._lastData);
            });
        bar.add_child(viewBtn);

        const refreshBtn = pillButton('↻', 'isle-pill-small isle-weather-chip', () => {
            this._updatedAt = 0;
            this._load();
        });
        bar.add_child(refreshBtn);
        return bar;
    }

    _buildSearchBar() {
        const row = new St.BoxLayout({style_class: 'isle-weather-search-row', x_expand: true});
        const entry = new St.Entry({
            hint_text: 'Nhập tên thành phố (VD: Tokyo, Đà Lạt, Seoul)…',
            style_class: 'isle-weather-entry',
            x_expand: true,
            can_focus: true,
        });
        const submit = () => {
            const q = entry.get_text().trim();
            if (!q)
                return;
            this._searchOpen = false;
            this.emit('request-keyboard', false);
            this._settings.set_boolean('weather-auto-location', false);
            this._settings.set_string('weather-location', q);
            this._load();
        };
        entry.clutter_text.connect('activate', submit);
        row.add_child(entry);
        row.add_child(pillButton('Tìm', 'isle-pill-small isle-weather-chip is-active', submit));
        GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            entry.grab_key_focus();
            return GLib.SOURCE_REMOVE;
        });
        return row;
    }

    _render(place, data) {
        this._content.destroy_all_children();
        const current = data.current;
        const today = data.daily;
        const [description, symbol] = condition(current.weather_code);
        this.emit('weather-status', weatherIcon(current.weather_code, current.is_day === 1),
            degrees(current.temperature_2m), `${place.name}, ${description}, ${degrees(current.temperature_2m)}`);

        const wrapper = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-wrapper', x_expand: true, y_expand: true});
        wrapper.add_child(this._buildToolbar(place));
        if (this._searchOpen)
            wrapper.add_child(this._buildSearchBar());

        const body = new St.BoxLayout({style_class: 'isle-weather-layout', x_expand: true, y_expand: true});

        // Left Hero Column
        const hero = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-hero', y_align: Clutter.ActorAlign.CENTER});
        const timeStr = this._updatedAt
            ? new Intl.DateTimeFormat('vi-VN', {hour: '2-digit', minute: '2-digit'}).format(new Date(this._updatedAt))
            : hm(current.time);
        hero.add_child(label(place.name, 'isle-weather-city'));
        hero.add_child(label(`${description} · ${timeStr}`, 'isle-weather-condition'));
        const tempRow = new St.BoxLayout({style_class: 'isle-weather-temp-row', y_align: Clutter.ActorAlign.CENTER});
        tempRow.add_child(label(symbol, 'isle-weather-symbol'));
        tempRow.add_child(label(degrees(current.temperature_2m), 'isle-weather-temperature'));
        hero.add_child(tempRow);
        hero.add_child(label(`Cảm giác ${degrees(current.apparent_temperature)}  ·  C:${degrees(today.temperature_2m_max[0])}  T:${degrees(today.temperature_2m_min[0])}`,
            'isle-weather-detail'));
        hero.add_child(label(`💧 ${Math.round(current.relative_humidity_2m ?? 0)}%  ·  💨 ${Math.round(current.wind_speed_10m ?? 0)} km/h  ·  UV ${Math.round(current.uv_index ?? 0)}`,
            'isle-weather-metrics-mini'));
        body.add_child(hero);

        if (this._viewTab === 'details') {
            body.add_child(this._buildDetailsGrid(current, today));
        } else {
            body.add_child(this._buildForecastPanel(current, today, data.hourly));
        }

        wrapper.add_child(body);
        this._content.add_child(wrapper);
    }

    _buildForecastPanel(current, today, hourlyData) {
        const forecast = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-forecast', x_expand: true, y_expand: true});
        forecast.add_child(label('DỰ BÁO 12 GIỜ TỚI (CUỘN NGANG)', 'isle-weather-section-title'));

        const scroll = new St.ScrollView({
            style_class: 'isle-weather-hourly-scroll',
            x_expand: true,
            hscrollbar_policy: St.PolicyType.EXTERNAL,
            vscrollbar_policy: St.PolicyType.NEVER,
            overlay_scrollbars: false,
        });
        const hourly = new St.BoxLayout({style_class: 'isle-weather-hourly', x_expand: true});
        const futureStart = hourlyData.time.findIndex(time => time > current.time);
        for (let offset = 0; offset < 12; offset++) {
            const isNow = offset === 0;
            const index = isNow ? -1 : futureStart + offset - 1;
            if (!isNow && (futureStart < 0 || index >= hourlyData.time.length))
                break;
            const hour = isNow ? '' : (/T(\d{2}):/.exec(hourlyData.time[index])?.[1] ?? '--');
            const item = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-hour'});
            item.add_child(label(isNow ? 'Hiện tại' : `${hour}h`, 'isle-weather-hour-time'));
            item.add_child(label(condition(isNow ? current.weather_code : hourlyData.weather_code[index])[1], 'isle-weather-hour-symbol'));
            item.add_child(label(degrees(isNow ? current.temperature_2m : hourlyData.temperature_2m[index]), 'isle-weather-hour-temp'));
            const rain = Number(isNow ? 0 : (hourlyData.precipitation_probability[index] ?? 0));
            item.add_child(label(!isNow && rain > 0 ? `💧${rain}%` : ' ', 'isle-weather-rain'));
            hourly.add_child(item);
        }
        scroll.set_child(hourly);
        forecast.add_child(scroll);

        forecast.add_child(label('7 NGÀY TỚI', 'isle-weather-section-title'));
        const daily = new St.BoxLayout({style_class: 'isle-weather-daily', x_expand: true});
        for (let index = 0; index < Math.min(7, today.time.length); index++) {
            const date = new Date(`${today.time[index]}T12:00:00Z`);
            const name = index === 0 ? 'Nay' : new Intl.DateTimeFormat('vi-VN', {weekday: 'short'}).format(date);
            const item = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-day', x_expand: true});
            item.add_child(label(name, 'isle-weather-day-name'));
            item.add_child(label(condition(today.weather_code[index])[1], 'isle-weather-day-symbol'));
            item.add_child(label(`${degrees(today.temperature_2m_max[index])}/${degrees(today.temperature_2m_min[index])}`,
                'isle-weather-day-temp'));
            const pmax = Number(today.precipitation_probability_max?.[index] ?? 0);
            item.add_child(label(pmax > 0 ? `${pmax}%` : ' ', 'isle-weather-rain'));
            daily.add_child(item);
        }
        forecast.add_child(daily);
        return forecast;
    }

    _buildDetailsGrid(current, today) {
        const grid = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-details-grid', x_expand: true, y_expand: true});
        const visKm = Number.isFinite(Number(current.visibility)) ? `${(Number(current.visibility) / 1000).toFixed(1)} km` : '—';
        const cards = [
            ['💧 ĐỘ ẩm', `${Math.round(current.relative_humidity_2m ?? 0)}%`, `Cảm giác ${degrees(current.apparent_temperature)}`],
            ['💨 GIÓ', `${Math.round(current.wind_speed_10m ?? 0)} km/h`, `Hướng ${windDir(current.wind_direction_10m)}`],
            ['☀ CHỈ SỐ UV', uvLevel(current.uv_index), `Cao nhất ${Math.round(today.uv_index_max?.[0] ?? 0)}`],
            ['🌧 LƯỢNG MƯA', `${current.precipitation ?? 0} mm`, `Xác suất ${today.precipitation_probability_max?.[0] ?? 0}%`],
            ['🌡 ÁP SUẤT', `${Math.round(current.surface_pressure ?? 0)} hPa`, `Tầm nhìn ${visKm}`],
            ['🌅 MẶT TRỜI', `Mọc ${hm(today.sunrise?.[0])}`, `Lặn ${hm(today.sunset?.[0])}`],
        ];
        for (let r = 0; r < 2; r++) {
            const row = new St.BoxLayout({style_class: 'isle-weather-details-row', x_expand: true, y_expand: true});
            for (let c = 0; c < 3; c++) {
                const [k, v, sub] = cards[r * 3 + c];
                const card = new St.BoxLayout({...VERTICAL, style_class: 'isle-weather-card', x_expand: true, y_expand: true});
                card.add_child(label(k, 'isle-weather-card-title'));
                card.add_child(label(v, 'isle-weather-card-value'));
                card.add_child(label(sub, 'isle-weather-card-sub'));
                row.add_child(card);
            }
            grid.add_child(row);
        }
        return grid;
    }
});
