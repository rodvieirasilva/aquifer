import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const backend = process.env.AQUIFER_SERVER ?? 'http://127.0.0.1:8766';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    port: 5173,
    proxy: {
      '/v1': backend,
      '/healthz': backend,
      '/readyz': backend,
      '/version': backend,
      '/metrics': backend,
      '/.well-known': backend,
    },
  },
  build: {
    outDir: 'dist',
    sourcemap: false,
  },
});
