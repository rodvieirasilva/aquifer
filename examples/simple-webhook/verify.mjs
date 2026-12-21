// Assert the last recorded delivery is a valid, signed Aquifer webhook.
import crypto from 'node:crypto';
import fs from 'node:fs';

const fail = (message) => {
  console.error(`FAIL: ${message}`);
  process.exit(1);
};

const secret = process.env.AQUIFER_WEBHOOK_SECRET;
if (!secret) fail('AQUIFER_WEBHOOK_SECRET is required');
const file = process.argv[2];
const lines = fs.readFileSync(file, 'utf8').split('\n').filter(Boolean);
if (lines.length === 0) fail('no webhook deliveries recorded');

const record = JSON.parse(lines.at(-1));
if (record.event !== 'flag.changed') fail(`unexpected event ${record.event}`);
if (!record.delivery) fail('missing x-aquifer-delivery header');

const expected = `sha256=${crypto.createHmac('sha256', secret).update(record.body).digest('hex')}`;
if (record.signature !== expected) {
  fail(`bad HMAC signature: ${record.signature} != ${expected}`);
}
console.log('ok: x-aquifer-signature is a valid HMAC-SHA256 of the body');

const payload = JSON.parse(record.body);
if (payload.event?.kind !== 'flag.changed') fail(`unexpected payload event ${payload.event?.kind}`);
if (!payload.delivery_id || payload.delivery_id !== record.delivery) {
  fail('payload delivery_id does not match the x-aquifer-delivery header');
}
console.log('ok: payload carries the flag.changed event envelope');
