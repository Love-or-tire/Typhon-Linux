const path = require('path');
const fs = require('fs');
const KB_FILE = path.join(__dirname, 'kb.json');

function loadKB() {
  try { return JSON.parse(fs.readFileSync(KB_FILE, 'utf8')); } catch (e) { return []; }
}

function match(text) {
  const t = String(text || '').toLowerCase();
  let best = null, score = 0;
  for (const it of loadKB()) {
    let s = 0;
    for (const k of (it.keys || [])) if (t.includes(k)) s += Math.max(1, k.split(' ').length);
    if (s > score) { score = s; best = it; }
  }
  return score > 0 ? best : null;
}

function looksSecret(text) {
  return /(ghp_[a-z0-9]{20,}|aiza[0-9a-z_\-]{20,}|password\s*[:=]|api[_-]?key\s*[:=]|token\s*[:=])/i.test(text);
}

module.exports = { loadKB, match, looksSecret };
