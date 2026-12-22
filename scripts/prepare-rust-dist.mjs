// Make Trunk's generated index.html compatible with the project's strict CSP.
// Trunk emits an inline module bootstrap by default. This script moves that
// code into a content-hashed same-origin file so script-src can remain 'self'
// plus 'wasm-unsafe-eval' instead of allowing 'unsafe-inline'.

import { createHash } from 'node:crypto';
import { readdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';

const root = process.cwd();
const distDir = path.join(root, 'dist-rust');
const indexPath = path.join(distDir, 'index.html');
const bootstrapPattern = /^bootstrap-[a-f0-9]{16}\.js$/;
const inlineModulePattern =
  /<script\b(?![^>]*\bsrc=)[^>]*\btype=["']module["'][^>]*>([\s\S]*?)<\/script>/gi;

let html = await readFile(indexPath, 'utf8');
const inlineMatches = [...html.matchAll(inlineModulePattern)];

if (inlineMatches.length > 1) {
  throw new Error('Expected at most one inline module script in dist-rust/index.html.');
}

if (inlineMatches.length === 0) {
  console.log('[rust-dist] No inline module bootstrap found; output is already CSP-ready.');
  process.exit(0);
}

const existingFiles = await readdir(distDir);
await Promise.all(
  existingFiles
    .filter((file) => bootstrapPattern.test(file))
    .map((file) => rm(path.join(distDir, file), { force: true })),
);

const code = `${inlineMatches[0][1].trim()}\n`;
const hash = createHash('sha256').update(code).digest('hex').slice(0, 16);
const fileName = `bootstrap-${hash}.js`;

html = html.replace(inlineModulePattern, `<script type="module" src="/${fileName}"></script>`);
// Trunk's generated HTML can contain whitespace-only lines that fail
// git diff --check after the inline tag is moved to an external file.
html = html.replace(/[ \t]+$/gm, '');

await Promise.all([
  writeFile(path.join(distDir, fileName), code, 'utf8'),
  writeFile(indexPath, html, 'utf8'),
]);

console.log(`[rust-dist] Extracted inline module bootstrap to ${fileName}.`);
