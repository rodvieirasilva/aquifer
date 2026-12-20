// HTTP client. The token is kept in memory only (never localStorage).

let token: string | null = null;

export function setToken(next: string | null): void {
  token = next;
}

export function getToken(): string | null {
  return token;
}

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

async function errorFrom(res: Response): Promise<ApiError> {
  let detail = res.statusText;
  try {
    const body = await res.json();
    detail = body?.detail ?? body?.title ?? detail;
  } catch {
    // keep status text
  }
  return new ApiError(res.status, detail);
}

export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const headers: Record<string, string> = {
    ...((init?.headers as Record<string, string> | undefined) ?? {}),
  };
  if (token) headers.authorization = `Bearer ${token}`;
  if (init?.body) headers['content-type'] = 'application/json';
  const res = await fetch(`/v1${path}`, { ...init, headers });
  if (!res.ok) throw await errorFrom(res);
  return (await res.json()) as T;
}

export async function rootApi<T>(path: string): Promise<T> {
  const res = await fetch(path);
  if (!res.ok) throw await errorFrom(res);
  return (await res.json()) as T;
}

export function post<T>(path: string, body: unknown): Promise<T> {
  return api<T>(path, { method: 'POST', body: JSON.stringify(body) });
}

export function del<T>(path: string): Promise<T> {
  return api<T>(path, { method: 'DELETE' });
}
