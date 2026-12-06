import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import inlineAssets from './plugins/inline'

export default defineConfig({
  plugins: [react(), inlineAssets()],
  build: {
    assetsInlineLimit: Infinity,
    cssCodeSplit: false,
    rollupOptions: {
      input: '/src/main.tsx',
      output: {
        assetFileNames: '[name][extname]',
        chunkFileNames: '[name].js',
        entryFileNames: '[name].js',
      },
    },
  },
  ssr: {
    target: 'node',
    noExternal: ['react', 'react-dom'],
    external: ['node:fs', 'node:path', 'node:url'],
  },
})