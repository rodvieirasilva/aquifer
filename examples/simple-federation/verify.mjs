// Assert one side of the federation audit trail.
import fs from 'node:fs';

const fail = (message) => {
  console.error(`FAIL: ${message}`);
  process.exit(1);
};

const [side, file] = process.argv.slice(2);
const records = JSON.parse(fs.readFileSync(file, 'utf8')).records ?? [];

if (side === 'edge') {
  const record = records.find(
    (r) => r.action === 'federation.read' && r.resource === 'edge/app/token',
  );
  if (!record) fail('edge audit has no federation.read for edge/app/token');
  if (record.decision !== 'allow') fail(`edge federation.read was ${record.decision}`);
  if (record.details?.peer !== 'hub') fail(`edge audit peer is ${record.details?.peer}`);
  if (!record.trace_id || record.trace_id !== record.details?.trace_id) {
    fail('edge audit trace_id is missing or does not match details.trace_id');
  }
  console.log(`ok: edge audit traced federation.read (${record.trace_id})`);
} else if (side === 'hub') {
  const record = records.find(
    (r) => r.action === 'read' && r.resource === 'federated/edge/app/token',
  );
  if (!record) fail('hub audit has no read for federated/edge/app/token');
  if (record.decision !== 'allow') fail(`hub read was ${record.decision}`);
  if (record.source !== 'federated-edge') fail(`hub read source is ${record.source}`);
  console.log('ok: hub audit traced the read through federated-edge');
} else {
  fail(`unknown side ${side}`);
}
