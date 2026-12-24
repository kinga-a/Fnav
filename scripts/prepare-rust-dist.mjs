// Prepare Trunk output for EdgeOne and strict CSP.
//
// Trunk emits an inline module bootstrap by default. Move that code into a
// content-hashed same-origin file so script-src can remain 'self' plus
// 'wasm-unsafe-eval' instead of allowing 'unsafe-inline'.
//
// Small progressive-enhancement scripts are also content-hashed and injected
// here. They are classic same-origin scripts and do not require relaxing CSP.

import { createHash } from 'node:crypto';
import { copyFile, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';

const root = process.cwd();
const distDir = path.join(root, 'dist-rust');
const indexPath = path.join(distDir, 'index.html');
const assetsDir = path.join(root, 'scripts/assets');
const bootstrapPattern = /^bootstrap-[a-f0-9]{16}\.js$/;
const inlineModulePattern =
  /<script\b(?![^>]*\bsrc=)[^>]*\btype=["']module["'][^>]*>([\s\S]*?)<\/script>/gi;

const enhancementEntries = [
  {
    source: 'fnav-boot-watchdog.js',
    outputPrefix: 'boot-watchdog',
    attribute: 'data-fnav-boot-watchdog',
    defer: false,
  },
  {
    source: 'fnav-layout-morph.js',
    outputPrefix: 'layout-morph',
    attribute: 'data-fnav-layout-morph',
    defer: true,
  },
];

const hash16 = (code) => createHash('sha256').update(code).digest('hex').slice(0, 16);

let html = await readFile(indexPath, 'utf8');
const inlineMatches = [...html.matchAll(inlineModulePattern)];

if (inlineMatches.length > 1) {
  throw new Error('Expected at most one inline module script in dist-rust/index.html.');
}

const hasInlineBootstrap = inlineMatches.length === 1;
let bootstrapCode = '';

if (hasInlineBootstrap) {
  bootstrapCode = `${inlineMatches[0][1].trim()}\n`;
}

const existingFiles = await readdir(distDir);

const staticAssets = [
  'favicon.ico',
  'apple-touch-icon.png',
  'manifest.json',
  'icon-192.png',
  'icon-512.png',
];

await Promise.all(
  staticAssets.map(async (file) => {
    try {
      await copyFile(path.join(root, 'public', file), path.join(distDir, file));
      console.log(`[rust-dist] Copied ${file}.`);
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
      console.warn(`[rust-dist] Skipped missing static asset: ${file}`);
    }
  }),
);

for (const entry of enhancementEntries) {
  const filePattern = new RegExp(`^${entry.outputPrefix}-[a-f0-9]{16}\\.js$`);
  const tagPattern = new RegExp(
    `<script\\b[^>]*\\b${entry.attribute}\\b[^>]*><\\/script>\\s*`,
    'gi',
  );

  await Promise.all(
    existingFiles
      .filter((file) => filePattern.test(file))
      .map((file) => rm(path.join(distDir, file), { force: true })),
  );

  html = html.replace(tagPattern, '');
}

if (hasInlineBootstrap) {
  await Promise.all(
    existingFiles
      .filter((file) => bootstrapPattern.test(file))
      .map((file) => rm(path.join(distDir, file), { force: true })),
  );

  const bootstrapFileName = `bootstrap-${hash16(bootstrapCode)}.js`;

  html = html.replace(
    inlineModulePattern,
    `<script type="module" src="/${bootstrapFileName}"></script>`,
  );

  await writeFile(path.join(distDir, bootstrapFileName), bootstrapCode, 'utf8');
  console.log(`[rust-dist] Extracted inline module bootstrap to ${bootstrapFileName}.`);
}

const injectedTags = [];

for (const entry of enhancementEntries) {
  const sourcePath = path.join(assetsDir, entry.source);
  const code = await readFile(sourcePath, 'utf8');
  const fileName = `${entry.outputPrefix}-${hash16(code)}.js`;
  const deferAttribute = entry.defer ? ' defer' : '';
  const tag = `<script ${entry.attribute}${deferAttribute} src="/${fileName}"></script>`;

  await writeFile(path.join(distDir, fileName), code, 'utf8');
  injectedTags.push(tag);
  console.log(`[rust-dist] Prepared ${entry.outputPrefix} script ${fileName}.`);
}

html = html.replace(/[ \t]+$/gm, '');

if (injectedTags.length > 0) {
  if (!/<\/head>/i.test(html)) {
    throw new Error('Expected </head> in dist-rust/index.html.');
  }

  const injection = `  ${injectedTags.join('\n  ')}\n  </head>`;
  html = html.replace(/<\/head>/i, injection);
}

await writeFile(indexPath, html, 'utf8');
