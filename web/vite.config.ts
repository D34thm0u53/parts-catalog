import { defineConfig } from 'vite';

export default defineConfig({
  // Relative asset paths so the static build works from any sub-path (e.g. GitHub Pages).
  base: './',
  server: { port: 5175, host: true },
  build: { target: 'es2022' },
});
