// Typhon Share ByHand for Chrome: a right-click item on pages, links and images. The URL goes to the
// local Share ByHand daemon, which opens the camera and sends it on the hand gesture.
const MENU = {page: 'Share ByHand: trang này', link: 'Share ByHand: liên kết', image: 'Share ByHand: hình ảnh'};

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    for (const [ctx, title] of Object.entries(MENU))
      chrome.contextMenus.create({id: `sbh-${ctx}`, title, contexts: [ctx]});
  });
});

const notify = message => chrome.notifications.create({
  type: 'basic', iconUrl: 'icon.png', title: 'Share ByHand', message,
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const url = info.srcUrl || info.linkUrl || info.pageUrl || tab?.url;
  if (!url || !/^https?:/i.test(url)) {
    notify('Chỉ chia sẻ được liên kết http/https.');
    return;
  }
  try {
    const r = await fetch(`http://127.0.0.1:5890/api/share?url=${encodeURIComponent(url)}`, {method: 'POST'});
    const j = await r.json();
    notify(j.ok ? 'Camera đã bật: đưa tay ra trước camera để gửi.' : `Không gửi được (${j.error || 'đang tắt'}).`);
  } catch (_e) {
    notify('Dịch vụ Share ByHand chưa chạy.');
  }
});
