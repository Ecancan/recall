import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

// Read SSR output and client HTML template
const ssrBundle = path.join(__dirname, '../dist/entry-server.js');
const clientHtml = path.join(__dirname, '../index.html');
const outDir = path.join(__dirname, '../dist');

async function prerender() {
  const html = await fs.readFile(clientHtml, 'utf-8');
  const { render } = await import(ssrBundle);
  const ssrContent = render();

  // Insert SSR content into placeholder
  const dom = new JSDOM(html);
  const root = dom.window.document.getElementById('root');
  if (root) {
    root.outerHTML = ssrContent;
  }

  // Inline CSS
  const cssPath = path.join(outDir, 'style.css');
  try {
    const css = await fs.readFile(cssPath, 'utf-8');
    const style = dom.window.document.createElement('style');
    style.textContent = css;
    dom.window.document.head.appendChild(style);
    // Remove link to CSS
    const links = dom.window.document.head.querySelectorAll('link[rel="stylesheet"]');
    for (const link of links) {
      if (link.href.includes('style.css')) {
        link.remove();
      }
    }
    // Delete CSS file
    await fs.unlink(cssPath);
  } catch (err) {
    console.warn('CSS not found for inlining:', err.message);
  }

  // Inline JS
  const jsPath = path.join(outDir, 'main.js');
  try {
    const js = await fs.readFile(jsPath, 'utf-8');
    // Remove any existing script tags with src containing main.tsx or main.js
    const scripts = dom.window.document.body.querySelectorAll('script[src]');
    for (const s of scripts) {
      if (s.src.includes('main.tsx') || s.src.includes('main.js')) {
        s.remove();
      }
    }
    // Inject inline script
    const script = dom.window.document.createElement('script');
    script.type = 'module';
    script.textContent = js;
    dom.window.document.body.appendChild(script);
    // Delete JS file
    await fs.unlink(jsPath);
  } catch (err) {
    console.warn('JS not found for inlining:', err.message);
  }

  // Delete entry-server.js (we don't need it)
  const serverPath = path.join(outDir, 'entry-server.js');
  await fs.unlink(serverPath).catch(() => {});

  // Write final HTML
  const finalHtml = dom.serialize();
  const outFile = path.join(outDir, 'index.html');
  await fs.writeFile(outFile, finalHtml);
  console.log('Prerendered index.html');
}

prerender().catch(err => {
  console.error('Prerender failed:', err);
  process.exit(1);
});