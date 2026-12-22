// EdgeOne Pages build entry for the Rust/WASM UI.
// The existing /functions JavaScript API remains unchanged; this script only
// builds rust-web into the static output directory expected by edgeone.json.

import { execSync } from 'node:child_process';
import { mkdtempSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const root = process.cwd();
const rustDir = path.join(root, 'rust-web');
const cargoBin = path.join(process.env.HOME || '/root', '.cargo', 'bin');
const trunkVersion = '0.22.3';

process.env.PATH = `${cargoBin}:${process.env.PATH || ''}`;

function run(command, options = {}) {
  console.log(`[rust-build] ${command}`);
  execSync(command, {
    stdio: 'inherit',
    cwd: options.cwd || root,
    env: process.env,
  });
}

function hasCommand(command) {
  try {
    execSync(`command -v ${command}`, { stdio: 'ignore', env: process.env });
    return true;
  } catch {
    return false;
  }
}

if (!existsSync(path.join(rustDir, 'Cargo.toml'))) {
  throw new Error(`Rust project not found: ${rustDir}`);
}

if (!hasCommand('cargo')) {
  console.log('[rust-build] Cargo not found, installing stable Rust...');
  run(
    "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable",
  );
}

run('rustup target add wasm32-unknown-unknown');

if (!hasCommand('trunk')) {
  const nodeArch = process.arch;
  if (nodeArch !== 'x64') {
    throw new Error(
      `Automatic Trunk install currently supports x64 Linux; received ${nodeArch}. Install Trunk manually or commit prebuilt dist-rust.`,
    );
  }

  const installDir = mkdtempSync(path.join(tmpdir(), 'trunk-'));
  const archive = path.join(installDir, 'trunk.tar.gz');
  const url = `https://github.com/trunk-rs/trunk/releases/download/v${trunkVersion}/trunk-x86_64-unknown-linux-gnu.tar.gz`;

  console.log(`[rust-build] Installing Trunk ${trunkVersion}...`);
  run(`curl -fL "${url}" -o "${archive}"`);
  run(`tar -xzf "${archive}" -C "${installDir}"`);
  run(
    `find "${installDir}" -type f -name trunk -exec install -m 755 {} "${cargoBin}/trunk" \\;`,
  );
}

run('trunk build --release', { cwd: rustDir });
run('node scripts/prepare-edgeone.mjs');

console.log('[rust-build] Rust/WASM output is ready in dist-rust.');
