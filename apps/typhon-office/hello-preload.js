// Runs before each page: sends its passkey requests to hello.js, and gives bridge.js the chrome.runtime it expects.
'use strict';
const { contextBridge, ipcRenderer, webFrame } = require('electron');

if (globalThis.isSecureContext && globalThis === globalThis.top) {
  const event = () => {
    const listeners = [];
    return { addListener: f => listeners.push(f), emit: (...args) => listeners.forEach(f => f(...args)) };
  };
  const ports = new Map();
  let lastPort = 0;
  ipcRenderer.on('hello:message', (_event, id, message) => ports.get(id)?.onMessage.emit(message));
  ipcRenderer.on('hello:closed', (_event, id) => {
    const port = ports.get(id);
    ports.delete(id);
    port?.onDisconnect.emit();
  });
  globalThis.chrome = {
    runtime: {
      sendMessage: message => ipcRenderer.invoke('hello:ask', message),
      connect: ({ name }) => {
        const id = ++lastPort;
        const port = {
          onMessage: event(),
          onDisconnect: event(),
          postMessage: message => ipcRenderer.send('hello:post', id, message),
          disconnect: () => ports.delete(id) && ipcRenderer.send('hello:disconnect', id),
        };
        ports.set(id, port);
        ipcRenderer.send('hello:connect', id, name);
        return port;
      },
    },
  };

  // In the page's own world, below platform.js: the place Chrome's own code has in the extension's case.
  contextBridge.executeInMainWorld({
    func: (send, cancel) => {
      const container = globalThis.CredentialsContainer?.prototype;
      if (!container?.get || !globalThis.PublicKeyCredential)
        return;
      const { apply, defineProperty, getOwnPropertyDescriptor } = Reflect;
      const { parse, stringify } = JSON;
      const { atob, btoa, DOMException } = globalThis;
      let count = 0;

      const encode = source => {
        const bytes = ArrayBuffer.isView(source)
          ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength) : new Uint8Array(source);
        let text = '';
        for (const byte of bytes)
          text += String.fromCharCode(byte);
        return btoa(text).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
      };
      const decode = text =>
        Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0)).buffer;
      const plain = value => {
        if (value instanceof ArrayBuffer || ArrayBuffer.isView(value))
          return encode(value);
        if (Array.isArray(value))
          return value.map(plain);
        if (value && typeof value === 'object')
          return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, plain(item)]));
        return value;
      };

      const make = (type, fields) => {
        const object = Object.create(type.prototype);
        for (const [name, value] of Object.entries(fields))
          defineProperty(object, name, { value, enumerable: typeof value !== 'function' });
        return object;
      };
      const credential = json => {
        const { response: r, clientExtensionResults } = json;
        const results = parse(stringify(clientExtensionResults));
        for (const name of Object.keys(results.prf?.results ?? {}))
          results.prf.results[name] = decode(results.prf.results[name]);
        const response = r.attestationObject
          ? make(globalThis.AuthenticatorAttestationResponse, {
            clientDataJSON: decode(r.clientDataJSON),
            attestationObject: decode(r.attestationObject),
            getAuthenticatorData: () => decode(r.authenticatorData),
            getPublicKey: () => decode(r.publicKey),
            getPublicKeyAlgorithm: () => r.publicKeyAlgorithm,
            getTransports: () => [...r.transports],
          })
          : make(globalThis.AuthenticatorAssertionResponse, {
            clientDataJSON: decode(r.clientDataJSON),
            authenticatorData: decode(r.authenticatorData),
            signature: decode(r.signature),
            userHandle: r.userHandle ? decode(r.userHandle) : null,
          });
        return make(globalThis.PublicKeyCredential, {
          id: json.id,
          rawId: decode(json.rawId),
          type: json.type,
          authenticatorAttachment: json.authenticatorAttachment,
          response,
          getClientExtensionResults: () => results,
          toJSON: () => parse(stringify(json)),
        });
      };

      const run = async (kind, target, self, args) => {
        const { publicKey, signal } = args[0];
        signal?.throwIfAborted();
        const id = ++count;
        let stop;
        const aborted = new Promise((_resolve, reject) => {
          stop = () => {
            cancel(id);
            reject(signal.reason);
          };
          signal?.addEventListener('abort', stop);
        });
        let answer;
        try {
          answer = parse(await Promise.race([send(kind, id, stringify(plain(publicKey))), aborted]));
        } finally {
          signal?.removeEventListener('abort', stop);
        }
        if (answer.native)
          return apply(target, self, args);
        if (answer.error)
          throw new DOMException(answer.error.message, answer.error.name);
        return credential(parse(answer.response));
      };
      for (const kind of ['get', 'create']) {
        const desc = getOwnPropertyDescriptor(container, kind);
        const value = new Proxy(desc.value, {
          apply: (target, self, args) =>
            args[0]?.publicKey ? run(kind, target, self, args) : apply(target, self, args),
        });
        defineProperty(container, kind, { ...desc, value });
      }
    },
    args: [
      async (kind, id, json) => JSON.stringify(await ipcRenderer.invoke('hello:request', kind, id, json)),
      id => ipcRenderer.send('hello:cancel', id),
    ],
  });
  const platform = ipcRenderer.sendSync('hello:platform');
  if (platform)
    webFrame.executeJavaScript(platform).catch(() => {});
}
