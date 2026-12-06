/// <reference types="vitest/config" />
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// Porta fissa per `tauri dev` (devUrl in tauri.conf.json). Niente rete a runtime: tutto è in dist/.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'safari16', outDir: 'dist', emptyOutDir: true },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    css: false,
    // I test d'integrazione più lunghi (labels «progetto», bots «Tutti i bot», files) stanno sui
    // 0,4–0,6 s; con la macchina carica la suite rallenta di 10–12 volte e il limite predefinito
    // di 5 s li faceva scadere (e il test scaduto, ancora vivo, sporcava quello dopo). Il limite è
    // solo una rete contro i test appesi: i tempi da rispettare stanno nei bench, che non cambiano.
    testTimeout: 30_000,
  },
})
