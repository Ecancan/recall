import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';

test('React prerender preserves the Astro document and inlines all assets', () => {
  assert.ok(existsSync('vite.config.ts'), 'Vite prerender configuration is missing');
  const baseline = readFileSync('reference/astro-index.html', 'utf8');
  const output = readFileSync('dist/index.html', 'utf8');
  assert.equal(output, baseline, 'The generated HTML must preserve every baseline byte');
  assert.ok(!/<script[^>]+src=|<link[^>]+(?:stylesheet|modulepreload)/i.test(output));
});
