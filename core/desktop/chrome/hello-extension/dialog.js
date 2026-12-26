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
// A click outside closes it. The focus can also leave for a moment while the window opens: look again.
addEventListener('blur', () => setTimeout(() => document.hasFocus() || send('leave')(), 200));
$('name').hidden = location.protocol !== 'file:';  // in Chrome the name is in the title bar

port.onMessage.addListener(s => {
    const create = s.kind === 'create';
    const who = create ? s.user : s.account?.name || s.account?.display || '';
    document.body.className = s.stage;
    $('title').textContent = s.stage === 'none' ? t(`Máy này chưa có khóa cho ${s.site}`, `No passkey for ${s.site} on this computer`) : create
        ? t(`Lưu khóa vân tay cho ${s.site}?`, `Save a passkey for ${s.site}?`)
        : t(`Đăng nhập vào ${s.site}`, `Sign in to ${s.site}`);
    $('text').textContent = {
        choose: t('Chọn tài khoản', 'Choose an account'),
        touch: t('Chạm vào cảm biến vân tay', 'Touch the fingerprint sensor') + (who && ` · ${who}`),
        none: s.add.length
            ? t('Thêm một lần, những lần sau chỉ cần chạm vân tay. Trang sẽ bảo bạn đăng nhập theo cách cũ trước.',
                'Add one once, then sign in with a touch. The site asks you to sign in the usual way first.')
            : t('Đăng nhập theo cách khác, rồi thêm khóa (passkey) trong phần Bảo mật của trang này.',
                'Sign in another way, then add a passkey in the security settings of this site.'),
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
    const words = {
        any: t('Thêm khóa vân tay', 'Add a passkey'),
        personal: t('Thêm khóa · tài khoản cá nhân', 'Add a passkey · personal account'),
        work: t('Thêm khóa · tài khoản trường, công ty', 'Add a passkey · work or school account'),
    };
    $('accounts').append(...s.add.map(page => {
        const button = document.createElement('button');
        button.textContent = words[page];
        button.onclick = () => port.postMessage({action: 'add', page});
        return button;
    }));
    $('accounts').firstChild?.focus();
});
port.onDisconnect.addListener(() => close());
