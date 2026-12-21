import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider, createRootRoute, createRoute, createRouter } from '@tanstack/react-router';
import { AppShell } from './components/AppShell';
import { AuthProvider } from './lib/auth';
import { AuditPage } from './routes/AuditPage';
import { ConsumersPage } from './routes/ConsumersPage';
import { DashboardPage } from './routes/DashboardPage';
import { FederationPage } from './routes/FederationPage';
import { FlagsPage } from './routes/FlagsPage';
import { ItemsPage } from './routes/ItemsPage';
import { McpUpstreamsPage } from './routes/McpUpstreamsPage';
import { PoliciesPage } from './routes/PoliciesPage';
import { RetentionPage } from './routes/RetentionPage';
import { SchemasPage } from './routes/SchemasPage';
import { SettingsPage } from './routes/SettingsPage';
import { SourcesPage } from './routes/SourcesPage';
import { WebhooksPage } from './routes/WebhooksPage';

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      staleTime: 10_000,
      refetchOnWindowFocus: false,
    },
  },
});

const rootRoute = createRootRoute({ component: AppShell });

const routes = [
  createRoute({ getParentRoute: () => rootRoute, path: '/', component: DashboardPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/items', component: ItemsPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/sources', component: SourcesPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/consumers', component: ConsumersPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/policies', component: PoliciesPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/flags', component: FlagsPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/federation', component: FederationPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/webhooks', component: WebhooksPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/retention', component: RetentionPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/schemas', component: SchemasPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/mcp-upstreams', component: McpUpstreamsPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/audit', component: AuditPage }),
  createRoute({ getParentRoute: () => rootRoute, path: '/settings', component: SettingsPage }),
];

const routeTree = rootRoute.addChildren(routes);
export const router = createRouter({ routeTree });

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <RouterProvider router={router} />
      </AuthProvider>
    </QueryClientProvider>
  );
}
