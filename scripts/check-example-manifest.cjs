#!/usr/bin/env node
/**
 * Verify the examples/ manifest used by the Rust runtime test suite.
 *
 * Root cause: examples/ is a set of directories, each holding a Deno/TS
 * function that scripts/test.sh and the crates/* integration tests load by
 * name. A directory without an entrypoint, or an entry that deno.json no
 * longer points at, fails deep inside the Rust test run with an unrelated
 * file-not-found error - expensive to diagnose and easy to miss in review.
 *
 * CommonJS to match scripts/esbr.cjs and scripts/format.js. No dependencies.
 *
 *   node scripts/check-example-manifest.cjs
 */
'use strict';
const { readdirSync, existsSync, readFileSync, statSync } = require('node:fs');
const { join, relative } = require('node:path');

const REPO = join(__dirname, '..');
const EX = join(REPO, 'examples');
const ENTRY_NAMES = ['index.ts', 'index.js', 'index.tsx', 'index.mts', 'mod.ts', 'main.ts'];
const RESERVED = new Set(['_shared', 'assets', 'node_modules']);

const errors = [];
const examples = [];
let dirs;
try {
  dirs = readdirSync(EX).filter((e) => !e.startsWith('.') && !RESERVED.has(e))
    .map((e) => join(EX, e))
    .filter((p) => { try { return statSync(p).isDirectory(); } catch { return false; } });
} catch { dirs = []; }

for (const dir of dirs) {
  const name = relative(EX, dir);
  const entry = ENTRY_NAMES.find((n) => existsSync(join(dir, n)));
  if (!entry) { errors.push(`${name}: no entrypoint (${ENTRY_NAMES.join(', ')})`); continue; }
  const body = readFileSync(join(dir, entry), 'utf8');
  if (!/\b(Deno\.serve|serve\s*\(|export default|addEventListener)\b/.test(body)) {
    errors.push(`${name}/${entry}: no serve/export-default handler found`);
  }
  examples.push({ name, entry, lines: body.split('\n').length });
}

// deno.json imports/tasks that reference a missing example directory.
const deno = join(EX, 'deno.json');
let referenced = [];
if (existsSync(deno)) {
  let cfg;
  try { cfg = JSON.parse(readFileSync(deno, 'utf8')); } catch (e) { errors.push(`examples/deno.json: invalid JSON (${e.message})`); }
  if (cfg) {
    const text = JSON.stringify(cfg);
    referenced = [...new Set([...text.matchAll(/\.\/([a-z0-9-]+)\//gi)].map((m) => m[1]))]
      .filter((n) => !RESERVED.has(n));
    for (const n of referenced) if (!examples.some((x) => x.name === n)) errors.push(`examples/deno.json references missing example "./${n}/"`);
  }
}

console.log(`Examples: ${examples.length} directories, ${referenced.length} referenced from deno.json`);
if (errors.length) {
  for (const e of errors) console.error(`  - ${e}`);
  console.error(`\n${errors.length} problem(s); fix before the Rust integration suite runs.`);
} else {
  console.log('OK: every example has an entrypoint and a handler; deno.json references resolve.');
}
process.exitCode = errors.length ? 1 : examples.length === 0 ? 2 : 0;
