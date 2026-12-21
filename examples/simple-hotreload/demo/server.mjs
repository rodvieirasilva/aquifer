// Tiny demo consumer: shows the current greeting from Aquifer and updates it
// live over SSE. No dependencies; Node 20+.
import http from 'node:http';

const url = process.env.AQUIFER_URL ?? 'http://127.0.0.1:8766';
const token = process.env.AQUIFER_TOKEN ?? '';
const name = process.env.SERVICE_NAME ?? 'demo';
const port = Number(process.env.PORT ?? 8080);
const prefix = process.env.AQUIFER_PREFIX ?? 'apps/demo';

let greeting = '(loading)';
let flagGreeting = '(loading)';
let updatedAt = new Date().toISOString();

function escapeHtml(value) {
  return value.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
}

async function refresh() {
  const res = await fetch(`${url}/v1/bundle?prefix=${encodeURIComponent(prefix)}&limit=50`, {
    headers: { authorization: `Bearer ${token}` },
  });
  if (!res.ok) return;
  const body = await res.json();
  const entry = body.entries.find((e) => e.path.endsWith('/greeting'));
  if (entry?.value !== undefined) {
    greeting = entry.value;
    updatedAt = new Date().toISOString();
  }
  const flagRes = await fetch(`${url}/v1/flags/evaluate`, {
    method: 'POST',
    headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
    body: JSON.stringify({
      flag: 'demo-greeting',
      context: { consumer: name, kind: 'service' },
    }),
  });
  if (flagRes.ok) {
    const flagBody = await flagRes.json();
    const evaluation = flagBody.evaluations?.[0];
    if (evaluation) {
      flagGreeting = String(evaluation.value);
      updatedAt = new Date().toISOString();
    }
  }
}

async function watchOnce() {
  const res = await fetch(`${url}/v1/events`, {
    headers: { authorization: `Bearer ${token}`, accept: 'text/event-stream' },
  });
  if (!res.body) throw new Error(`events: HTTP ${res.status}`);
  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  for (;;) {
    const { value, done } = await reader.read();
    if (done) return;
    buffer += decoder.decode(value, { stream: true });
    let index = buffer.indexOf('\n\n');
    while (index >= 0) {
      const frame = buffer.slice(0, index);
      buffer = buffer.slice(index + 2);
      if (frame.includes('event:') && !frame.includes('heartbeat')) await refresh();
      index = buffer.indexOf('\n\n');
    }
  }
}

async function watch() {
  for (;;) {
    try {
      await watchOnce();
    } catch {
      // Server restarting or network dropped: retry shortly.
    }
    await new Promise((resolve) => setTimeout(resolve, 1000));
  }
}

await refresh();
http
  .createServer((_req, res) => {
    res.setHeader('content-type', 'text/html; charset=utf-8');
    res.end(`<!doctype html>
<html><head><meta charset="utf-8"><title>${escapeHtml(name)}</title>
<style>body{font-family:system-ui,sans-serif;max-width:40rem;margin:4rem auto;padding:0 1rem}
code{background:#eee;padding:.2rem .4rem;border-radius:.3rem}</style></head>
<body><h1>${escapeHtml(name)}</h1>
<p>Current config <code>${escapeHtml(prefix)}/greeting</code>:</p>
<p style="font-size:2rem"><strong>${escapeHtml(greeting)}</strong></p>
<p>Flag <code>demo-greeting</code> (edit it in the UI):</p>
<p style="font-size:2rem"><strong>${escapeHtml(flagGreeting)}</strong></p>
<p style="color:#666">updated ${escapeHtml(updatedAt)} · served by Aquifer</p>
</body></html>`);
  })
  .listen(port, '0.0.0.0', () => console.log(`${name} on :${port} greeting=${greeting}`));

void watch();
