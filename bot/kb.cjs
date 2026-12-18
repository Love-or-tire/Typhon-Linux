const path = require('path');
const fs = require('fs');
const KB_FILE = path.join(__dirname, 'kb.json');

function loadKB() {
  try { return JSON.parse(fs.readFileSync(KB_FILE, 'utf8')); } catch (e) { return []; }
}

// Latin letters only - "Khởi động" accents are stripped so a VI issue still matches.
function fold(s) {
  return String(s || '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/đ/gi, 'd')
    .toLowerCase();
}

// Best keyword hit wins. Long phrases score higher than single words so a
// specific question ("edge glow stays red") beats a generic keyword ("transfer").
function match(text) {
  const t = fold(text);
  let best = null;
  let score = 0;
  for (const item of loadKB()) {
    let s = 0;
    for (const key of (item.keys || [])) {
      const k = fold(key);
      if (k && t.includes(k)) s += Math.max(1, k.split(/\s+/).length);
    }
    if (s > score) { score = s; best = item; }
  }
  return score > 0 ? best : null;
}

function looksSecret(text) {
  return /(ghp_[a-z0-9]{20,}|github_pat_[a-z0-9_]{20,}|aiza[0-9a-z_\-]{20,}|xox[baprs]-[a-z0-9-]{10,}|password\s*[:=]|api[_-]?key\s*[:=]|token\s*[:=])/i.test(String(text || ''));
}

// The reply language follows the question: Vietnamese accents, or a VI stopword
// that English users would not type.
function replyLang(text) {
  const raw = String(text || '');
  if (/[ăâđêôơưàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵ]/i.test(raw)) return 'vi';
  if (/\b(minh|mình|bạn|ban|khong|không|loi|lỗi|cai|cài|duoc|được|sao|giup|giúp|nhu|như)\b/i.test(raw)) return 'vi';
  return 'en';
}

module.exports = { loadKB, match, looksSecret, replyLang, fold };
