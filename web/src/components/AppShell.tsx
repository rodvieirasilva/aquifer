import { useNavigate, useRouterState } from '@tanstack/react-router';
import {
  Activity,
  Blocks,
  Clock,
  Database,
  FileJson,
  Flag,
  KeyRound,
  LayoutDashboard,
  LogOut,
  Moon,
  Network,
  Plug,
  ScrollText,
  Settings,
  ShieldCheck,
  Sun,
  Webhook,
} from 'lucide-react';
import { useState } from 'react';
import { Outlet } from '@tanstack/react-router';
import { useAuth } from '../lib/auth';
import { useEventStream } from '../lib/events';
import { useVersion } from '../lib/queries';
import { applyTheme, initTheme, type Theme } from '../lib/theme';
import { LoginPage } from '../routes/LoginPage';

const nav = [
  { to: '/', label: 'Dashboard', icon: LayoutDashboard },
  { to: '/items', label: 'Secrets & Config', icon: KeyRound },
  { to: '/sources', label: 'Sources', icon: Database },
  { to: '/consumers', label: 'Consumers', icon: ShieldCheck },
  { to: '/policies', label: 'Policies', icon: Blocks },
  { to: '/flags', label: 'Flags', icon: Flag },
  { to: '/federation', label: 'Federation', icon: Network },
  { to: '/webhooks', label: 'Webhooks', icon: Webhook },
  { to: '/retention', label: 'Retention', icon: Clock },
  { to: '/schemas', label: 'Schemas', icon: FileJson },
  { to: '/mcp-upstreams', label: 'MCP upstreams', icon: Plug },
  { to: '/audit', label: 'Audit', icon: ScrollText },
  { to: '/settings', label: 'Settings', icon: Settings },
];

export function AppShell() {
  const { token, identity, logout } = useAuth();
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const version = useVersion();
  const [theme, setTheme] = useState<Theme>(initTheme);
  useEventStream(Boolean(token));

  if (!token) {
    return <LoginPage />;
  }

  const current = nav.find((entry) => entry.to === pathname) ?? nav[0];

  return (
    <div className="flex h-dvh flex-col bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      <header className="flex h-14 shrink-0 items-center justify-between border-b border-slate-200 px-4 dark:border-slate-800">
        <div className="flex items-center gap-3">
          <span className="text-base font-semibold tracking-tight">Aquifer</span>
          <span className="ui-pill hidden sm:inline-flex">{current.label}</span>
        </div>
        <div className="flex items-center gap-2">
          <span
            className="flex items-center gap-1 text-xs text-emerald-600 dark:text-emerald-400"
            title="SSE stream connected while logged in"
          >
            <Activity size={14} /> live
          </span>
          <button
            type="button"
            className="ui-btn-ghost"
            aria-label="toggle theme"
            onClick={() => {
              const next: Theme = theme === 'dark' ? 'light' : 'dark';
              applyTheme(next);
              setTheme(next);
            }}
          >
            {theme === 'dark' ? <Sun size={15} /> : <Moon size={15} />}
          </button>
          <button type="button" className="ui-btn-ghost" onClick={logout}>
            <LogOut size={15} />
            <span className="hidden sm:inline">{identity?.consumer ?? 'logout'}</span>
          </button>
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <nav
          aria-label="Main"
          className="hidden w-56 shrink-0 flex-col gap-1 overflow-y-auto border-r border-slate-200 p-3 md:flex dark:border-slate-800"
        >
          {nav.map((entry) => {
            const Icon = entry.icon;
            const active = pathname === entry.to;
            return (
              <button
                key={entry.to}
                type="button"
                onClick={() => void navigate({ to: entry.to })}
                className={`flex items-center gap-2 rounded-lg px-3 py-2 text-left text-sm transition ${
                  active
                    ? 'bg-blue-600 text-white'
                    : 'hover:bg-slate-200 dark:hover:bg-slate-800'
                }`}
                aria-current={active ? 'page' : undefined}
              >
                <Icon size={16} />
                {entry.label}
              </button>
            );
          })}
        </nav>

        <div className="flex min-w-0 flex-1 flex-col">
          <nav
            aria-label="Main"
            className="flex gap-1 overflow-x-auto border-b border-slate-200 px-2 py-2 md:hidden dark:border-slate-800"
          >
            {nav.map((entry) => {
              const Icon = entry.icon;
              const active = pathname === entry.to;
              return (
                <button
                  key={entry.to}
                  type="button"
                  onClick={() => void navigate({ to: entry.to })}
                  className={`flex shrink-0 items-center gap-1 rounded-full px-3 py-1.5 text-xs ${
                    active ? 'bg-blue-600 text-white' : 'bg-slate-200 dark:bg-slate-800'
                  }`}
                  aria-current={active ? 'page' : undefined}
                >
                  <Icon size={13} />
                  {entry.label}
                </button>
              );
            })}
          </nav>

          <main className="custom-scroll min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
            <Outlet />
          </main>

          <footer className="flex shrink-0 items-center justify-between border-t border-slate-200 px-4 py-1.5 text-[11px] text-slate-500 dark:border-slate-800 dark:text-slate-400">
            <span>
              aquifer {version.data?.version ?? 'dev'} · {version.data?.commit ?? 'dev'}
            </span>
            <span>{version.data?.build_time ?? ''}</span>
          </footer>
        </div>
      </div>
    </div>
  );
}
