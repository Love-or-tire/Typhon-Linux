/* Typhon support bot - answers GitHub issues and discussions from kb.json.
 * Runs in GitHub Actions on issue / issue_comment / discussion events.
 * Rules: never answer the maintainer or a bot; reply in the question's
 * language; no KB hit becomes a ticket instead of a guess; never echo a
 * leaked credential back into the thread.
 */
const fs = require('fs');
const path = require('path');
const { match, looksSecret, replyLang } = require(path.join(__dirname, 'kb.cjs'));

const REPO = process.env.GITHUB_REPOSITORY || 'Love-or-tire/Typhon-Linux';
const TOKEN = process.env.GH_PAT || process.env.GITHUB_TOKEN || '';
const OWNER = (process.env.REPO_OWNER || 'Love-or-tire').toLowerCase();
const TICKET_ENDPOINT = process.env.TYPHON_ENDPOINT || '';

const FALLBACK = {
  en: 'Thanks for the report. This one needs the maintainer, and your question has been queued for a direct answer. Meanwhile, paste your typhon info and typhon doctor output here (redact anything private) so the reply can be specific.',
  vi: 'Cảm ơn bạn đã báo. Câu này cần chủ dự án trả lời trực tiếp, mình đã ghi lại và chuyển cho chủ dự án. Trong lúc chờ, bạn dán giúp kết quả typhon info và typhon doctor vào đây (che phần riêng tư) để trả lời đúng trọng tâm.'
};

const SECRET_WARNING = {
  en: 'Your comment appears to contain a token, password or API key. Edit the comment and remove it now, then revoke the exposed credential - the edit history keeps a copy, so revoking is the only reliable fix.',
  vi: 'Bạn vừa dán token / mật khẩu / API key vào issue. Hãy sửa bình luận và xóa ngay phần đó, rồi thu hồi (revoke) khóa đã lộ. Lịch sử sửa của issue vẫn giữ bản sao, nên thu hồi khóa là cách chắc chắn nhất.'
};

async function gh(endpoint, opts) {
  const o = opts || {};
  const res = await fetch('https://api.github.com' + endpoint, {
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
  if (!TICKET_ENDPOINT) return;
  try {
    await fetch(TICKET_ENDPOINT, {
      method: 'POST',
      headers: { 'Content-Type': 'text/plain;charset=utf-8' },
      body: JSON.stringify(obj)
    });
  } catch (e) {
    console.log('ticket log failed: ' + e.message);
  }
}

async function commentIssue(issueNumber, body) {
  const res = await gh('/repos/' + REPO + '/issues/' + issueNumber + '/comments', {
    method: 'POST',
    body: JSON.stringify({ body: body })
  });
  if (res.status >= 300) console.log('comment failed ' + res.status + ': ' + JSON.stringify(res.data).slice(0, 300));
  return res;
}

async function handleIssue(ev) {
  const issue = ev.issue;
  const author = (ev.comment && ev.comment.user && ev.comment.user.login) || (issue.user && issue.user.login) || '';
  if (!author) return 'skip: unknown author';
  if (author.toLowerCase() === OWNER) return 'skip: maintainer';
  if (/\[bot\]$/i.test(author)) return 'skip: bot';

  // issue_comment also fires on pull requests; the bot only serves issues.
  if (issue.pull_request) return 'skip: pull request';

  // A new comment is judged on its own text, not the whole thread again.
  const text = ev.comment
    ? String(ev.comment.body || '')
    : [issue.title, issue.body].filter(Boolean).join('\n');
  const lang = replyLang(text);
  const key = lang === 'vi' ? 'vi' : 'en';

  if (looksSecret(text)) {
    await commentIssue(issue.number, SECRET_WARNING[key]);
    return 'warned: secret';
  }

  // An edited issue was answered when it was opened: only re-check it for secrets.
  if (ev.action === 'edited') return 'skip: edit (no secret)';

  const hit = match(text);
  if (hit) {
    await commentIssue(issue.number, hit[key] || hit.en);
    return 'answered: ' + hit.id + ' (' + key + ')';
  }

  await commentIssue(issue.number, FALLBACK[key]);
  await logTicket({
    event: 'discord_ticket',
    author: author,
    channel: 'github-issue',
    link: issue.html_url,
    lang: key.toUpperCase(),
    topic: 'HARD',
    status: 'waiting-owner',
    question: text.slice(0, 800)
  });
  return 'ticket: ' + author;
}

async function handleDiscussion(ev) {
  const d = ev.discussion;
  const author = (ev.comment && ev.comment.user && ev.comment.user.login) || (d.user && d.user.login) || '';
  if (!author) return 'skip: unknown author';
  if (author.toLowerCase() === OWNER || /\[bot\]$/i.test(author)) return 'skip: ' + author;

  const text = [ev.comment && ev.comment.body, d.title, d.body].filter(Boolean).join('\n');
  const hit = match(text);
  const lang = replyLang(text);
  const key = lang === 'vi' ? 'vi' : 'en';
  const body = hit ? (hit[key] || hit.en) : FALLBACK[key];

  const query = 'mutation($id: ID!, $body: String!) { addDiscussionComment(input: {discussionId: $id, body: $body}) { comment { id } } }';
  const res = await gh('/graphql', { method: 'POST', body: JSON.stringify({ query: query, variables: { id: d.node_id, body: body } }) });
  if (res.status >= 300 || (res.data && res.data.errors)) console.log('discussion reply failed: ' + JSON.stringify(res.data).slice(0, 300));

  if (!hit) {
    await logTicket({
      event: 'discord_ticket',
      author: author,
      channel: 'github-discussion',
      link: d.url || '',
      lang: key.toUpperCase(),
      topic: 'HARD',
      status: 'waiting-owner',
      question: text.slice(0, 800)
    });
  }
  return hit ? 'answered discussion: ' + hit.id + ' (' + key + ')' : 'discussion -> owner';
}

(async () => {
  if (!TOKEN) { console.log('GH_PAT / GITHUB_TOKEN missing'); process.exitCode = 0; return; }
  const eventPath = process.env.GITHUB_EVENT_PATH;
  const exists = eventPath && fs.existsSync(eventPath);
  const ev = exists ? JSON.parse(fs.readFileSync(eventPath, 'utf8')) : {};
  let result = 'unsupported event';
  if (ev.issue) result = await handleIssue(ev);
  else if (ev.discussion) result = await handleDiscussion(ev);
  console.log(result);
})().catch(error => {
  console.error('bot failed: ' + ((error && error.stack) || error));
  process.exitCode = 1;
});