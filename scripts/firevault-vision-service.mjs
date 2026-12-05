import os from 'node:os';
import path from 'node:path';
import {mkdir, readFile, writeFile, rename} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {parseArgs} from './lib.mjs';
import {commandPath} from './command-utils.mjs';

const args = parseArgs(process.argv.slice(2));
const usage = `Usage: bun run firevault:vision-service -- [--install | --json | --help]
Plan or install a user-level, loopback-only Ollama service on macOS.
Does not download models, enable visual indexing or change cloud credentials.
Stop any manually launched Ollama listener before --install.`;
if (args.help || args.h || process.argv.includes('-h')) {
  console.log(usage);
} else {
  await main();
}
async function main() {
  if (process.platform !== 'darwin') throw new Error('This service installer requires macOS');
  const binary = commandPath('ollama');
  if (!binary) throw new Error('Install Ollama before configuring the local service');
  const label = 'com.jongan.firevault-vision';
  const directory = path.join(os.homedir(), 'Library', 'LaunchAgents');
  const logs = path.join(os.homedir(), 'Library', 'Logs', 'FireVault');
  const models = path.join(os.homedir(), 'Library', 'Caches', 'FireVaultModels');
  const file = path.join(directory, `${label}.plist`);
  const escape = (value) =>
    value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  const environment = {
    OLLAMA_HOST: '127.0.0.1:11434',
    OLLAMA_MODELS: models,
    OLLAMA_NO_CLOUD: 'true',
    OLLAMA_NUM_PARALLEL: '1',
    OLLAMA_MAX_LOADED_MODELS: '1',
    OLLAMA_MAX_TRANSFER_STREAMS: '1',
    OLLAMA_KEEP_ALIVE: '0',
  };
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>${label}</string>
<key>ProgramArguments</key><array><string>${escape(binary)}</string><string>serve</string></array>
<key>EnvironmentVariables</key><dict>${Object.entries(environment)
    .map(([key, value]) => `<key>${key}</key><string>${escape(value)}</string>`)
    .join('')}</dict>
<key>RunAtLoad</key><true/><key>KeepAlive</key><true/>
<key>ThrottleInterval</key><integer>30</integer>
<key>StandardOutPath</key><string>${escape(path.join(logs, 'vision.log'))}</string>
<key>StandardErrorPath</key><string>${escape(path.join(logs, 'vision-error.log'))}</string>
</dict></plist>\n`;
  const plan = {file, binary, models, environment, install: args.install === true};
  if (!args.install) {
    console.log(JSON.stringify(plan, null, 2));
    return;
  }
  const exec = promisify(execFile);
  const target = `gui/${process.getuid()}`;
  let registered = false;
  try {
    await exec('/bin/launchctl', ['print', `${target}/${label}`]);
    registered = true;
  } catch (error) {
    if (!Number.isInteger(error.code)) throw error;
  }
  if (registered)
    throw new Error('Vision service already registered; inspect it before replacing configuration');
  let listener = false;
  try {
    await fetch('http://127.0.0.1:11434/api/tags', {signal: AbortSignal.timeout(2000)});
    listener = true;
  } catch (error) {
    if (error.name !== 'TypeError') throw error;
  }
  if (listener)
    throw new Error('Ollama is already listening; stop the existing instance before installation');
  for (const dir of [directory, logs, models]) await mkdir(dir, {recursive: true});
  const previous = await readFile(file).catch((error) => {
    if (error.code === 'ENOENT') return null;
    throw error;
  });
  if (previous)
    await writeFile(`${file}.${Date.now()}.backup`, previous, {flag: 'wx', mode: 0o600});
  await writeFile(file + '.tmp', xml, {mode: 0o600});
  await exec('/usr/bin/plutil', ['-lint', file + '.tmp']);
  await rename(file + '.tmp', file);
  await exec('/bin/launchctl', ['bootstrap', target, file]);
  console.log(JSON.stringify({...plan, registered: true}));
}
