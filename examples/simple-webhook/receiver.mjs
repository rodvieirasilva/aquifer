// Tiny webhook receiver: records every signed POST from Aquifer as JSONL.
import fs from 'node:fs';
import http from 'node:http';

const arg = (name, fallback) => {
  const index = process.argv.indexOf(name);
  return index >= 0 ? process.argv[index + 1] : fallback;
};

const port = Number(arg('--port', '8832'));
const out = arg('--out', 'received.jsonl');
fs.writeFileSync(out, '');

http
  .createServer((req, res) => {
    if (req.method === 'GET' && req.url === '/healthz') {
      res.end('ok');
      return;
    }
    let body = '';
    req.on('data', (chunk) => {
      body += chunk;
    });
    req.on('end', () => {
      if (req.method === 'POST' && req.url === '/hook') {
        fs.appendFileSync(
          out,
          `${JSON.stringify({
            event: req.headers['x-aquifer-event'] ?? null,
            delivery: req.headers['x-aquifer-delivery'] ?? null,
            signature: req.headers['x-aquifer-signature'] ?? null,
            body,
          })}\n`,
        );
        console.log(`recorded ${req.headers['x-aquifer-event']} (${body.length} bytes)`);
      }
      res.statusCode = 200;
      res.end('ok');
    });
  })
  .listen(port, '127.0.0.1', () => console.log(`receiver on :${port}`));
