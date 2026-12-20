import { KeyRound, LogIn } from 'lucide-react';
import { useState } from 'react';
import { useAuth } from '../lib/auth';

export function LoginPage() {
  const { login } = useAuth();
  const [token, setToken] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await login(token.trim());
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex min-h-dvh items-center justify-center bg-slate-50 p-6 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      <form onSubmit={(event) => void submit(event)} className="ui-card w-full max-w-md space-y-5 p-6">
        <div className="space-y-1">
          <div className="flex items-center gap-2 text-lg font-semibold">
            <KeyRound size={20} /> Aquifer
          </div>
          <p className="ui-text-muted text-sm">
            Paste an API token. The bootstrap admin token is printed once by
            <code className="ui-code mx-1">aquifer init</code> or
            <code className="ui-code mx-1">aquifer serve</code>.
          </p>
        </div>
        <label className="block space-y-1 text-sm">
          <span className="font-medium">API token</span>
          <input
            className="ui-input font-mono"
            type="password"
            autoComplete="off"
            spellCheck={false}
            placeholder="aq_..."
            value={token}
            onChange={(event) => setToken(event.target.value)}
          />
        </label>
        {error && <p className="ui-danger text-sm">{error}</p>}
        <button type="submit" className="ui-btn-primary w-full" disabled={busy || !token.trim()}>
          <LogIn size={15} /> {busy ? 'Connecting…' : 'Connect'}
        </button>
        <p className="ui-text-muted text-xs">
          The token is kept in memory only and is lost when the page reloads.
        </p>
      </form>
    </div>
  );
}
