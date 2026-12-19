// Share ByHand inside YouTube's own player menu (right-click on the video). YouTube draws that menu itself, so
// Chrome's context-menu item never appears there; this adds the same item to it, in YouTube's own style.
(() => {
  const MARK = 'typhon-sbh';
  const SVG = 'http://www.w3.org/2000/svg';
  // Built with the DOM API: YouTube enforces Trusted Types, which refuse innerHTML.
  const icon = () => {
    const svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('width', '24');
    svg.setAttribute('height', '24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '2');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    for (const d of ['M18 8a3 3 0 1 0-2.8-4M6 15a3 3 0 1 0 2.8 4M18 16a3 3 0 1 0 0 .01', 'm8.6 13.5 6.8 3M15.4 7.5l-6.8 3']) {
      const path = document.createElementNS(SVG, 'path');
      path.setAttribute('d', d);
      svg.appendChild(path);
    }
    return svg;
  };

  const pageUrl = () => {
    const u = new URL(location.href);
    // A video's own link, without playlist or time noise that changes nothing for the receiver.
    const v = u.searchParams.get('v');
    return u.pathname === '/watch' && v ? `${u.origin}/watch?v=${encodeURIComponent(v)}` : location.href;
  };

  function addTo(menu) {
    const panel = menu.querySelector('.ytp-panel-menu');
    if (!panel || panel.querySelector(`.${MARK}`)) return;
    const item = document.createElement('div');
    item.className = `ytp-menuitem ${MARK}`;
    item.setAttribute('role', 'menuitem');
    item.tabIndex = 0;
    const iconBox = document.createElement('div');
    iconBox.className = 'ytp-menuitem-icon';
    iconBox.appendChild(icon());
    const label = document.createElement('div');
    label.className = 'ytp-menuitem-label';
    label.textContent = 'Share ByHand';
    item.append(iconBox, label);
    const go = e => {
      e.preventDefault();
      e.stopPropagation();
      try { chrome.runtime.sendMessage({type: 'share', url: pageUrl()}); } catch (_e) { /* extension reloaded */ }
      const player = menu.closest('.html5-video-player');
      if (player) player.dispatchEvent(new MouseEvent('click', {bubbles: true}));
      menu.style.display = 'none';
    };
    item.addEventListener('click', go);
    item.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') go(e); });
    panel.insertBefore(item, panel.firstChild);
  }

  const scan = () => document.querySelectorAll('.ytp-contextmenu').forEach(addTo);
  new MutationObserver(scan).observe(document.documentElement, {childList: true, subtree: true});
  document.addEventListener('contextmenu', () => setTimeout(scan, 0), true);
  scan();
})();
