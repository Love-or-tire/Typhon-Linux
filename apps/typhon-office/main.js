const { app, BrowserWindow, shell, dialog, clipboard, ipcMain } = require('electron');
const path = require('path');
const fs = require('fs');
const { execFileSync } = require('child_process');
const { fileURLToPath } = require('url');

const APPS = {
  word: {
    title: 'Word',
    url: 'https://word.cloud.microsoft/',
    icon: path.join(__dirname, 'icons', 'word.svg'),
    wmClass: 'typhon-word',
  },
  excel: {
    title: 'Excel',
    url: 'https://excel.cloud.microsoft/',
    icon: path.join(__dirname, 'icons', 'excel.svg'),
    wmClass: 'typhon-excel',
  },
  powerpoint: {
    title: 'PowerPoint',
    url: 'https://powerpoint.cloud.microsoft/',
    icon: path.join(__dirname, 'icons', 'powerpoint.svg'),
    wmClass: 'typhon-powerpoint',
  },
};

const EXT_TO_APP = {
  '.doc': 'word',
  '.docx': 'word',
  '.rtf': 'word',
  '.odt': 'word',
  '.txt': 'word',
  '.docm': 'word',
  '.dotx': 'word',
  '.dotm': 'word',
  '.xlsm': 'excel',
  '.xltx': 'excel',
  '.xltm': 'excel',
  '.pptm': 'powerpoint',
  '.ppsx': 'powerpoint',
  '.ppsm': 'powerpoint',
  '.potx': 'powerpoint',
  '.xls': 'excel',
  '.xlsx': 'excel',
  '.csv': 'excel',
  '.tsv': 'excel',
  '.ods': 'excel',
  '.ppt': 'powerpoint',
  '.pptx': 'powerpoint',
  '.odp': 'powerpoint',
};

const PARSER_PATH = path.join(__dirname, 'office_parser.py');
const PRELOAD_PATH = path.join(__dirname, 'preload.js');
const VIEWER_PATH = path.join(__dirname, 'viewer.html');

const AUTH_OR_OFFICE_HOSTS = [
  'microsoft.com',
  'office.com',
  'office365.com',
  'live.com',
  'microsoftonline.com',
  'sharepoint.com',
  'onedrive.com',
  'cloud.microsoft',
  'msauth.net',
];

function getAppKeyFromArgv(argv = process.argv, fallback = 'word') {
  const arg = argv.find(a => typeof a === 'string' && a.startsWith('--app='));
  if (!arg) return APPS[fallback] ? fallback : 'word';
  const key = arg.split('=')[1].toLowerCase();
  return APPS[key] ? key : (APPS[fallback] ? fallback : 'word');
}

function getFileArgsFromArgv(argv = process.argv, cwd = process.cwd()) {
  const out = [];
  for (const a of argv.slice(1)) {
    if (!a || a.startsWith('-') || a === __dirname || path.basename(a) === 'main.js') continue;
    let p = a;
    try {
      if (a.startsWith('file://')) p = fileURLToPath(a);
    } catch {
      continue;
    }
    p = path.isAbsolute(p) ? path.normalize(p) : path.resolve(cwd, p);
    try {
      if (fs.existsSync(p) && fs.statSync(p).isFile() && !out.includes(p)) {
        out.push(p);
      }
    } catch {
      // ignore inaccessible paths
    }
  }
  return out;
}

function inferAppKeyFromFiles(files, fallback = 'word') {
  for (const f of files) {
    const ext = path.extname(f).toLowerCase();
    if (EXT_TO_APP[ext]) return EXT_TO_APP[ext];
  }
  return APPS[fallback] ? fallback : 'word';
}

function isInternalUrl(urlStr) {
  try {
    const host = new URL(urlStr).hostname.toLowerCase();
    return AUTH_OR_OFFICE_HOSTS.some(d => host === d || host.endsWith('.' + d));
  } catch {
    return false;
  }
}

function parseOfficeFile(filePath) {
  try {
    const stdout = execFileSync('python3', [PARSER_PATH, 'parse', filePath], {
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
      timeout: 30000,
    });
    return JSON.parse(stdout);
  } catch (err) {
    const rawOut = err && err.stdout ? String(err.stdout).trim() : '';
    if (rawOut.startsWith('{')) {
      try {
        return JSON.parse(rawOut);
      } catch {
        // fall through
      }
    }
    return {
      ok: false,
      error: err.message || 'Parser failed',
      path: filePath,
      filename: path.basename(filePath),
      ext: path.extname(filePath).toLowerCase(),
      kind: inferAppKeyFromFiles([filePath], 'word'),
    };
  }
}

function saveSpreadsheet(filePath, payload) {
  try {
    const stdout = execFileSync('python3', [PARSER_PATH, 'save', filePath], {
      input: JSON.stringify(payload),
      encoding: 'utf8',
      maxBuffer: 32 * 1024 * 1024,
      timeout: 20000,
    });
    return JSON.parse(stdout);
  } catch (err) {
    return { ok: false, error: err.message || 'Save failed' };
  }
}

const initialArgFiles = getFileArgsFromArgv(process.argv, process.cwd());
const hasExplicitAppArg = process.argv.some(a => typeof a === 'string' && a.startsWith('--app='));
const appKey = hasExplicitAppArg
  ? getAppKeyFromArgv(process.argv, 'word')
  : inferAppKeyFromFiles(initialArgFiles, 'word');
const cfg = APPS[appKey];

// Thư mục userData riêng cho từng appKey (word, excel, powerpoint) để single-instance lock
// hoạt động độc lập cho từng app và giữ đúng StartupWMClass trên GNOME Dock.
const sharedLegacyUserData = path.join(app.getPath('appData'), 'TyphonOffice');
const appUserData = path.join(app.getPath('appData'), `TyphonOffice-${appKey}`);
if (!fs.existsSync(appUserData) && fs.existsSync(sharedLegacyUserData)) {
  try {
    fs.cpSync(sharedLegacyUserData, appUserData, { recursive: true, errorOnExist: false });
  } catch {
    // ignore first-time seed errors
  }
}
app.setPath('userData', appUserData);
app.setName(cfg.title);
if (app.setDesktopName) app.setDesktopName(`${cfg.wmClass}.desktop`);

const gotSingleInstanceLock = app.requestSingleInstanceLock({
  appKey,
  files: initialArgFiles,
});

if (!gotSingleInstanceLock) {
  app.quit();
} else {
  // Per-window state for viewer & pending auto-upload
  const windowStates = new Map(); // webContentsId -> { appKey, files, docs, mode }

  function focusWindow(win) {
    if (!win || win.isDestroyed()) return;
    if (win.isMinimized()) win.restore();
    win.show();
    win.focus();
  }

  function attachUploadInterceptor(win, filePath) {
    if (!filePath || !fs.existsSync(filePath)) return;
    clipboard.writeText(filePath);
    const wc = win.webContents;
    let pendingFile = filePath;

    try {
      if (!wc.debugger.isAttached()) {
        wc.debugger.attach('1.3');
      }
      wc.debugger.sendCommand('Page.enable').catch(() => {});
      wc.debugger.sendCommand('Page.setInterceptFileChooserDialog', { enabled: true }).catch(() => {});

      const onMessage = async (_event, method, params) => {
        if (method !== 'Page.fileChooserOpened' || !pendingFile) return;
        const chosen = pendingFile;
        pendingFile = null;
        try {
          if (params && typeof params.backendNodeId === 'number') {
            await wc.debugger.sendCommand('DOM.setFileInputFiles', {
              backendNodeId: params.backendNodeId,
              files: [chosen],
            });
          } else {
            const res = await dialog.showOpenDialog(win, {
              title: 'Chọn tệp để tải lên',
              defaultPath: chosen,
              properties: ['openFile'],
            });
            if (!res.canceled && res.filePaths.length && params && params.backendNodeId) {
              await wc.debugger.sendCommand('DOM.setFileInputFiles', {
                backendNodeId: params.backendNodeId,
                files: res.filePaths,
              });
            }
          }
        } catch (err) {
          console.error('[typhon-office] fileChooser auto-attach failed:', err.message);
        } finally {
          wc.debugger.sendCommand('Page.setInterceptFileChooserDialog', { enabled: false }).catch(() => {});
          wc.debugger.removeListener('message', onMessage);
        }
      };

      wc.debugger.on('message', onMessage);

      wc.once('did-finish-load', () => {
        if (!pendingFile) return;
        const name = path.basename(pendingFile).replace(/['"\\]/g, '');
        wc.executeJavaScript(`
          (() => {
            if (document.getElementById('typhon-upload-hint')) return;
            const bar = document.createElement('div');
            bar.id = 'typhon-upload-hint';
            bar.style.cssText = 'position:fixed;bottom:14px;right:14px;z-index:2147483647;background:rgba(24,26,32,0.94);color:#fff;padding:10px 14px;border-radius:10px;border:1px solid rgba(255,255,255,0.18);font:13px/1.4 system-ui,sans-serif;box-shadow:0 8px 24px rgba(0,0,0,0.45);display:flex;align-items:center;gap:10px;';
            bar.innerHTML = '<span>Sẵn sàng tự động đính kèm <b>${name}</b> khi bạn bấm Upload / Mở tệp.</span><button style="background:transparent;border:none;color:#9aa2b2;cursor:pointer;font-size:15px;" onclick="this.parentElement.remove()">✕</button>';
            document.body.appendChild(bar);
            setTimeout(() => bar.remove(), 18000);
          })();
        `).catch(() => {});
      });
    } catch (err) {
      console.error('[typhon-office] debugger attach failed:', err.message);
    }
  }

  function createBaseWindow(windowAppKey, usePreload) {
    const appCfg = APPS[windowAppKey] || cfg;
    const win = new BrowserWindow({
      width: 1280,
      height: 820,
      minWidth: 900,
      minHeight: 600,
      title: appCfg.title,
      icon: appCfg.icon,
      autoHideMenuBar: true,
      backgroundColor: '#16171b',
      webPreferences: {
        contextIsolation: true,
        nodeIntegration: false,
        spellcheck: true,
        ...(usePreload ? { preload: PRELOAD_PATH } : {}),
      },
    });

    const ua = win.webContents.getUserAgent().replace(/Electron\/[\d.]+\s*/, '');
    win.webContents.setUserAgent(ua);

    win.webContents.setWindowOpenHandler(({ url }) => {
      if (isInternalUrl(url)) {
        createWebWindow(url, windowAppKey);
        return { action: 'deny' };
      }
      shell.openExternal(url);
      return { action: 'deny' };
    });

    win.webContents.on('before-input-event', (event, input) => {
      if ((input.control || input.meta) && !input.shift && !input.alt && input.key.toLowerCase() === 'o') {
        if (!usePreload) {
          event.preventDefault();
          openDialogInNewOrCurrent(windowAppKey, win);
        }
      }
    });

    // webContents is already destroyed in 'closed': reading its id there threw
    // "Object has been destroyed" and showed an Error dialog on every close.
    const wcId = win.webContents.id;
    win.on('closed', () => windowStates.delete(wcId));

    return win;
  }

  function createWebWindow(targetUrl, windowAppKey = appKey, autoUploadFile = null) {
    const appCfg = APPS[windowAppKey] || cfg;
    const win = createBaseWindow(windowAppKey, false);
    windowStates.set(win.webContents.id, { appKey: windowAppKey, files: [], docs: [], mode: 'web' });
    if (autoUploadFile) attachUploadInterceptor(win, autoUploadFile);
    win.loadURL(targetUrl || appCfg.url);
    return win;
  }

  function openFilesWindow(windowAppKey, files) {
    const effectiveKey = inferAppKeyFromFiles(files, windowAppKey);
    const docs = files.map(parseOfficeFile);
    const win = createBaseWindow(effectiveKey, true);
    windowStates.set(win.webContents.id, {
      appKey: effectiveKey,
      files,
      docs,
      mode: 'viewer',
    });
    win.loadFile(VIEWER_PATH);
    return win;
  }

  async function openDialogInNewOrCurrent(windowAppKey, parentWin) {
    const res = await dialog.showOpenDialog(parentWin, {
      title: 'Mở tệp Office cục bộ',
      properties: ['openFile', 'multiSelections'],
      filters: [
        { name: 'Tài liệu Office', extensions: Object.keys(EXT_TO_APP).map(e => e.slice(1)) },
        { name: 'Tất cả tệp', extensions: ['*'] },
      ],
    });
    if (!res.canceled && res.filePaths.length) {
      openFilesWindow(windowAppKey, res.filePaths);
    }
  }

  ipcMain.handle('office:get-initial-state', (event) => {
    const st = windowStates.get(event.sender.id) || { appKey, docs: [] };
    return { appKey: st.appKey, docs: st.docs };
  });

  ipcMain.handle('office:parse-file', (_event, filePath) => parseOfficeFile(filePath));

  ipcMain.handle('office:save-spreadsheet', (_event, filePath, payload) => saveSpreadsheet(filePath, payload));

  ipcMain.handle('office:open-in-web', (event, targetAppKey, filePath) => {
    const key = APPS[targetAppKey] ? targetAppKey : appKey;
    const win = BrowserWindow.fromWebContents(event.sender);
    const targetUrl = APPS[key].url;
    if (win && !win.isDestroyed()) {
      // Open in a fresh web window (without viewer preload) so remote M365 never gets local IPC
      createWebWindow(targetUrl, key, filePath);
      return { ok: true };
    }
    return { ok: false };
  });

  ipcMain.handle('office:open-file-dialog', async (event, targetAppKey) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    const res = await dialog.showOpenDialog(win, {
      title: 'Mở tệp Office cục bộ',
      properties: ['openFile', 'multiSelections'],
      filters: [
        { name: 'Tài liệu Office', extensions: Object.keys(EXT_TO_APP).map(e => e.slice(1)) },
        { name: 'Tất cả tệp', extensions: ['*'] },
      ],
    });
    if (res.canceled || !res.filePaths.length) return [];
    return res.filePaths.map(parseOfficeFile);
  });

  ipcMain.handle('office:reveal-in-folder', (_event, filePath) => {
    if (filePath && fs.existsSync(filePath)) shell.showItemInFolder(filePath);
  });

  ipcMain.handle('office:copy-path', (_event, filePath) => {
    if (filePath) clipboard.writeText(filePath);
  });

  app.on('second-instance', (_event, commandLine, workingDirectory, additionalData) => {
    const files = (additionalData && Array.isArray(additionalData.files) && additionalData.files.length)
      ? additionalData.files
      : getFileArgsFromArgv(commandLine, workingDirectory);
    const explicitKey = commandLine.some(a => typeof a === 'string' && a.startsWith('--app='));
    const reqKey = (additionalData && additionalData.appKey)
      ? additionalData.appKey
      : (explicitKey ? getAppKeyFromArgv(commandLine, appKey) : inferAppKeyFromFiles(files, appKey));

    if (files.length > 0) {
      // Focus existing viewer if first file is already open
      for (const win of BrowserWindow.getAllWindows()) {
        const st = windowStates.get(win.webContents.id);
        if (st && st.mode === 'viewer' && st.files.includes(files[0])) {
          focusWindow(win);
          return;
        }
      }
      openFilesWindow(reqKey, files);
      return;
    }

    for (const win of BrowserWindow.getAllWindows()) {
      const st = windowStates.get(win.webContents.id);
      if (st && st.appKey === reqKey) {
        focusWindow(win);
        return;
      }
    }
    createWebWindow(APPS[reqKey].url, reqKey);
  });

  app.whenReady().then(() => {
    if (initialArgFiles.length > 0) {
      openFilesWindow(appKey, initialArgFiles);
    } else {
      createWebWindow(cfg.url, appKey);
    }

    app.on('activate', () => {
      if (BrowserWindow.getAllWindows().length === 0) {
        createWebWindow(cfg.url, appKey);
      }
    });
  });

  app.on('window-all-closed', () => {
    if (process.platform !== 'darwin') app.quit();
  });
}
