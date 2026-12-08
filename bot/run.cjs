/* Tra loi Issue / Discussion tren GitHub bang kb.json (chay trong GitHub Actions) */
const fs = require('fs');
const path = require('path');
const { match, looksSecret } = require(path.join(__dirname, 'kb.cjs'));

const REPO = process.env.GITHUB_REPOSITORY || 'Love-or-tire/Typhon-Linux';
const TOKEN = process.env.GH_PAT || '';
const OWNER = (process.env.REPO_OWNER || 'Love-or-tire').toLowerCase();

async function gh(pathname, opts) {
  const o = opts || {};
  const res = await fetch('https://api.github.com' + pathname, {
    method: o.method || 'GET',
    headers: {
      Authorization: 'Bearer ' + TOKEN,
      Accept: 'application/vnd.github+json',
      'User-Agent': 'TyphonBot',
      'Content-Type': 'application/json'
    },
    body: o.body
  });
  const txt = await res.text();
  try { return { status: res.status, data: JSON.parse(txt) }; } catch (e) { return { status: res.status, data: txt }; }
}

async function logTicket(obj) {
  const endpoint = process.env.TYPHON_ENDPOINT || '';
  if (!endpoint) return;
  await fetch(endpoint, { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body: JSON.stringify(obj) });
}

(async () => {
  if (!TOKEN) { console.log('Thieu GH_PAT'); return; }
  const f = process.env.GITHUB_EVENT_PATH;
  const ev = f ? JSON.parse(fs.readFileSync(f, 'utf8')) : {};

  if (ev.issue) {
    const issue = ev.issue;
    const author = (ev.comment && ev.comment.user && ev.comment.user.login) || (issue.user && issue.user.login) || '';
    if (!author || author.toLowerCase() === OWNER || /\[bot\]$/.test(author)) return console.log('bo qua: ' + author);
    const text = ((ev.comment && ev.comment.body) || '') + ' ' + (issue.title || '') + ' ' + (issue.body || '');
    if (looksSecret(text)) {
      await gh('/repos/' + REPO + '/issues/' + issue.number + '/comments', { method: 'POST', body: JSON.stringify({ body: 'Please edit your comment immediately to remove any credentials, tokens or private info.' }) });
      return console.log('canh bao lo bi mat');
    }
    const hit = match(text);
    if (hit) {
      await gh('/repos/' + REPO + '/issues/' + issue.number + '/comments', { method: 'POST', body: JSON.stringify({ body: hit.a }) });
      return console.log('tra loi: ' + hit.id);
    }
    await gh('/repos/' + REPO + '/issues/' + issue.number + '/comments', { method: 'POST', body: JSON.stringify({ body: 'This needs a maintainer to answer. I saved your question and forwarded it - please wait a bit.' }) });
    await logTicket({ event: 'discord_ticket', author: author, channel: 'github', text: text.slice(0, 800), question: text.slice(0, 800) });
    return console.log('da ghi ticket');
  }

  if (ev.discussion) {
    const d = ev.discussion;
    const author = (ev.comment && ev.comment.user && ev.comment.user.login) || 'unknown';
    const text = ((ev.comment && ev.comment.body) || '') + ' ' + (d.title || '') + ' ' + (d.body || '');
    const hit = match(text);
    const body = hit ? hit.a : 'This needs a maintainer to answer. I saved your question and forwarded it - please wait a bit.';
    const q = 'mutation($id: ID!, $body: String!) { addDiscussionComment(input: {discussionId: $id, body: $body}) { comment { id } } }';
    await gh('/graphql', { method: 'POST', body: JSON.stringify({ query: q, variables: { discussionId: d.node_id, body: body } }) });
    if (!hit) await logTicket({ event: 'discord_ticket', author: author, channel: 'github-discussion', text: text.slice(0, 800), question: text.slice(0, 800) });
    return console.log(hit ? 'tra loi discussion: ' + hit.id : 'discussion -> chu du an');
  }
  console.log('event khong ho tro');
})();
