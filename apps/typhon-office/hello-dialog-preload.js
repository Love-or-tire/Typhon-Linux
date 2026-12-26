// The fingerprint dialog is a page of this app: it gets the one chrome.runtime call that dialog.js makes.
'use strict';
const { ipcRenderer } = require('electron');

globalThis.chrome = {
  runtime: {
    connect: ({ name }) => {
      ipcRenderer.send('hello:connect', 1, name);
      return {
        postMessage: message => ipcRenderer.send('hello:post', 1, message),
        onMessage: { addListener: f => ipcRenderer.on('hello:message', (_event, _id, message) => f(message)) },
        onDisconnect: { addListener: f => ipcRenderer.on('hello:closed', () => f()) },
      };
    },
  },
};
