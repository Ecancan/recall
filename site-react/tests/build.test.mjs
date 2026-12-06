import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

test('SSR output contains complete static content and only inline assets', () => {
  const path = new URL('../dist/index.html', import.meta.url);
  assert.ok(fs.existsSync(path), 'SSR prerender must produce dist/index.html');
  const html = fs.readFileSync(path, 'utf8');
  assert.match(html, /Araç değişir/);
  assert.match(html, /Switch tools/);
  assert.match(html, /Product Sync meeting/);
  assert.match(html, /html\[lang=tr\]/);
  assert.doesNotMatch(html, /<script[^>]+src=/);
  // Allow Google Fonts stylesheet link
  const linkMatches = html.match(/<link[^>]+rel="stylesheet"/g);
  if (linkMatches) {
    linkMatches.forEach(link => {
      assert.ok(
        link.includes('fonts.googleapis.com'),
        `Unexpected stylesheet link: ${link}. Only Google Fonts allowed.`
      );
    });
  }
  assert.doesNotMatch(html, /border-left:\s*[23]px solid var\(--color-accent\)/);
});
