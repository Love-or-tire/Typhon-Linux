'use strict';
const vi = navigator.language.startsWith('vi');
const t = (vietnamese, english) => vi ? vietnamese : english;
const $ = id => document.getElementById(id);
const port = chrome.runtime.connect({name: `dialog:${location.hash.slice(1)}`});

const send = action => () => port.postMessage({action});
$('cancel').textContent = t('Hủy', 'Cancel');
$('retry').textContent = t('Thử lại', 'Try again');
$('other').textContent = t('Dùng điện thoại hoặc khóa USB', 'Use a phone or USB key');
for (const id of ['cancel', 'retry', 'other'])
    $(id).onclick = send(id);
addEventListener('keydown', e => e.key === 'Escape' && send('cancel')());

port.onMessage.addListener(s => {
    const create = s.kind === 'create';
    const who = create ? s.user : s.account?.name || s.account?.display || '';
    document.body.className = s.stage;
    $('title').textContent = create
        ? t(`Lưu khóa vân tay cho ${s.site}?`, `Save a passkey for ${s.site}?`)
        : t(`Đăng nhập vào ${s.site}`, `Sign in to ${s.site}`);
    $('text').textContent = {
        choose: t('Chọn tài khoản', 'Choose an account'),
        touch: t('Chạm vào cảm biến vân tay', 'Touch the fingerprint sensor') + (who && ` · ${who}`),
        failed: t('Chưa nhận ra vân tay', 'Fingerprint not recognised'),
    }[s.stage];
    $('retry').hidden = s.stage !== 'failed';
    $('other').hidden = !s.other;
    $('accounts').replaceChildren(...s.stage !== 'choose' ? [] : s.accounts.map(a => {
        const button = document.createElement('button');
        button.textContent = a.name || a.display || s.site;
        button.onclick = () => port.postMessage({action: 'pick', account: a.id});
        return button;
    }));
    $('accounts').firstChild?.focus();
});
port.onDisconnect.addListener(() => close());
