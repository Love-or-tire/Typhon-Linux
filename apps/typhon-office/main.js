// Typhon Office: Word, Excel and PowerPoint on the web, each in its own window.
// A file opened from the Files app goes to the web app's own Upload button, so it opens there directly.
// Microsoft keeps what is uploaded in the signed-in person's OneDrive; signing in is asked once for all three.

const { app, BrowserWindow, dialog, net, session, shell } = require('electron');
const path = require('path');
const fs = require('fs');
const { fileURLToPath } = require('url');
const hello = require('./hello');

const APPS = {
  word: { title: 'Word', url: 'https://word.cloud.microsoft/' },
  excel: { title: 'Excel', url: 'https://excel.cloud.microsoft/' },
  powerpoint: { title: 'PowerPoint', url: 'https://powerpoint.cloud.microsoft/' },
};

const EXTENSIONS = {
  word: ['.doc', '.docx', '.docm', '.dotx', '.dotm', '.rtf', '.odt', '.txt'],
  excel: ['.xls', '.xlsx', '.xlsm', '.xltx', '.xltm', '.csv', '.tsv', '.ods'],
  powerpoint: ['.ppt', '.pptx', '.pptm', '.ppsx', '.ppsm', '.potx', '.odp'],
};

const MICROSOFT_HOSTS = [
  'microsoft.com', 'office.com', 'office365.com', 'live.com', 'microsoftonline.com',
  'sharepoint.com', 'onedrive.com', 'cloud.microsoft', 'msauth.net',
];

const UPLOAD_ATTEMPTS = 4; // page loads on which Upload is pressed: before signing in, after, and spares
const UPLOAD_WAIT_MS = 30000;

const STUCK_MS = [20000, 30000, 45000, 60000]; // how long the logo may stay before the page is loaded again, by try
const NETWORK_CHANGED_MS = 3000; // after a change of network its open requests are dead: no long wait
const OFFLINE_RETRY_MS = 3000;

const hostOf = url => {
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return '';
  }
};
const isHost = (url, domains) => domains.some(d => hostOf(url) === d || hostOf(url).endsWith(`.${d}`));
const isMicrosoft = url => isHost(url, MICROSOFT_HOSTS);
const HOME_HOSTS = [...Object.values(APPS).map(a => hostOf(a.url)), 'm365.cloud.microsoft'];
/** A home page of Office: the only place a file is handed to. An open document can have the same host. */
const isAppHome = url => url.startsWith('https://') && HOME_HOSTS.includes(hostOf(url)) &&
  !/\/(open|edit|personal)\b|[?&](docid|resid|sourcedoc)=/i.test(url);

function readArgs(argv, cwd) {
  const appArg = argv.find(a => a.startsWith('--app='))?.slice('--app='.length).toLowerCase();
  const files = [];
  for (const arg of argv.slice(1)) {
    if (arg.startsWith('-'))
      continue;
    try {
      const file = arg.startsWith('file://') ? fileURLToPath(arg) : path.resolve(cwd, arg);
      if (file !== __filename && fs.statSync(file).isFile() && !files.includes(file))
        files.push(file);
    } catch {
      // not a file
    }
  }
  return { key: APPS[appArg] ? appArg : null, files };
}

function appOf(file, fallback) {
  const ext = path.extname(file).toLowerCase();
  return Object.keys(EXTENSIONS).find(key => EXTENSIONS[key].includes(ext)) ?? fallback ?? 'word';
}

const windowKeys = new Map(); // window -> app key

function windowOptions(key) {
  // The desktop reads the name when the window is made: each app keeps its own icon in the dock.
  app.setDesktopName(`typhon-${key}.desktop`);
  return {
    width: 1280,
    height: 820,
    minWidth: 900,
    minHeight: 600,
    title: APPS[key].title,
    icon: path.join(__dirname, 'icons', `${key}.svg`),
    autoHideMenuBar: true,
    webPreferences: { contextIsolation: true, nodeIntegration: false, sandbox: true, spellcheck: true },
  };
}

function adopt(win, key) {
  windowKeys.set(win, key);
  win.on('closed', () => windowKeys.delete(win));
  win.webContents.setWindowOpenHandler(({ url }) => {
    // Office opens an empty window first and sends it to the document later.
    if (url === '' || url === 'about:blank' || isMicrosoft(url))
      return { action: 'allow', outlivesOpener: true, overrideBrowserWindowOptions: windowOptions(key) };
    if (/^(https?|mailto):/i.test(url))
      shell.openExternal(url);
    return { action: 'deny' };
  });
  win.webContents.on('did-create-window', child => adopt(child, key));
  // Without an answer here, a page with unsaved changes makes the close button do nothing.
  win.webContents.on('will-prevent-unload', event => {
    const leave = dialog.showMessageBoxSync(win, {
      type: 'question',
      message: 'Đóng khi chưa lưu xong?',
      detail: 'Những thay đổi chưa lưu có thể bị mất.',
      buttons: ['Ở lại', 'Đóng'],
      defaultId: 0,
      cancelId: 0,
    });
    if (leave === 1)
      event.preventDefault();
  });
}

function openApp(key, file = null) {
  const win = new BrowserWindow(windowOptions(key));
  adopt(win, key);
  const handedOver = file ? uploadWhenReady(win, file) : () => false;
  keepLoading(win, key, handedOver);
  win.loadURL(APPS[key].url).catch(() => {}); // a redirect during loading is no failure
  return win;
}

// Runs in the page. The file input itself if there is one, else the button that asks for a file.
// It looks at the address itself: a script sent during a page change runs in the next page.
const PRESS_UPLOAD = `(() => {
  if (!${JSON.stringify(HOME_HOSTS)}.includes(location.hostname)) return true;
  const label = e => (e.getAttribute('aria-label') || e.innerText || '').normalize('NFC').replace(/\\s+/g, ' ').trim();
  const shown = [...document.querySelectorAll('button, [role=button], [role=menuitem], a')].filter(e => e.getClientRects().length);
  const target = shown.find(e => /^(upload( a)?( file| document| workbook| presentation)?|tải( tệp| tập tin| tài liệu)? lên|tải lên( một)?( tệp| tập tin| tài liệu| sổ làm việc| bản trình bày)?)$/i.test(label(e))) ||
    document.querySelector('input[type=file]');
  if (!target) return false;
  target.click();
  return true;
})()`;

function showHint(wc, text) {
  wc.executeJavaScript(`(() => {
    const bar = document.createElement('div');
    bar.textContent = ${JSON.stringify(text)};
    bar.style.cssText = 'position:fixed;bottom:16px;right:16px;z-index:2147483647;background:#18191f;color:#fff;' +
      'padding:10px 14px;border-radius:10px;font:13px/1.4 system-ui,sans-serif';
    document.body.append(bar);
    setTimeout(() => bar.remove(), 20000);
  })()`).catch(() => {});
}

const waitingPage = title => `data:text/html;charset=utf-8,${encodeURIComponent(`<!doctype html><title>${title}</title>
<style>:root{color-scheme:light dark}body{height:90vh;display:grid;place-content:center;text-align:center;
font:15px/1.6 system-ui,sans-serif}b{font-size:18px}</style>
<b>Chưa kết nối được tới ${title}</b>Mạng đang chập chờn hoặc bị ngắt. App sẽ tự vào ngay khi có mạng.`)}`;

let networkChangedAt = 0;

/**
 * Office shows its logo until the sign-in service answers, and waits for ever when the network drops that request.
 * Loads the home page again then. A document, or a sign-in being typed, is never loaded again.
 */
function keepLoading(win, key, handedOver) {
  const wc = win.webContents;
  let page = ''; // the address of the page on show
  let moving = true; // on the way to another page
  let since = Date.now();
  let tries = 0;
  let checking = false;

  const restart = () => {
    since = Date.now();
    moving = true;
  };
  const showWaiting = () => {
    restart();
    wc.loadURL(waitingPage(APPS[key].title)).catch(() => {});
  };
  wc.on('did-start-navigation', details => {
    if (details.isMainFrame && !details.isSameDocument)
      restart();
  });
  wc.on('did-navigate', (_event, url) => {
    page = url;
    moving = false;
    since = Date.now();
  });
  wc.on('did-fail-load', (_event, code, _text, _url, isMainFrame) => {
    if (!isMainFrame)
      return;
    moving = false;
    if (code !== -3 && (page === '' || page.startsWith('data:') || isAppHome(page))) // -3: given up for another page
      showWaiting();
  });

  const isStuck = async () => {
    if (page === '')
      return true;
    if (!isAppHome(page))
      return false;
    if (moving)
      return true;
    // Only the logo: no text yet. Asked of the frame, since the page itself answers only once it is loaded.
    const text = await Promise.race([
      wc.mainFrame.executeJavaScript('Boolean(document.body?.innerText.trim())').catch(() => false),
      new Promise(resolve => setTimeout(resolve, 2000, true)), // busy with a script: at work
    ]);
    return !text;
  };

  const timer = setInterval(async () => {
    if (checking || handedOver())
      return;
    checking = true;
    try {
      const waited = Date.now() - since;
      if (page.startsWith('data:')) {
        if (!moving && waited > OFFLINE_RETRY_MS && net.isOnline())
          wc.loadURL(APPS[key].url).catch(() => {});
        else if (moving && waited > STUCK_MS[0])
          showWaiting();
        return;
      }
      const began = since;
      const stuck = await isStuck();
      if (win.isDestroyed() || since !== began || handedOver())
        return;
      if (!stuck) {
        tries = 0;
        since = Date.now();
        return;
      }
      const changed = networkChangedAt > since && Date.now() - networkChangedAt > NETWORK_CHANGED_MS;
      if (!changed && waited < STUCK_MS[Math.min(tries, STUCK_MS.length - 1)])
        return;
      tries++;
      console.log(`[typhon-office] ${key}: no answer after ${Math.round(waited / 1000)} s, loading again (${tries})`);
      wc.stop();
      if (page === '') {
        showWaiting();
      } else {
        restart();
        wc.loadURL(APPS[key].url).catch(() => {});
      }
    } finally {
      checking = false;
    }
  }, 1000);
  win.on('closed', () => clearInterval(timer));
}

/** Hands the file to the page's own upload, again after a sign-in on the way. Returns whether the page has it. */
function uploadWhenReady(win, file) {
  const wc = win.webContents;
  const send = (method, params) => wc.debugger.sendCommand(method, params);
  let attempts = 0;
  let load = 0;
  let done = false; // the page has the file
  let busy = false;
  let failed = false;

  try {
    wc.debugger.attach('1.3');
  } catch (error) {
    console.error('[typhon-office] cannot attach the file:', error.message);
    return () => false;
  }
  const intercept = enabled => send('Page.setInterceptFileChooserDialog', { enabled }).catch(() => {});

  wc.debugger.on('message', async (_event, method, params) => {
    if (method !== 'Page.fileChooserOpened' || done || busy || !isAppHome(wc.getURL()))
      return;
    busy = true;
    try {
      await send('DOM.setFileInputFiles', { backendNodeId: params.backendNodeId, files: [file] });
      done = true;
    } catch (error) {
      console.error('[typhon-office] cannot attach the file:', error.message);
      failed = true;
      showHint(wc, `Không tự gắn được tệp. Bấm Upload (Tải lên) rồi chọn ${path.basename(file)}.`);
    }
    busy = false;
    intercept(false); // later uploads are the person's own
  });

  wc.on('did-start-navigation', details => {
    if (!details.isMainFrame || details.isSameDocument)
      return;
    load++;
    intercept(false);
  });

  wc.on('did-finish-load', async () => {
    const thisLoad = load;
    if (done || failed || attempts >= UPLOAD_ATTEMPTS || !isAppHome(wc.getURL()))
      return;
    await send('Page.enable').catch(() => {});
    await intercept(true);
    const until = Date.now() + UPLOAD_WAIT_MS;
    let pressed = false;
    while (!done && !win.isDestroyed() && load === thisLoad && Date.now() < until && !pressed) {
      // A press can take the page away to the sign-in, and the answer with it.
      pressed = await wc.executeJavaScript(PRESS_UPLOAD, true).catch(() => true);
      if (!pressed)
        await new Promise(resolve => setTimeout(resolve, 700));
    }
    if (pressed)
      attempts++; // a page that stayed at its logo was no attempt
    await new Promise(resolve => setTimeout(resolve, 4000));
    if (!done && !win.isDestroyed() && load === thisLoad && !failed)
      showHint(wc, `Bấm Upload (Tải lên): ${path.basename(file)} sẽ tự được chọn.`);
  });

  // The home page only served to upload: once this very document is open in a window of its own, it goes.
  const name = path.parse(file).name.normalize().toLowerCase();
  wc.on('did-create-window', child => {
    const check = () => {
      if (!done || win.isDestroyed() || child.isDestroyed())
        return;
      let shown = `${child.webContents.getURL()} ${child.webContents.getTitle()}`;
      try {
        shown = `${decodeURIComponent(child.webContents.getURL())} ${child.webContents.getTitle()}`;
      } catch {
        // an address with a stray percent sign: as it is
      }
      if (!isAppHome(child.webContents.getURL()) && shown.normalize().toLowerCase().includes(name))
        win.destroy();
    };
    child.webContents.on('did-finish-load', check);
    child.webContents.on('page-title-updated', check);
  });
  return () => done;
}

function open({ key, files }) {
  if (files.length) {
    for (const file of files)
      openApp(appOf(file, key), file);
    return;
  }
  const wanted = key ?? 'word';
  const existing = [...windowKeys].reverse().find(([, k]) => k === wanted)?.[0];
  if (!existing) {
    openApp(wanted);
    return;
  }
  if (existing.isMinimized())
    existing.restore();
  existing.show();
  existing.focus();
}

const request = readArgs(process.argv, process.cwd());
app.setName('Typhon Office');
app.setPath('userData', path.join(app.getPath('appData'), 'TyphonOffice'));
// Microsoft turns away browsers it does not know: this is the Chrome inside Electron.
app.userAgentFallback = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) ' +
  `Chrome/${process.versions.chrome.split('.')[0]}.0.0.0 Safari/537.36`;

if (!app.requestSingleInstanceLock(request)) {
  app.quit();
} else {
  app.on('second-instance', (_event, _argv, _cwd, other) => open(other));
  app.on('window-all-closed', () => app.quit());
  app.whenReady().then(() => {
    session.defaultSession.webRequest.onErrorOccurred(({ error }) => {
      if (error === 'net::ERR_NETWORK_CHANGED')
        networkChangedAt = Date.now();
    });
    hello.start({
      isKnownSite: site => MICROSOFT_HOSTS.some(d => site === d || site.endsWith(`.${d}`)) || site === 'github.com',
      openPage: (url, parent) => {
        const key = windowKeys.get(parent) ?? 'word';
        const win = new BrowserWindow(windowOptions(key));
        adopt(win, key);
        win.loadURL(url).catch(() => {});
      },
    });
    open(request);
  });
}
