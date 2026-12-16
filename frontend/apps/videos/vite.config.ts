import { defineConfig, type Plugin } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/postcss'
import autoprefixer from 'autoprefixer'
import { fileURLToPath, URL } from 'node:url'
import { createRequire } from 'node:module'
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'

const outDir = fileURLToPath(new URL('../../../backend/builtin-apps/videos/site', import.meta.url))

const coreDist = dirname(createRequire(import.meta.url).resolve('@ffmpeg/core'))
const coreSource = { js: 'ffmpeg-core.js', wasm: 'ffmpeg-core.wasm' }
const coreHash = createHash('sha256')
  .update(readFileSync(join(coreDist, coreSource.wasm)))
  .digest('hex')
  .slice(0, 10)
const coreOut = { js: `ffmpeg-core-${coreHash}.js`, wasm: `ffmpeg-core-${coreHash}.wasm` }

function ffmpegAssets(): Plugin {
  const prefix = '/ffmpeg-core/'
  const hashed: Record<string, string> = { [coreOut.js]: coreSource.js, [coreOut.wasm]: coreSource.wasm }
  return {
    name: 'ffmpeg-assets',
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const url = request.url || ''
        if (!url.startsWith(prefix)) {
          next()
          return
        }
        const name = decodeURIComponent(url.slice(prefix.length).split('?')[0])
        const source = hashed[name]
        if (!source) {
          next()
          return
        }
        const file = join(coreDist, source)
        response.setHeader(
          'Content-Type',
          source.endsWith('.wasm') ? 'application/wasm' : 'text/javascript; charset=utf-8',
        )
        response.setHeader('Content-Length', String(statSync(file).size))
        response.end(readFileSync(file))
      })
    },
    closeBundle() {
      const target = join(outDir, 'ffmpeg-core')
      mkdirSync(target, { recursive: true })
      copyFileSync(join(coreDist, coreSource.js), join(target, coreOut.js))
      copyFileSync(join(coreDist, coreSource.wasm), join(target, coreOut.wasm))
    },
  }
}

export default defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  plugins: [vue(), ffmpegAssets()],
  define: {
    __FFMPEG_JS__: JSON.stringify(coreOut.js),
    __FFMPEG_WASM__: JSON.stringify(coreOut.wasm),
  },
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('../../src', import.meta.url)),
    },
  },
  base: './',
  css: {
    postcss: {
      plugins: [tailwindcss(), autoprefixer()],
    },
  },
  build: {
    outDir,
    emptyOutDir: true,
  },
  worker: {
    format: 'iife',
  },
})