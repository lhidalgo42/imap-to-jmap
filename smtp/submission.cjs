const { createHash } = require('node:crypto');
const { mkdirSync, writeFileSync, renameSync } = require('node:fs');
const { join } = require('node:path');
const Database = require('better-sqlite3');
const parseAddress = require('nodemailer/lib/addressparser');

const CORE = 'urn:ietf:params:jmap:core', MAIL = 'urn:ietf:params:jmap:mail', SUB = 'urn:ietf:params:jmap:submission';
const MAX_SIZE = 10 * 1024 * 1024;
const sha = (value) => createHash('sha256').update(value).digest('hex');
const fail = (responseCode, message) => Object.assign(new Error(message), { responseCode });
// ponytail: accept ordinary ASCII addr-specs only. International addresses and quoted local parts need explicit SMTPUTF8 support.
function address(value) {
  if (typeof value !== 'string' || value.length > 254 || !/^[a-z0-9!#$%&'*+/=?^_`{|}~-]+(?:\.[a-z0-9!#$%&'*+/=?^_`{|}~-]+)*@[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)+$/i.test(value)) {
    throw fail(553, 'Unsupported email address');
  }
  const at = value.lastIndexOf('@');
  return value.slice(0, at) + value.slice(at).toLowerCase();
}

function prepare(raw, sender, envelope) {
  if (raw.length > MAX_SIZE) throw fail(552, 'Message too large');
  const end = raw.indexOf('\r\n\r\n');
  if (end < 1 || end > 65536) throw fail(554, 'Invalid MIME headers');
  const headers = new Map();
  const single = new Set(['from', 'to', 'cc', 'bcc', 'message-id']);
  const fields = raw.subarray(0, end).toString('latin1').split(/\r\n(?![ \t])/);
  for (const field of fields) {
    const match = /^([!-9;-~]+):([^\r\n]*(?:\r\n[ \t][^\r\n]*)*)$/.exec(field);
    if (!match || /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(field)) throw fail(554, 'Invalid MIME header');
    const name = match[1].toLowerCase();
    if (name.startsWith('resent-') || name === 'sender') throw fail(554, 'Sender and Resent headers are unsupported');
    if (!single.has(name)) continue;
    if (headers.has(name)) throw fail(554, 'Duplicate MIME address or Message-ID header');
    headers.set(name, match[2].replace(/\r\n[ \t]+/g, ' ').trim());
  }
  const addresses = (name) => parseAddress(headers.get(name) ?? '', { flatten: true }).map((entry) => address(entry.address));
  const from = addresses('from');
  if (from.length !== 1 || from[0] !== address(sender)) throw fail(553, 'From must match the authenticated sender');
  const to = addresses('to'), cc = addresses('cc'), bcc = addresses('bcc');
  if (!to.length) throw fail(554, 'Mailflare requires a visible To recipient');
  const recipients = new Set(envelope.map(address));
  const specified = [...to, ...cc, ...bcc];
  if (specified.some((addr) => !recipients.has(addr))) throw fail(554, 'Header recipients must match the SMTP envelope');
  if (specified.length !== new Set(specified).size || recipients.size > 50) throw fail(554, 'Duplicate or too many recipients');
  const hidden = [...recipients].filter((addr) => !to.includes(addr) && !cc.includes(addr));
  const match = /^<([\x21-\x3b\x3d\x3f-\x7e]{1,240})>$/.exec(headers.get('message-id') ?? '');
  if (!match || !match[1].includes('@')) throw fail(554, 'A stable Message-ID is required');
  // Canonicalize addressing for Mailflare's MIME parser. Never turn a Bcc into To/Cc.
  const rewritten = fields.filter((field) => !/^(from|to|cc|bcc):/i.test(field));
  rewritten.push(`From: ${from[0]}`, `To: ${to.join(',\r\n ')}`);
  if (cc.length) rewritten.push(`Cc: ${cc.join(',\r\n ')}`);
  if (hidden.length) rewritten.push(`Bcc: ${hidden.join(',\r\n ')}`);
  const result = Buffer.concat([Buffer.from(rewritten.join('\r\n'), 'latin1'), raw.subarray(end)]);
  if (result.length > MAX_SIZE) throw fail(552, 'Message too large');
  return { raw: result, messageId: match[1] };
}

function receipts(dir) {
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  const db = new Database(join(dir, 'smtp-receipts.sqlite'));
  db.pragma('journal_mode = WAL');
  db.pragma('synchronous = FULL');
  db.exec('CREATE TABLE IF NOT EXISTS receipts (key TEXT PRIMARY KEY, digest TEXT NOT NULL, sent TEXT)');
  const key = (scope) => sha(scope.join('\0'));
  return {
    claim: db.transaction((scope, digest) => {
      const k = key(scope);
      const prior = db.prepare('SELECT digest, sent FROM receipts WHERE key = ?').get(k);
      if (prior) return prior.digest !== digest ? 'conflict' : prior.sent ? 'accepted' : 'pending';
      db.prepare('INSERT INTO receipts (key, digest) VALUES (?, ?)').run(k, digest);
      return 'new';
    }).immediate,
    accept(scope, id) {
      db.prepare('UPDATE receipts SET sent = ? WHERE key = ?').run(id, key(scope));
    },
    sent(scope) { return db.prepare('SELECT sent FROM receipts WHERE key = ?').get(key(scope))?.sent; },
    release(scope) { db.prepare('DELETE FROM receipts WHERE key = ? AND sent IS NULL').run(key(scope)); },
    publish(scope, id) {
      const k = key(scope);
      const final = join(dir, `${k}.sent`);
      const tmp = `${final}.${process.pid}.tmp`;
      writeFileSync(tmp, id, { mode: 0o600 });
      renameSync(tmp, final);
    },
  };
}

function endpoint(value, origin, accountId) {
  const url = new URL(value.replaceAll('{accountId}', encodeURIComponent(accountId ?? '')), origin);
  if (url.origin !== origin || url.username || url.password) throw fail(451, 'Invalid Mailflare endpoint');
  return url;
}

async function login(origin, user, pass) {
  const headers = { authorization: `Basic ${Buffer.from(`${user}:${pass}`).toString('base64')}` };
  async function request(url, options = {}) {
    const response = await fetch(url, { ...options, headers: { ...headers, ...options.headers }, redirect: 'error', signal: AbortSignal.timeout(25000) });
    if (response.status === 401 || response.status === 403) throw fail(535, 'Mailflare rejected credentials');
    if (!response.ok) throw fail(451, 'Mailflare unavailable');
    return response.json();
  }
  const session = await request(endpoint('/jmap/session', origin));
  const accountId = session.primaryAccounts?.[SUB];
  if (!accountId || session.username?.toLowerCase() !== user.toLowerCase()) throw fail(535, 'Mailflare account mismatch');
  const api = endpoint(session.apiUrl, origin, accountId);
  const upload = endpoint(session.uploadUrl, origin, accountId);
  async function call(method, args) {
    const body = JSON.stringify({ using: [CORE, MAIL, SUB], methodCalls: [[method, { accountId, ...args }, 'smtp']] });
    const { methodResponses } = await request(api, { method: 'POST', headers: { 'content-type': 'application/json' }, body });
    const response = methodResponses?.find((tuple) => tuple[0] === method && tuple[2] === 'smtp')?.[1];
    if (!response) throw fail(451, 'Unexpected Mailflare response');
    return response;
  }
  const identities = (await call('Identity/get', {})).list;
  if (!Array.isArray(identities)) throw fail(451, 'Invalid identities response');
  return { accountId, identities, call, upload: (body) => request(upload, { method: 'POST', headers: { 'content-type': 'message/rfc822' }, body }) };
}

async function submit(client, store, envelope, raw) {
  const sender = address(envelope.mailFrom.address);
  const identity = client.identities.find((item) => item.email === sender);
  if (!identity || typeof identity.id !== 'string' || !identity.id.endsWith(`~${sender.toLowerCase()}`)) throw fail(553, 'Unauthorized sender');
  const folder = identity.id.slice(0, identity.id.lastIndexOf('~'));
  const { messageId, raw: mime } = prepare(raw, sender, envelope.rcptTo.map((rcpt) => rcpt.address));
  const scope = [client.accountId, `${folder}~sent`, messageId];
  const status = store.claim(scope, sha(mime));
  if (status === 'accepted') {
    store.publish(scope, store.sent(scope));
    return;
  }
  if (status === 'pending') throw fail(451, 'Previous delivery outcome unknown; check Mailflare before resending');
  if (status === 'conflict') throw fail(554, 'Message-ID already used with different content');
  let draft;
  try {
    const { blobId } = await client.upload(mime);
    if (!blobId) throw fail(451, 'Mailflare upload failed');
    const imported = await client.call('Email/import', { emails: { draft: { blobId, mailboxIds: { [`${folder}~drafts`]: true } } } });
    draft = imported.created?.draft?.id;
    if (!draft) throw fail(imported.notCreated?.draft?.type === 'forbidden' ? 553 : 451, 'Mailflare rejected message import');
  } catch (error) {
    store.release(scope); // No submission was attempted.
    throw error;
  }
  // ponytail: no generic JMAP idempotency key. After sending a submission request, an
  // uncertain delivery stays blocked, including upstream rejection/timeout after provider handoff.
  const unknown = () => fail(451, 'Mailflare did not confirm delivery; review the draft and delivery status');
  let result;
  try {
    result = await client.call('EmailSubmission/set', { create: { outgoing: { emailId: draft, identityId: identity.id } } });
  } catch {
    throw unknown(); // The request may have reached Mailflare: keep the claim.
  }
  const id = result.created?.outgoing?.emailId;
  if (typeof id === 'string' && /^msg_[A-Za-z0-9_-]+$/.test(id)) {
    store.accept(scope, id);
    store.publish(scope, id);
    return;
  }
  const rejected = result.notCreated?.outgoing;
  if (rejected && ['invalidProperties', 'invalidRecipients'].includes(rejected.type)) {
    store.release(scope);
    throw fail(554, 'Mailflare rejected the message');
  }
  // Mailflare also reports provider failures as `forbidden`; that includes transport
  // failures that cannot establish whether the provider accepted the message.
  throw unknown();
}

module.exports = { MAX_SIZE, address, fail, login, prepare, receipts, submit };
