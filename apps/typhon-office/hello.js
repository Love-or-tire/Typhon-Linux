// Typhon Hello in this app: passkeys unlocked with the fingerprint, as in Chrome.
//
// hello/ holds copies of the Chrome extension's scripts (scripts/typhon-hello-pack.sh refreshes them). Electron has no
// webAuthenticationProxy, so this file plays Chrome for them: it takes the page's requests from hello-preload.js,
// checks which site may ask for which passkey, and gives background.js the few chrome.* calls it uses.
'use strict';
const { app, BrowserWindow, ipcMain, session } = require('electron');
const fs = require('fs');
const net = require('net');
const os = require('os');
const path = require('path');

const HERE = path.join(__dirname, 'hello');
const DIALOG = 'typhon-hello://dialog';
const MAX_MESSAGE = 1 << 20;

const event = () => {
  const listeners = new Set();
  return {
    addListener: f => void listeners.add(f),
    emit: (...args) => [...listeners].map(f => f(...args)),
  };
};

/** The service's socket, as a native messaging port: a length in the machine's byte order, then JSON. */
function connectNative(runtime) {
  const port = { onMessage: event(), onDisconnect: event() };
  const run = process.env.XDG_RUNTIME_DIR ?? `/run/user/${process.getuid()}`;
  const socket = net.connect(path.join(run, 'typhon-hello', 'browser.sock'));
  const little = os.endianness() === 'LE';
  let data = Buffer.alloc(0);
  let reason = 'closed';
  let left = false; // this side hung up: no event, as in Chrome
  socket.on('data', chunk => {
    data = Buffer.concat([data, chunk]);
    while (data.length >= 4) {
      const length = little ? data.readUInt32LE() : data.readUInt32BE();
      if (length > MAX_MESSAGE) {
        socket.destroy();
        return;
      }
      if (data.length < 4 + length)
        return;
      const message = JSON.parse(data.subarray(4, 4 + length).toString());
      data = data.subarray(4 + length);
      port.onMessage.emit(message);
    }
  });
  socket.on('error', error => {
    reason = error.message;
  });
  socket.on('close', () => {
    if (left)
      return;
    runtime.lastError = { message: reason };
    port.onDisconnect.emit();
    runtime.lastError = undefined;
  });
  port.postMessage = message => {
    const body = Buffer.from(JSON.stringify(message));
    const head = Buffer.alloc(4);
    if (little)
      head.writeUInt32LE(body.length);
    else
      head.writeUInt32BE(body.length);
    socket.write(Buffer.concat([head, body]));
  };
  port.disconnect = () => {
    left = true;
    socket.end();
  };
  return port;
}

/**
 * Starts the passkeys. `isKnownSite(domain)`: whether pages below this domain may share its passkeys, as Chrome
 * decides with its list of public suffixes. `openPage(url, parent)` shows a page of the site in a window.
 */
function start({ isKnownSite, openPage }) {
  const pages = session.defaultSession;
  const dialogs = session.fromPartition('typhon-hello');
  const saved = path.join(app.getPath('userData'), 'hello.json');

  // --- requests of the pages -----------------------------------------------------------------------------------
  const requests = new Map(); // id -> { wc, pageId, resolve }
  const proxy = {
    onCreateRequest: event(),
    onGetRequest: event(),
    onIsUvpaaRequest: event(),
    onRequestCanceled: event(),
  };
  let attached = false;
  let lastId = 0;
  const complete = async ({ requestId, responseJson, error }) => {
    requests.get(requestId)?.resolve(error ? { error } : { response: responseJson });
    requests.delete(requestId);
  };
  Object.assign(proxy, {
    attach: async () => void (attached = true),
    detach: async () => void (attached = false),
    completeCreateRequest: complete,
    completeGetRequest: complete,
    completeIsUvpaaRequest: async () => {},
  });

  /** The page's own origin, from the browser and never from the page. Only a window's top page may ask. */
  const originOf = e => {
    const frame = e.senderFrame;
    if (!frame || frame.parent || e.sender.session !== pages || !URL.canParse(frame.origin))
      return null;
    const { protocol, hostname, origin } = new URL(frame.origin);
    return protocol === 'https:' || (protocol === 'http:' && hostname === 'localhost') ? { origin, hostname } : null;
  };
  const mayAsk = (host, site) => host === site || (host.endsWith(`.${site}`) && isKnownSite(site));

  const cancel = (wc, pageId) => {
    for (const [id, request] of requests) {
      if (request.wc === wc && (pageId === undefined || request.pageId === pageId)) {
        requests.delete(id);
        request.resolve({ error: { name: 'AbortError', message: 'The request was cancelled.' } });
        proxy.onRequestCanceled.emit(id);
      }
    }
  };

  ipcMain.handle('hello:request', (e, kind, pageId, json) => {
    const from = originOf(e);
    if (!from || !attached || (kind !== 'get' && kind !== 'create'))
      return { native: true };
    const options = JSON.parse(json);
    const site = (kind === 'create' ? options.rp?.id : options.rpId) ?? from.hostname;
    if (typeof site !== 'string' || !mayAsk(from.hostname, site))
      return { native: true }; // Electron judges it by the rules of the specification
    if (kind === 'create')
      options.rp = { ...options.rp, id: site };
    else
      options.rpId = site;
    options.extensions = {
      ...options.extensions,
      remoteDesktopClientOverride: { origin: from.origin, sameOriginWithAncestors: true },
    };
    const id = ++lastId;
    return new Promise(resolve => {
      requests.set(id, { wc: e.sender, pageId, resolve });
      const target = kind === 'create' ? proxy.onCreateRequest : proxy.onGetRequest;
      target.emit({ requestId: id, requestDetailsJson: JSON.stringify(options) });
    });
  });
  ipcMain.on('hello:cancel', (e, pageId) => cancel(e.sender, pageId));
  app.on('web-contents-created', (_event, wc) => {
    wc.on('did-navigate', () => cancel(wc));
    wc.on('destroyed', () => cancel(wc));
  });

  // --- chrome.* for background.js ------------------------------------------------------------------------------
  const runtime = {
    lastError: undefined,
    onConnect: event(),
    onMessage: event(),
    onStartup: event(),
    onInstalled: event(),
    getURL: file => `typhon-hello://${file}`,
    connectNative: () => connectNative(runtime),
  };
  const windowOf = wc => (wc && !wc.isDestroyed() ? BrowserWindow.fromWebContents(wc) : null);
  let lastParent = null;
  const chrome = {
    webAuthenticationProxy: proxy,
    runtime,
    windows: {
      create: async ({ url, width, height }) => {
        const hash = url.split('#')[1];
        const parent = lastParent = windowOf(requests.get(Number(hash))?.wc);
        const win = new BrowserWindow({
          width, height, parent: parent ?? undefined, title: 'Typhon Hello', show: true,
          frame: false, transparent: true, resizable: false, minimizable: false, maximizable: false, fullscreenable: false, autoHideMenuBar: true,
          webPreferences: {
            session: dialogs, preload: path.join(__dirname, 'hello-dialog-preload.js'),
            sandbox: true, contextIsolation: false, nodeIntegration: false,
          },
        });
        win.webContents.on('will-navigate', e => e.preventDefault());
        win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
        win.webContents.on('dom-ready', () => win.webContents.insertCSS(
          'html { background: transparent; } body { border-radius: 14px; overflow: hidden; ' +
          'box-shadow: inset 0 0 0 1px var(--line); } header { -webkit-app-region: drag; }'));
        win.loadFile(path.join(HERE, 'dialog.html'), { hash }).catch(() => {});
        return { id: win.id };
      },
      remove: async id => BrowserWindow.fromId(id)?.destroy(),
      getLastFocused: async () => null,
    },
    tabs: {
      create: async ({ url }) => openPage(url, lastParent && !lastParent.isDestroyed() ? lastParent : null),
    },
    storage: {
      local: {
        get: async key => {
          try {
            return { [key]: JSON.parse(fs.readFileSync(saved, 'utf8'))[key] };
          } catch {
            return {};
          }
        },
        set: async values => {
          let all = {};
          try {
            all = JSON.parse(fs.readFileSync(saved, 'utf8'));
          } catch {
            // the first one
          }
          fs.writeFileSync(saved, JSON.stringify({ ...all, ...values }), { mode: 0o600 });
        },
      },
    },
  };

  // --- ports and questions of the preload scripts --------------------------------------------------------------
  const senderOf = e => {
    if (e.sender.session === dialogs)
      return { url: DIALOG, origin: 'typhon-hello://' };
    const from = originOf(e);
    return from && { url: from.origin, origin: from.origin };
  };
  const ports = new Map(); // `${webContents id}:${port id}` -> port
  const close = key => {
    const port = ports.get(key);
    if (ports.delete(key))
      port.onDisconnect.emit();
  };
  ipcMain.on('hello:connect', (e, id, name) => {
    const sender = senderOf(e);
    const wc = e.sender;
    if (!sender)
      return;
    const key = `${wc.id}:${id}`;
    const send = (...args) => !wc.isDestroyed() && wc.send(...args);
    ports.set(key, {
      name: String(name),
      sender,
      onMessage: event(),
      onDisconnect: event(),
      // Electron has no dialog for a phone or a USB key: do not offer it.
      postMessage: message => send('hello:message', id, message?.other ? { ...message, other: false } : message),
      disconnect: () => ports.delete(key) && send('hello:closed', id),
    });
    runtime.onConnect.emit(ports.get(key));
  });
  ipcMain.on('hello:post', (e, id, message) => ports.get(`${e.sender.id}:${id}`)?.onMessage.emit(message));
  ipcMain.on('hello:disconnect', (e, id) => close(`${e.sender.id}:${id}`));
  app.on('web-contents-created', (_event, wc) => {
    const id = wc.id;
    const closeAll = () => [...ports.keys()].filter(key => key.startsWith(`${id}:`)).forEach(close);
    wc.on('did-navigate', closeAll);
    wc.on('destroyed', closeAll);
  });
  ipcMain.handle('hello:ask', (e, message) => {
    const sender = originOf(e);
    if (!sender)
      return null;
    return new Promise(resolve => {
      if (!runtime.onMessage.emit(message, sender, resolve).includes(true))
        resolve(null);
    });
  });
  const platform = fs.readFileSync(path.join(HERE, 'platform.js'), 'utf8');
  ipcMain.on('hello:platform', e => {
    e.returnValue = originOf(e) ? platform : '';
  });

  new Function('chrome', fs.readFileSync(path.join(HERE, 'background.js'), 'utf8'))(chrome);
  // In this order: bridge.js uses what the first one sets up.
  pages.registerPreloadScript({ type: 'frame', filePath: path.join(__dirname, 'hello-preload.js') });
  pages.registerPreloadScript({ type: 'frame', filePath: path.join(HERE, 'bridge.js') });
}

module.exports = { start };
