/// <reference types="vitest/config" />
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// Fixed port for `tauri dev` (devUrl in tauri.conf.json). No network at runtime: everything is in dist/.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'safari16', outDir: 'dist', emptyOutDir: true },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    css: false,
    // The longest integration tests (labels, bots «All bots», files) take about 0.4–0.6 s; with the
    // machine under load the suite slows down 10–12 times and the default 5 s limit made them time
    // out (and the timed-out test, still alive, dirtied the next one). The limit is only a net
    // against hung tests: the times to meet are in the benches, which do not change.
    testTimeout: 30_000,
  },
})
