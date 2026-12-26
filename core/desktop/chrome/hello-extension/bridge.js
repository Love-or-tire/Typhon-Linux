// Between the page (platform.js) and the extension: suggests saved passkeys in the sign-in box.
// The page is told that one was chosen, never which accounts exist: the list lives in a closed shadow root.
(() => {
    'use strict';
    if (!isSecureContext)
        return;
    const vi = navigator.language.startsWith('vi');
    const answer = (id, value) => dispatchEvent(new CustomEvent('typhon-hello:answer', {detail: JSON.stringify({id, value})}));
    // After an update of the extension this script is cut off from it: stay quiet.
    const ask = async (what, fields) => {
        try {
            return await chrome.runtime.sendMessage({ask: what, ...fields});
        } catch {
            return null;
        }
    };

    // --- Chrome's own dialog -----------------------------------------------------------------------------------
    const ports = new Map();
    function native(id) {
        let port;
        try {
            port = chrome.runtime.connect({name: 'native'});
        } catch {
            return answer(id, false);
        }
        const ping = setInterval(() => port.postMessage('ping'), 20e3);
        ports.set(id, port);
        port.onMessage.addListener(() => answer(id, true));
        port.onDisconnect.addListener(() => (clearInterval(ping), ports.delete(id), answer(id, false)));
        port.stop = () => (clearInterval(ping), ports.delete(id), port.disconnect());
    }

    // --- suggestions -------------------------------------------------------------------------------------------
    let current = null;  // {id, site, accounts}
    let box = null, list = null, field = null;

    const tokens = input => (input.autocomplete || input.getAttribute('autocomplete') || '').toLowerCase().split(/\s+/);
    function wanted(input) {
        if (!(input instanceof HTMLInputElement || input instanceof HTMLTextAreaElement) || input.disabled || input.readOnly)
            return false;
        if (tokens(input).includes('webauthn'))
            return true;
        // The page asked for suggestions without marking a box: take the one for the account name.
        return !document.querySelector('[autocomplete~="webauthn" i]') &&
            (input.type === 'email' || tokens(input).some(v => v === 'username' || v === 'email'));
    }
    function focused() {
        let element = document.activeElement;
        while (element?.shadowRoot?.activeElement)
            element = element.shadowRoot.activeElement;
        return element;
    }

    function build() {
        box = document.createElement('div');
        box.popover = 'manual';
        const root = box.attachShadow({mode: 'closed'});
        const style = new CSSStyleSheet();
        style.replaceSync(`
            :host { all: initial; position: fixed; inset: auto; margin: 0; border: 0; padding: 0; background: none; overflow: visible; color-scheme: light dark; }
            :host(:not(:popover-open)) { display: none; }
            div { box-sizing: border-box; padding: 5px; border-radius: 12px; font: 13px/1.35 Inter, system-ui, sans-serif; max-height: 260px; overflow-y: auto;
                background: light-dark(#fff, #2a2a2d); color: light-dark(#1d1d1f, #f5f5f7); box-shadow: 0 8px 28px #0005, 0 0 0 1px light-dark(#0002, #fff2); }
            button { all: unset; box-sizing: border-box; display: flex; align-items: center; gap: 10px; width: 100%; padding: 7px 9px; border-radius: 8px; cursor: default; }
            button:hover { background: light-dark(#0000000f, #ffffff1a); }
            svg { flex: none; width: 24px; height: 24px; fill: none; stroke: #ff375f; stroke-width: 1.5; stroke-linecap: round; }
            span { min-width: 0; } b, small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
            b { font-weight: 600; } small { opacity: .65; font-size: 12px; }`);
        root.adoptedStyleSheets = [style];
        list = document.createElement('div');
        root.append(list);
        // Keep the focus (and the caret) in the page's box.
        root.addEventListener('mousedown', e => e.preventDefault());
    }

    const NS = 'http://www.w3.org/2000/svg';
    function row(account) {
        const button = document.createElement('button');
        const icon = document.createElementNS(NS, 'svg'), path = document.createElementNS(NS, 'path');
        icon.setAttribute('viewBox', '0 0 24 24');
        path.setAttribute('d', 'M5.500 8.500A7.500 7.500 0 0 1 19.500 12v1.500M4.500 14v-2c0-.7.1-1.400.3-2M8 20c-.9-1.600-1-3.400-1-5v-3a5 5 0 0 1 10 0v2.500c0 1.600-.2 3.200-.7 4.700M12 11.500V15c0 2 .3 4 1.200 5.800');
        icon.append(path);
        const words = document.createElement('span'), name = document.createElement('b'), hint = document.createElement('small');
        name.textContent = account.name || account.display || current.site;
        hint.textContent = vi ? 'Đăng nhập bằng vân tay · Typhon Hello' : 'Sign in with your fingerprint · Typhon Hello';
        words.append(name, hint);
        button.append(icon, words);
        button.addEventListener('click', async e => {
            if (!e.isTrusted || !current)
                return;
            const {id, site} = current;
            current = null;
            hide();
            await ask('picked', {site, account: account.id});
            answer(id, true);
        });
        return button;
    }

    function hide() {
        field = null;
        box?.remove();
    }
    function place() {
        if (!field)
            return;
        const r = field.getBoundingClientRect();
        if (!field.isConnected || !r.width)
            return hide();
        const width = Math.min(Math.max(r.width, 260), innerWidth - 16), height = list.offsetHeight;
        // Above the box when there is room: Chrome's own password list opens below it.
        const top = r.top - height - 6 >= 8 ? r.top - height - 6 : r.bottom + 6;
        list.style.width = `${width}px`;
        box.style.left = `${Math.max(8, Math.min(r.left, innerWidth - width - 8))}px`;
        box.style.top = `${top}px`;
    }
    function show(input) {
        if (!current?.accounts?.length || !wanted(input))
            return hide();
        const typed = input.value.trim().toLowerCase();
        const match = current.accounts.filter(a => !typed || a.name.toLowerCase().includes(typed));
        if (!match.length)
            return hide();
        if (!box)
            build();
        field = input;
        list.replaceChildren(...match.map(row));
        if (!box.isConnected)
            document.documentElement.append(box);
        if (!box.matches(':popover-open'))
            box.showPopover();
        place();
        place();  // the height depends on the width
    }

    const from = e => e.composedPath()[0];
    addEventListener('focusin', e => current && show(from(e)), true);
    addEventListener('click', e => current && wanted(from(e)) && show(from(e)), true);
    addEventListener('input', e => current && wanted(from(e)) && show(from(e)), true);
    addEventListener('focusout', () => field && hide(), true);
    addEventListener('keydown', e => e.key === 'Escape' && field && hide(), true);
    addEventListener('scroll', place, {capture: true, passive: true});
    addEventListener('resize', place, {passive: true});

    // --- the page's side ---------------------------------------------------------------------------------------
    addEventListener('typhon-hello:ask', async e => {
        let message;
        try {
            message = JSON.parse(e.detail);
        } catch {
            return;
        }
        const {id, what, site, allow} = message;
        if (what === 'native')
            native(id);
        else if (what === 'native-end')
            ports.get(id)?.stop();
        else if (what === 'offer')
            answer(id, await ask('offer', {site}) === true);
        else if (what === 'has')  // a page may learn this only for a click, as in Chrome
            answer(id, navigator.userActivation.isActive && (await ask('accounts', {site, allow}))?.length > 0);
        else if (what === 'suggest') {
            const mine = current = {id, site, accounts: null};
            const accounts = await ask('accounts', {site, allow});
            if (current !== mine)
                return;
            mine.accounts = accounts ?? [];
            const input = focused();
            if (input && document.hasFocus())
                show(input);
        } else if (what === 'suggest-end' && current?.id === id) {
            current = null;
            hide();
        }
    });
})();
