// Minimal upstream MCP-ish server for the proxy demo. Echoes JSON-RPC.
import http from 'node:http';

const index = process.argv.indexOf('--port');
const port = Number(index >= 0 ? process.argv[index + 1] : 8898);

http
  .createServer((req, res) => {
    let body = '';
    req.on('data', (chunk) => {
      body += chunk;
    });
    req.on('end', () => {
      let request = {};
      try {
        request = JSON.parse(body);
      } catch {
        // keep defaults
      }
      res.setHeader('content-type', 'application/json');
      res.end(
        JSON.stringify({
          jsonrpc: '2.0',
          id: request.id ?? 1,
          result: { upstream: 'echo', method: request.method ?? 'unknown' },
        }),
      );
    });
  })
  .listen(port, '127.0.0.1', () => console.log(`upstream on :${port}`));
