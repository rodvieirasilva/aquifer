export interface Resource {
  kind: string;
  namespace: string;
  name: string;
  spec: any;
  metadata?: any;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface ResourceList {
  kind: string;
  items: Resource[];
}

export interface Whoami {
  consumer: string;
  namespace: string;
  kind: string;
  roles: string[];
  scopes: string[];
  admin: boolean;
  peer: boolean;
}

export interface AuditRecord {
  seq: number;
  id: string;
  ts: string;
  actor: string;
  consumer?: string;
  action: string;
  resource?: string;
  decision: string;
  reason?: string;
  source?: string;
  hash: string;
}

export interface Version {
  name: string;
  version: string;
  commit: string;
  build_time: string;
}

export interface ReadEntry {
  path: string;
  value?: string;
  sensitive: boolean;
  source?: string;
  version?: string;
  allowed: boolean;
  reason: string;
}

export interface Decision {
  allowed: boolean;
  reason: string;
  matched: string[];
  obligations: string[];
}

export interface FlagEvaluation {
  flag: string;
  value: unknown;
  variant?: string;
  reason: string;
}
