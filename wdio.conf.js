import os from 'node:os';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = path.dirname(fileURLToPath(import.meta.url));
const driverPath = process.env.TAURI_DRIVER_BIN || path.join(os.homedir(), '.cargo', 'bin', 'tauri-driver');
let driver;
let dataRoot;

export const config = {
  runner: 'local',
  specs: ['./e2e/acceptance/**/*.spec.js'],
  maxInstances: 1,
  host: '127.0.0.1',
  port: 4444,
  path: '/',
  capabilities: [{
    maxInstances: 1,
    'tauri:options': {
      application: path.join(root, 'src-tauri', 'target', 'debug', 'yt-tweak'),
    },
  }],
  logLevel: 'warn',
  framework: 'mocha',
  reporters: ['spec'],
  mochaOpts: { ui: 'bdd', timeout: 120000 },

  onPrepare() {
    if (!existsSync(driverPath)) {
      throw new Error(`tauri-driver was not found at ${driverPath}. Install it or set TAURI_DRIVER_BIN.`);
    }
    dataRoot = mkdtempSync(path.join(os.tmpdir(), 'stream-grabber-e2e-'));
    process.env.XDG_DATA_HOME = path.join(dataRoot, 'data');
    process.env.FAKE_YTDLP_SCENARIO = 'progress';
    process.env.PATH = `${path.join(root, 'e2e', 'bin')}${path.delimiter}${path.join(os.homedir(), '.cargo', 'bin')}${path.delimiter}${process.env.PATH || ''}`;

    const result = spawnSync('npm', ['run', 'tauri', '--', 'build', '--debug', '--no-bundle'], {
      cwd: root,
      env: process.env,
      stdio: 'inherit',
    });
    if (result.status !== 0) throw new Error('Failed to build the debug Tauri application for acceptance tests.');
  },

  beforeSession() {
    driver = spawn(driverPath, [], { env: process.env, stdio: 'inherit' });
    driver.on('error', (error) => console.error('tauri-driver failed:', error));
  },

  afterSession() {
    driver?.kill();
    if (dataRoot) rmSync(dataRoot, { recursive: true, force: true });
  },

  onComplete() {
    driver?.kill();
    if (dataRoot) rmSync(dataRoot, { recursive: true, force: true });
  },
};
