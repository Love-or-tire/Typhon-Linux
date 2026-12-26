// Makes the page see a computer with a built-in fingerprint authenticator, like Windows Hello or Touch ID.
//
// Requests go to Chrome unchanged, and Chrome passes them to background.js. Three things need help here:
//  - suggestions in the sign-in box (conditional mediation), which Chrome turns off while an extension answers;
//  - a site's own offer to save a passkey after a sign-in, which would otherwise be refused silently;
//  - requests for a phone or a USB key, repeated in Chrome's own dialog.
// It runs in the page's own world: it learns no account names and stores nothing.
(() => {
    'use strict';
    const Credential = globalThis.PublicKeyCredential;
    const container = globalThis.CredentialsContainer?.prototype;
    if (!globalThis.isSecureContext || !Credential || !container?.create || !container.get)
        return;

    const {apply, defineProperty, getOwnPropertyDescriptor} = Reflect;
    const {parse, stringify} = JSON;
    const GO_NATIVE = 'typhon-hello:native';

    // Replaces a method and keeps its name, length, flags and native-looking text (some sites check).
    const nativeText = new WeakMap();
    const wrap = (owner, name, handler) => {
        const desc = owner && getOwnPropertyDescriptor(owner, name);
        const original = desc?.value ?? desc?.get;
        if (typeof original !== 'function' || !desc.configurable)
            return;
        const proxy = new Proxy(original, {apply: (target, self, args) => handler(target, self, args)});
        nativeText.set(proxy, original);
        defineProperty(owner, name, desc.get ? {...desc, get: proxy} : {...desc, value: proxy});
    };
    wrap(Function.prototype, 'toString', (target, self, args) =>
        apply(target, nativeText.get(self) ?? self, args));

    // --- the extension's side (bridge.js) ----------------------------------------------------------------------
    const {dispatchEvent, CustomEvent} = globalThis;
    const answers = new Map();
    const prefix = `${Math.random()}:`;
    let count = 0;
    globalThis.addEventListener('typhon-hello:answer', e => {
        const {id, value} = parse(e.detail);
        answers.get(id)?.(value);
        answers.delete(id);
    });
    const tell = (id, what, fields) =>
        apply(dispatchEvent, globalThis, [new CustomEvent('typhon-hello:ask', {detail: stringify({id, what, ...fields})})]);
    const ask = (what, fields) => {
        const id = prefix + ++count;
        const promise = new Promise(resolve => answers.set(id, resolve));
        tell(id, what, fields);
        return {id, promise};
    };

    // --- Chrome's own dialog, where the virtual USB key stands in if the service cannot be reached --------------
    const onlyInternal = c => c?.transports?.length > 0 && Array.from(c.transports).every(t => t === 'internal');
    const reachable = list => Array.from(list, c => onlyInternal(c) ? {...c, transports: ['internal', 'usb']} : c);
    function forKeys(options) {
        const publicKey = {...options.publicKey};
        const selection = publicKey.authenticatorSelection;
        if (selection?.authenticatorAttachment === 'platform') {
            publicKey.authenticatorSelection = {...selection, authenticatorAttachment: 'cross-platform'};
            publicKey.hints = ['security-key'];
        }
        for (const list of ['allowCredentials', 'excludeCredentials']) {
            if (publicKey[list])
                publicKey[list] = reachable(publicKey[list]);
        }
        return {...options, publicKey};
    }
    async function request(target, self, args) {
        try {
            return await apply(target, self, args);
        } catch (e) {
            if (e?.message !== GO_NATIVE)
                throw e;
        }
        const {id, promise} = ask('native');
        const refused = () => new DOMException('The operation either timed out or was not allowed.', 'NotAllowedError');
        if (!await promise)
            throw refused();
        try {
            return await apply(target, self, [forKeys(args[0])]);
        } finally {
            tell(id, 'native-end');
        }
    }

    // --- suggestions in the sign-in box ------------------------------------------------------------------------
    const base64url = source => {
        const bytes = ArrayBuffer.isView(source)
            ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength) : new Uint8Array(source);
        return btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
    };
    async function suggest(target, self, options) {
        const {mediation: _, ...modal} = options;
        const {signal, publicKey} = options;
        const site = publicKey.rpId ?? location.hostname;
        const allow = Array.from(publicKey.allowCredentials ?? [], c => ({id: base64url(c.id)}));
        for (;;) {
            signal?.throwIfAborted();
            const {id, promise} = ask('suggest', {site, allow});
            let stop;
            const aborted = new Promise((_resolve, reject) => {
                stop = () => reject(signal.reason);
                signal?.addEventListener('abort', stop);
            });
            try {
                await Promise.race([promise, aborted]);
            } finally {
                signal?.removeEventListener('abort', stop);
                answers.delete(id);
                tell(id, 'suggest-end');
            }
            try {
                return await request(target, self, [modal]);
            } catch (e) {
                // Cancelled in the dialog: the suggestion stays available, as in Chrome.
                if (e?.name !== 'NotAllowedError' || signal?.aborted)
                    throw e;
            }
        }
    }

    // "Only if there is a passkey right here": the site shows its own sign-in form otherwise, so no dialog.
    async function immediate(target, self, options) {
        const {mediation: _, uiMode: __, ...modal} = options;
        const allow = Array.from(options.publicKey.allowCredentials ?? [], c => ({id: base64url(c.id)}));
        if (!await ask('has', {site: options.publicKey.rpId ?? location.hostname, allow}).promise)
            throw new DOMException('The operation either timed out or was not allowed.', 'NotAllowedError');
        return request(target, self, [modal]);
    }

    wrap(container, 'get', (target, self, args) => {
        const options = args[0];
        if (!options?.publicKey)
            return apply(target, self, args);
        if (options.mediation === 'conditional' && options.publicKey.challenge)
            return suggest(target, self, options);
        if (options.mediation === 'immediate' || options.uiMode === 'immediate')
            return immediate(target, self, options);
        return request(target, self, args);
    });

    wrap(container, 'create', (target, self, args) => {
        const options = args[0];
        if (!options?.publicKey)
            return apply(target, self, args);
        if (options.mediation !== 'conditional')
            return request(target, self, args);
        return (async () => {
            const {mediation: _, ...modal} = options;
            if (!await ask('offer', {site: options.publicKey.rp?.id ?? location.hostname}).promise)
                throw new DOMException('The operation either timed out or was not allowed.', 'NotAllowedError');
            return request(target, self, [modal]);
        })();
    });

    wrap(Credential, 'isUserVerifyingPlatformAuthenticatorAvailable', () => Promise.resolve(true));
    wrap(Credential, 'isConditionalMediationAvailable', () => Promise.resolve(true));
    wrap(Credential, 'getClientCapabilities', (target, self, args) =>
        apply(target, self, args).then(found => ({
            ...found, conditionalGet: true, userVerifyingPlatformAuthenticator: true, passkeyPlatformAuthenticator: true,
        })));
})();
