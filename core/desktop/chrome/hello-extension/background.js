// Chrome hands every passkey request here (webAuthenticationProxy) after checking the page's origin itself.
// The typhon-hello service answers it with the fingerprint. Requests for a phone or a USB key go back to Chrome.
'use strict';
const proxy = chrome.webAuthenticationProxy;
const GO_NATIVE = 'typhon-hello:native';   // platform.js repeats the request in Chrome's own dialog
const DECLINED_FOR = 30 * 24 * 3600e3;
// Where an account gets a passkey, for the dialog of a site that has none here. Each page asks to sign in first.
const ADD_PAGES = {
    'login.microsoft.com': {
        personal: 'https://account.live.com/proofs/manage/additional',
        work: 'https://mysignins.microsoft.com/security-info',
    },
    'google.com': {any: 'https://myaccount.google.com/signinoptions/passkeys'},
    'github.com': {any: 'https://github.com/settings/security'},
    'paypal.com': {any: 'https://www.paypal.com/myaccount/security/passkeyLogin/createPasskey'},
    'tiktok.com': {any: 'https://www.tiktok.com/ucenter_web/passkey_wizard'},
    'adobe.com': {any: 'https://account.adobe.com/security?addPasskey'},
    'ebay.com': {any: 'https://accounts.ebay.com/acctsec/manage/passkeys/create'},
};
const addPages = site => Object.entries(ADD_PAGES).find(([s]) => site === s || site.endsWith(`.${s}`))?.[1] ?? {};

// --- the service -----------------------------------------------------------------------------------------------
let service = null, lastId = 0;
const waiting = new Map();

function connect() {
    if (service)
        return service;
    const port = service = chrome.runtime.connectNative('os.typhon.hello');
    port.onMessage.addListener(({id, ok, error}) => {
        const call = waiting.get(id);
        waiting.delete(id);
        if (error)
            call?.reject(Object.assign(new Error(error.message), {name: error.name}));
        else
            call?.resolve(ok);
        idle();
    });
    port.onDisconnect.addListener(() => {
        const reason = chrome.runtime.lastError?.message ?? 'closed';
        if (service === port)
            service = null;
        for (const [id, call] of waiting) {
            if (call.port === port) {
                waiting.delete(id);
                call.reject(Object.assign(new Error(reason), {name: 'ServiceError'}));
            }
        }
    });
    return port;
}

// An open port keeps this worker (and a relay process) alive: close it when nothing is running.
function idle() {
    setTimeout(() => {
        if (!waiting.size && !requests.size) {
            service?.disconnect();
            service = null;
        }
    }, 3000);
}

function call(op, fields) {
    const id = ++lastId;
    const promise = new Promise((resolve, reject) => {
        const port = connect();
        waiting.set(id, {resolve, reject, port});
        port.postMessage({id, op, ...fields});
    });
    return {promise, cancel: () => waiting.has(id) && waiting.get(id).port.postMessage({id, op: 'cancel'})};
}

// --- requests --------------------------------------------------------------------------------------------------
const requests = new Map();  // Chrome's request id -> Request
const picked = new Map();    // site -> {account, at}: chosen in the page's sign-in box a moment ago
const offered = new Map();   // site -> time: the site offers a passkey by itself, after a sign-in
const granted = new Map();   // origin -> time: may use Chrome's own dialog once
const recent = (at, ms) => at !== undefined && Date.now() - at < ms;

class Request {
    constructor(kind, details) {
        this.kind = kind;
        this.id = details.requestId;
        this.options = JSON.parse(details.requestDetailsJson);
        this.origin = this.options.extensions?.remoteDesktopClientOverride?.origin ?? '';
        this.host = URL.canParse(this.origin) ? new URL(this.origin).hostname : '';
        this.site = (kind === 'create' ? this.options.rp?.id : this.options.rpId) || this.host;
        this.accounts = [];
        this.account = null;
        this.stage = 'touch';
        requests.set(this.id, this);
    }

    async start() {
        try {
            if (this.kind === 'create') {
                const first = this.options.hints?.[0];
                const attachment = this.options.authenticatorSelection?.authenticatorAttachment;
                if (attachment === 'cross-platform' || (!attachment && (first === 'security-key' || first === 'hybrid')))
                    return this.native();
                this.platformOnly = attachment === 'platform';
                await call('accounts', {rpId: this.site}).promise;  // is the service there?
            } else {
                this.accounts = await call('accounts', {rpId: this.site, allow: this.options.allowCredentials}).promise;
                const choice = picked.get(this.site);
                picked.delete(this.site);
                if (choice && recent(choice.at, 5000))
                    this.account = this.accounts.find(a => a.id === choice.account) ?? null;
                if (this.accounts.length === 1)
                    [this.account] = this.accounts;
                if (!this.accounts.length)
                    this.stage = 'none';
                else if (!this.account)
                    this.stage = 'choose';
            }
        } catch (e) {
            console.warn('Typhon Hello:', e.message);
            return this.native();
        }
        if (this.done)
            return;
        await this.open();
        if (this.stage === 'touch')
            this.verify();
    }

    async open() {
        const window = await chrome.windows.create({
            url: `dialog.html#${this.id}`, type: 'popup', width: 420, height: 400, focused: true,
        });
        this.window = window.id;
        if (this.done)
            this.close();
    }

    close() {
        if (this.window !== undefined)
            chrome.windows.remove(this.window).catch(() => {});
        this.window = undefined;
    }

    show(stage) {
        this.stage = stage;
        this.port?.postMessage(this.state());
    }

    state() {
        return {
            kind: this.kind, site: this.site, stage: this.stage, account: this.account, accounts: this.accounts,
            user: this.options.user?.name || this.options.user?.displayName || '', other: !this.platformOnly,
            add: this.stage === 'none' ? Object.keys(addPages(this.site)) : [],
        };
    }

    async verify() {
        this.show('touch');
        const {promise, cancel} = call(this.kind, {options: this.options, account: this.account?.id});
        this.cancelCall = cancel;
        try {
            this.finish({responseJson: JSON.stringify(await promise)});
        } catch (e) {
            // A finger that was not recognised can be tried again; anything else is the site's to handle.
            if (e.name === 'NotAllowedError' && !this.done)
                this.show('failed');
            else
                this.finish({error: {name: e.name === 'ServiceError' ? 'NotAllowedError' : e.name, message: e.message}});
        }
    }

    finish(result) {
        if (this.done)
            return;
        this.done = true;
        requests.delete(this.id);
        this.cancelCall?.();
        this.close();
        idle();
        if (result) {
            const complete = this.kind === 'create' ? proxy.completeCreateRequest : proxy.completeGetRequest;
            complete.call(proxy, {requestId: this.id, ...result}).catch(e => console.warn('Typhon Hello:', e.message));
        }
    }

    // `refused`: said no, and not only clicked elsewhere.
    cancel(refused = true) {
        if (refused && !this.done && this.kind === 'create' && recent(offered.get(this.site), 300e3))
            chrome.storage.local.set({[`declined:${this.site}`]: Date.now()});
        this.finish({error: {name: 'NotAllowedError', message: 'The user cancelled the request.'}});
    }

    // The site hears "cancelled" and offers its other ways to sign in; the page to add a passkey opens beside it.
    async add(url) {
        if (this.done || this.adding)
            return;
        this.adding = true;
        const window = await chrome.windows.getLastFocused({windowTypes: ['normal']}).catch(() => null);
        this.cancel();
        await chrome.tabs.create({url, ...window && {windowId: window.id}});
    }

    native() {
        granted.set(this.origin, Date.now());
        this.finish({error: {name: 'NotAllowedError', message: GO_NATIVE}});
    }
}

const begin = kind => details => new Request(kind, details).start().catch(e => {
    console.warn('Typhon Hello:', e.message);
    requests.get(details.requestId)?.cancel();
});
proxy.onCreateRequest.addListener(begin('create'));
proxy.onGetRequest.addListener(begin('get'));
proxy.onIsUvpaaRequest.addListener(({requestId}) => proxy.completeIsUvpaaRequest({requestId, isUvpaa: true}));
proxy.onRequestCanceled.addListener(id => requests.get(id)?.finish(null));

// --- the dialog, and pages -------------------------------------------------------------------------------------
function dialogOpened(port) {
    const request = requests.get(Number(port.name.slice('dialog:'.length)));
    if (!request)
        return port.disconnect();
    request.port = port;
    port.postMessage(request.state());
    port.onDisconnect.addListener(() => request.cancel(false));
    port.onMessage.addListener(({action, account, page}) => {
        if (action === 'cancel')
            request.cancel();
        else if (action === 'leave')
            request.cancel(false);
        else if (action === 'other' && !request.platformOnly)
            request.native();
        else if (action === 'add' && request.stage === 'none' && Object.hasOwn(addPages(request.site), page))
            request.add(addPages(request.site)[page]);
        else if (action === 'retry' && request.stage === 'failed')
            request.verify();
        else if (action === 'pick' && request.stage === 'choose') {
            request.account = request.accounts.find(a => a.id === account);
            if (request.account)
                request.verify();
        }
    });
}

// While a page uses Chrome's own dialog, Chrome must not send requests here. The port ends with the page.
const native = new Set();
async function nativeOpened(port) {
    const at = granted.get(port.sender.origin);
    granted.delete(port.sender.origin);
    if (!recent(at, 10e3))
        return port.disconnect();
    native.add(port);
    const end = () => {
        clearTimeout(timer);
        if (native.delete(port) && !native.size)
            attach();
    };
    const timer = setTimeout(() => (end(), port.disconnect()), 300e3);
    port.onDisconnect.addListener(end);
    port.onMessage.addListener(() => {});  // its pings keep this worker running
    await proxy.detach();
    port.postMessage('ready');
}

chrome.runtime.onConnect.addListener(port => {
    if (port.name.startsWith('dialog:') && port.sender.url?.startsWith(chrome.runtime.getURL('')))
        dialogOpened(port);
    else if (port.name === 'native')
        nativeOpened(port);
    else
        port.disconnect();
});

// A page may only ask about its own domain.
function ownSite(sender, site) {
    const host = URL.canParse(sender.origin) ? new URL(sender.origin).hostname : '';
    return typeof site === 'string' && site !== '' && (host === site || host.endsWith(`.${site}`));
}

const answers = {
    accounts: ({site, allow}) => call('accounts', {rpId: site, allow}).promise,
    picked: ({site, account}) => void picked.set(site, {account, at: Date.now()}),
    // Asked by the site itself after a sign-in: at most once a month after a "no", and not when one is saved.
    async offer({site}) {
        const key = `declined:${site}`;
        if (recent((await chrome.storage.local.get(key))[key], DECLINED_FOR))
            return false;
        offered.set(site, Date.now());
        return true;
    },
};
chrome.runtime.onMessage.addListener((message, sender, reply) => {
    if (!Object.hasOwn(answers, message?.ask) || !ownSite(sender, message.site))
        return false;
    Promise.resolve(answers[message.ask](message)).then(value => reply(value ?? null), () => reply(null));
    return true;
});

async function attach() {
    const error = await proxy.attach();
    if (error)
        console.warn('Typhon Hello:', error);
}
chrome.runtime.onStartup.addListener(() => {});  // starts this worker with the browser
chrome.runtime.onInstalled.addListener(() => {});
attach();
