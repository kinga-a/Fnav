// EdgeOne Pages build entry for the Rust/WASM UI.
//
// The Rust release artifacts under dist-rust are committed to Git. EdgeOne's
// build image may not have a working Rust installer (for example, `chmod` can
// be unavailable), so cloud builds must not compile Rust. Rebuild artifacts
// locally with:
//
//   pnpm run build:rust
//
// Then commit the updated dist-rust files before pushing.

import { execSync } from 'node:child_process';
import { existsSync, readdirSync } from 'node:fs';
import path from 'node:path';

const root = process.cwd();
const distDir = path.join(root, 'dist-rust');
const indexFile = path.join(distDir, 'index.html');

function run(command) {
  console.log(`[rust-build] ${command}`);
  execSync(command, {
    stdio: 'inherit',
    cwd: root,
    env: process.env,
  });
}

if (!existsSync(indexFile)) {
  console.error(`[rust-build] Missing ${path.relative(root, indexFile)}.`);
  console.error(
    '[rust-build] Run `pnpm run build:rust` locally, commit dist-rust, and push again.',
  );
  process.exit(1);
}

const files = readdirSync(distDir);
if (!files.some((file) => file.endsWith('.wasm'))) {
  console.error('[rust-build] No .wasm artifact found in dist-rust.');
  console.error(
    '[rust-build] Rebuild locally with `pnpm run build:rust` and commit the generated files.',
  );
  process.exit(1);
}

console.log('[rust-build] Using committed Rust/WASM artifacts from dist-rust.');
run('node scripts/prepare-rust-dist.mjs');
run('node scripts/prepare-edgeone.mjs');
console.log('[rust-build] EdgeOne output is ready.');
