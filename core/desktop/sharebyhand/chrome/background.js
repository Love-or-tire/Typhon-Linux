// Right click (and the toolbar button) hands a link or the selected text to `typhon`, which asks
// where to send it. The extension reads no page content: only what the menu gives it.
const HOST = 'io.typhon.sharebyhand';

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: 'sharebyhand',
    title: 'ShareByHand',
    contexts: ['page', 'link', 'selection', 'image', 'video', 'audio'],
  });
});

function send(message) {
  if (!message.text && !/^https?:\/\//.test(message.url ?? '')) return;
  chrome.runtime.sendNativeMessage(HOST, message, () => {
    if (chrome.runtime.lastError) console.warn(chrome.runtime.lastError.message);
  });
}

chrome.contextMenus.onClicked.addListener((info) => {
  if (info.selectionText) return send({ text: info.selectionText });
  // The most specific address: the link, else the media, else the page (a YouTube video page).
  const media = /^https?:/.test(info.srcUrl ?? '') ? info.srcUrl : undefined;
  send({ url: info.linkUrl ?? media ?? info.pageUrl });
});

chrome.action.onClicked.addListener(async () => {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  send({ url: tab?.url });
});
