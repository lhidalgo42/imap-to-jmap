const assert = require('node:assert/strict');
const { test } = require('node:test');
const { prepare, receipts } = require('../smtp/submission.cjs');
const { mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const sender = 'pilot@example.test', to = 'to@example.test', cc = 'cc@example.test', bcc = 'bcc@example.test';
const mime = (headers = `To: ${to}\r\nCc: ${cc}`) => Buffer.from(`From: ${sender}\r\n${headers}\r\nMessage-ID: <fixture@example.test>\r\nContent-Type: application/octet-stream\r\n\r\nþ body`);

test('envelope adds hidden recipients and preserves body bytes', () => {
  const raw = mime();
  const result = prepare(raw, sender, [to, cc, bcc]);
  assert.match(result.raw.toString('latin1'), /\r\nBcc: bcc@example.test\r\n/);
  assert.deepEqual(result.raw.subarray(result.raw.indexOf('\r\n\r\n')), raw.subarray(raw.indexOf('\r\n\r\n')));
  assert.equal(result.messageId, 'fixture@example.test');
});

test('rejects header recipients outside the envelope and a spoofed From', () => {
  assert.throws(() => prepare(mime(), sender, [to]), { responseCode: 554 });
  assert.throws(() => prepare(mime(`To: ${to}\r\nTo: ${cc}`), sender, [to, cc]), { responseCode: 554 });
  assert.throws(() => prepare(mime(`To: ${to}`), 'other@example.test', [to]), { responseCode: 553 });
  assert.throws(() => prepare(mime(`Bcc: ${bcc}`), sender, [bcc]), { responseCode: 554 });
});

test('receipts persist in-flight vs accepted states and scope duplicate sends', () => {
  const dir = mkdtempSync(join(tmpdir(), 'smtp-receipts-'));
  try {
    const store = receipts(dir);
    const scope = ['acct', 'sent', 'fixture@example.test'];
    assert.equal(store.claim(scope, 'digest'), 'new');
    assert.equal(receipts(dir).claim(scope, 'digest'), 'pending');
    assert.equal(store.claim(scope, 'different'), 'conflict');
    store.accept(scope, 'sent-id');
    assert.equal(receipts(dir).claim(scope, 'digest'), 'accepted');
    assert.equal(store.claim(['other', ...scope.slice(1)], 'digest'), 'new');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
