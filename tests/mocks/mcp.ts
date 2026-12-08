import type { McpSource } from "@/lib/api/mcp";
import type { Definition, ManagedMcp, McpRow } from "@/lib/api/mcpManagement";

export function managedMcpRow(
  entry: ManagedMcp,
  sources: McpSource[] = [],
): McpRow {
  return { entry, managed: true, sources };
}

export function managedMcpRows(entries: ManagedMcp[]): McpRow[] {
  return entries.map((entry) => managedMcpRow(entry));
}

/** Fixtures supply the composed protocol rows, without reimplementing discovery. */
export function originalMcpRow({
  id,
  name,
  sources,
  definition = sources[0].definition,
}: {
  id: string;
  name: string;
  sources: McpSource[];
  definition?: Definition;
}): McpRow {
  return {
    managed: false,
    sources,
    entry: {
      id,
      name,
      mode: "direct",
      definition: { type: definition.url ? "http" : "stdio", ...definition },
      oauth: false,
      clientId: null,
      scopes: [],
      bindings: [],
    },
  };
}
