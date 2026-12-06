#!/bin/bash
set -e
cd "$(dirname "$0")"

# Type check
npx tsc --noEmit

# Client build
echo "Building client..."
npx vite build --outDir dist-client

# Save client assets
cp dist-client/main.js dist-client/main.js.bak
cp dist-client/style.css dist-client/style.css.bak

# SSR build
echo "Building SSR..."
npx vite build --ssr src/entry-server.tsx --outDir dist

# Copy client assets into dist
cp dist-client/main.js.bak dist/main.js
cp dist-client/style.css.bak dist/style.css

# Prerender
echo "Prerendering..."
node scripts/prerender.mjs

# Cleanup
rm -rf dist-client
rm dist/main.js.bak dist/style.css.bak 2>/dev/null || true

echo "Build complete"