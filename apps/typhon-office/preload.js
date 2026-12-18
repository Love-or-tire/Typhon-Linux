const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('typhonOffice', {
  getInitialState: () => ipcRenderer.invoke('office:get-initial-state'),
  parseFile: (filePath) => ipcRenderer.invoke('office:parse-file', filePath),
  saveSpreadsheet: (filePath, payload) => ipcRenderer.invoke('office:save-spreadsheet', filePath, payload),
  openInWeb: (appKey, filePath) => ipcRenderer.invoke('office:open-in-web', appKey, filePath),
  openFileDialog: (appKey) => ipcRenderer.invoke('office:open-file-dialog', appKey),
  revealInFolder: (filePath) => ipcRenderer.invoke('office:reveal-in-folder', filePath),
  copyPath: (filePath) => ipcRenderer.invoke('office:copy-path', filePath),
});
