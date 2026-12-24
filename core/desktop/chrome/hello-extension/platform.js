// Typhon Hello is a virtual FIDO2 key, so Chrome lists it as a security key. Sites that ask for a
// "platform" passkey (Windows Hello, Touch ID) would never reach it. This script asks Chrome for a security
// key instead in exactly those requests, and reports a built-in authenticator to the page.
//
// It runs in the page's own world and only rewrites what the page asks for. It never sees or changes a
// challenge, a key or a signature, sends nothing anywhere, and stores nothing.
(() => {
    'use strict';
    const Credential = globalThis.PublicKeyCredential;
    const container = globalThis.CredentialsContainer?.prototype;
    if (!globalThis.isSecureContext || !Credential || !container?.create || !container.get)
        return;

    const {apply, defineProperty, getOwnPropertyDescriptor} = Reflect;
    const weakHas = WeakSet.prototype.has, weakAdd = WeakSet.prototype.add;
    // Credentials made or used in a request that asked for a platform authenticator.
    const asPlatform = new WeakSet();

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

    const mark = promise => promise.then(credential => {
        if (credential)
            apply(weakAdd, asPlatform, [credential]);
        return credential;
    });

    // Chrome skips a key for credentials saved with the transport "internal" only.
    const onlyInternal = c => c?.transports?.length > 0 && Array.from(c.transports).every(t => t === 'internal');
    const reachable = list => Array.from(list, c => onlyInternal(c) ? {...c, transports: ['internal', 'usb']} : c);

    wrap(container, 'create', (target, self, args) => {
        const options = args[0], pk = options?.publicKey, selection = pk?.authenticatorSelection;
        if (selection?.authenticatorAttachment !== 'platform' || options.mediation === 'conditional')
            return apply(target, self, args);
        return mark(apply(target, self, [{
            ...options,
            publicKey: {
                ...pk,
                authenticatorSelection: {...selection, authenticatorAttachment: 'cross-platform'},
                hints: ['security-key'],
                ...pk.excludeCredentials && {excludeCredentials: reachable(pk.excludeCredentials)},
            },
        }]));
    });

    // Also when the page hints at this device.
    wrap(container, 'get', (target, self, args) => {
        const options = args[0], pk = options?.publicKey;
        if (!pk || options.mediation === 'conditional')
            return apply(target, self, args);
        const allow = pk.allowCredentials ? Array.from(pk.allowCredentials) : [];
        const hints = pk.hints ? Array.from(pk.hints) : [];
        const internal = allow.some(onlyInternal), here = hints[0] === 'client-device';
        if (!internal && !here)
            return apply(target, self, args);
        const publicKey = {...pk};
        if (internal)
            publicKey.allowCredentials = reachable(allow);
        if (here)
            publicKey.hints = ['security-key', ...hints];
        return mark(apply(target, self, [{...options, publicKey}]));
    });

    // The page asked for a platform authenticator: say so in the answer. The signed data is untouched.
    wrap(Credential.prototype, 'authenticatorAttachment', (target, self, args) => {
        const value = apply(target, self, args);
        return apply(weakHas, asPlatform, [self]) ? 'platform' : value;
    });
    wrap(Credential.prototype, 'toJSON', (target, self, args) => {
        const json = apply(target, self, args);
        if (apply(weakHas, asPlatform, [self]))
            json.authenticatorAttachment = 'platform';
        return json;
    });

    wrap(Credential, 'isUserVerifyingPlatformAuthenticatorAvailable', () => Promise.resolve(true));
    wrap(Credential, 'getClientCapabilities', (target, self, args) =>
        apply(target, self, args).then(found => ({
            ...found, userVerifyingPlatformAuthenticator: true, passkeyPlatformAuthenticator: true,
        })));
})();
