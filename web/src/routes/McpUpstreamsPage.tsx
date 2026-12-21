import { ResourceListPage } from '../components/ResourceListPage';

export function McpUpstreamsPage() {
  return (
    <ResourceListPage
      kind="McpUpstream"
      segment="mcp-upstreams"
      title="MCP upstreams"
      subtitle="MCP servers this instance proxies through policy. Callers use /v1/mcp/proxy/{name}."
    />
  );
}
