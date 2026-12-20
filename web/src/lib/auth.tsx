import { createContext, useContext, useMemo, useState } from 'react';
import { api, setToken } from './api';
import type { Whoami } from './types';

interface AuthValue {
  token: string | null;
  identity: Whoami | null;
  login: (token: string) => Promise<void>;
  logout: () => void;
}

const AuthContext = createContext<AuthValue>({
  token: null,
  identity: null,
  login: async () => {},
  logout: () => {},
});

export function AuthProvider({ children }: { children: React.ReactNode }) {
  const [token, setTokenState] = useState<string | null>(null);
  const [identity, setIdentity] = useState<Whoami | null>(null);

  const value = useMemo<AuthValue>(
    () => ({
      token,
      identity,
      login: async (next: string) => {
        setToken(next);
        try {
          const who = await api<Whoami>('/auth/whoami');
          setIdentity(who);
          setTokenState(next);
        } catch (error) {
          setToken(null);
          throw error;
        }
      },
      logout: () => {
        setToken(null);
        setIdentity(null);
        setTokenState(null);
      },
    }),
    [token, identity],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthValue {
  return useContext(AuthContext);
}
