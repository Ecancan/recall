import type { Plugin } from 'vite';
import fs from 'node:fs/promises';
import path from 'node:path';

export default function inlineAssets(): Plugin {
  return {
    name: 'vite-plugin-inline-assets',
    enforce: 'post',
    async closeBundle() {
      // Do nothing; we'll rely on prerender script
    },
  };
}