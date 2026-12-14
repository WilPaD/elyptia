/// <reference types="vitest/config" />
import { fileURLToPath, URL } from 'node:url'
import { readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { defineConfig, type Plugin } from 'vite'
import vue from '@vitejs/plugin-vue'

/**
 * Genera `sw.js` a partir de `sw.template.js` con la lista de archivos de la compilación, para
 * que la app abra sin conexión desde la primera visita (también las partes que se cargan después).
 */
function serviceWorker(): Plugin {
  return {
    name: 'elyptia-service-worker',
    apply: 'build',
    generateBundle(_options, bundle) {
      const files = Object.keys(bundle).filter((f) => !f.endsWith('.map'))
      const statics = ['manifest.webmanifest', 'icons/icon-192.png', 'icons/icon-512.png', 'icons/maskable-192.png', 'icons/maskable-512.png']
      const precache = ['/index.html', ...files.filter((f) => f !== 'index.html').map((f) => `/${f}`), ...statics.map((f) => `/${f}`)]
      const version = createHash('sha256').update(files.sort().join('|')).digest('hex').slice(0, 12)
      const source = readFileSync(fileURLToPath(new URL('./sw.template.js', import.meta.url)), 'utf8')
        .replace('__VERSION__', version)
        .replace('__PRECACHE__', JSON.stringify(precache, null, 2))
      this.emitFile({ type: 'asset', fileName: 'sw.js', source })
    },
  }
}

// En desarrollo, la API la sirve `cargo run -p elyptia-server` en el puerto 3000.
const api = process.env.ELYPTIA_API ?? 'http://127.0.0.1:3000'

export default defineConfig({
  plugins: [vue(), serviceWorker()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
      '@assets': fileURLToPath(new URL('../assets', import.meta.url)),
    },
  },
  server: {
    port: 5173,
    proxy: { '/api': api },
    // Permite servir los logos de ../assets
    fs: { allow: ['..'] },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
  test: {
    environment: 'jsdom',
  },
})
