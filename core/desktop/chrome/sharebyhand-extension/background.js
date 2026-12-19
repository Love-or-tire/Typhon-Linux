// Typhon Share ByHand for Chrome: one right-click item on pages, links, images and videos. The URL goes
// to the local Share ByHand daemon, which opens the camera and sends it on the hand gesture.
const CONTEXTS = ['page', 'link', 'image', 'video', 'audio', 'selection', 'frame'];

function makeMenu() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({id: 'sbh', title: 'Share ByHand', contexts: CONTEXTS});
  });
}
chrome.runtime.onInstalled.addListener(makeMenu);
chrome.runtime.onStartup.addListener(makeMenu);

const notify = message => chrome.notifications.create({
  type: 'basic', iconUrl: 'icon.png', title: 'Share ByHand', message,
});

const isWeb = u => typeof u === 'string' && /^https?:/i.test(u);

// What the user pointed at: an image's own file, else the link around it; a video or song as the page
// that plays it (its src is a blob: on YouTube and most players); otherwise the link or the page.
function pickUrl(info, tab) {
  const page = info.pageUrl || tab?.url;
  const order = info.mediaType === 'image' ? [info.srcUrl, info.linkUrl, page]
    : info.mediaType ? [info.linkUrl, page, info.srcUrl]
    : [info.linkUrl, info.frameUrl && info.frameUrl !== page ? info.frameUrl : null, page];
  return order.find(isWeb);
}

async function share(url) {
  if (!isWeb(url)) {
    notify('Chỉ chia sẻ được liên kết http/https.');
    return;
  }
  try {
    const r = await fetch(`http://127.0.0.1:5890/api/share?url=${encodeURIComponent(url)}`, {method: 'POST'});
    const j = await r.json();
    notify(j.ok ? (j.camera ? 'Camera đã bật: đưa tay ra trước camera để gửi.' : 'Đã nhận, nhưng không mở được camera.')
      : j.disabled ? 'Share ByHand đang tắt trong Cài đặt.' : `Không gửi được (${j.error || 'lỗi'}).`);
  } catch (_e) {
    notify('Dịch vụ Share ByHand chưa chạy.');
  }
}

chrome.contextMenus.onClicked.addListener((info, tab) => share(pickUrl(info, tab)));

// YouTube's player draws its own right-click menu (Chrome's never shows over the video): youtube.js adds an item
// there and asks for the share through this message.
chrome.runtime.onMessage.addListener((msg, sender) => {
  if (msg && msg.type === 'share' && sender.tab) share(msg.url);
});
