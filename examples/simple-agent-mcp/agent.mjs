// Minimal MCP agent: drives `aquifer mcp` over stdio and checks the contract.
import { spawn } from 'node:child_process';
import readline from 'node:readline';

const bin = process.argv[2] ?? process.env.AQUIFER_BIN;
if (!bin) {
  console.error('usage: node agent.mjs <aquifer-binary>');
  process.exit(1);
}

const child = spawn(bin, ['mcp'], { env: process.env, stdio: ['pipe', 'pipe', 'pipe'] });
const pending = new Map();
let nextId = 0;
let responses = 0;
let stderr = '';

const fail = (message) => {
  console.error(`FAIL: ${message}`);
  child.kill();
  process.exit(1);
};
const ok = (message) => console.log(`ok: ${message}`);
const assert = (condition, message) => {
  if (!condition) fail(message);
};

const lines = readline.createInterface({ input: child.stdout });
lines.on('line', (line) => {
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    fail(`stdout is not JSON: ${line}`);
  }
  if (message.jsonrpc !== '2.0') fail(`stdout is not JSON-RPC: ${line}`);
  if (!('id' in message)) fail(`response without an id: ${line}`);
  responses += 1;
  const resolve = pending.get(message.id);
  if (!resolve) fail(`unexpected response id ${message.id}`);
  pending.delete(message.id);
  resolve(message);
});
child.stderr.on('data', (chunk) => {
  stderr += chunk;
});

function request(method, params = {}) {
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`timeout waiting for ${method}`));
    }, 15000);
    pending.set(id, (message) => {
      clearTimeout(timer);
      resolve(message);
    });
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
  });
}

function notify(method, params = {}) {
  child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method, params })}\n`);
}

try {
  const init = await request('initialize', {});
  assert(
    init.result?.serverInfo?.name === 'aquifer',
    `unexpected serverInfo: ${JSON.stringify(init.result)}`,
  );
  ok('initialize returned the aquifer server info');
  notify('notifications/initialized');

  const tools = await request('tools/list');
  const names = (tools.result?.tools ?? []).map((tool) => tool.name);
  for (const name of ['list_paths', 'read_config', 'propose_change']) {
    assert(names.includes(name), `tools/list is missing ${name}`);
  }
  ok(`tools/list advertised ${names.length} tools`);

  const paths = await request('tools/call', {
    name: 'list_paths',
    arguments: { prefix: 'apps/demo' },
  });
  const listed = (paths.result?.structuredContent?.paths ?? []).map((entry) => entry.path);
  assert(
    listed.includes('apps/demo'),
    `list_paths did not include apps/demo: ${JSON.stringify(listed)}`,
  );
  ok('list_paths found the demo source prefix');

  const read = await request('tools/call', {
    name: 'read_config',
    arguments: { path: 'apps/demo/greeting' },
  });
  const content = read.result?.structuredContent;
  assert(content?.value === 'hello from aquifer', `read_config returned ${JSON.stringify(content)}`);
  assert(content?.source === 'demo-env', `read_config source is ${content?.source}`);
  ok('read_config returned the value through policy');

  const proposal = await request('tools/call', {
    name: 'propose_change',
    arguments: {
      action: 'upsert',
      resource: 'Flag/demo-greeting',
      payload: { spec: { default: 'hello aquifer' } },
    },
  });
  const proposed = proposal.result?.structuredContent;
  assert(proposed?.status === 'pending', `propose_change returned ${JSON.stringify(proposed)}`);
  assert(
    typeof proposed?.proposal_id === 'string' && proposed.proposal_id.length > 0,
    'propose_change returned no proposal id',
  );
  ok(`propose_change queued a pending proposal (${proposed.proposal_id})`);

  child.stdin.end();
  const code = await new Promise((resolve) => child.on('exit', resolve));
  assert(code === 0, `aquifer mcp exited with ${code}`);
  assert(responses === nextId, `${responses} responses for ${nextId} requests`);

  for (const line of stderr.split('\n').filter((line) => line.trim())) {
    let message = null;
    try {
      message = JSON.parse(line);
    } catch {
      // a plain log line
    }
    assert(!message?.jsonrpc, `stderr carries JSON-RPC: ${line}`);
  }
  ok(`stdout carried exactly ${responses} JSON-RPC responses`);
  ok(`stderr carried logs only (${stderr.length} bytes)`);
} catch (error) {
  fail(error.message);
}
