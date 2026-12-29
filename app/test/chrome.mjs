// Only a private pipe, an empty profile and a loopback form. No browser debugging port.
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { once } from 'node:events';

const [profile, path, version, url] = process.argv.slice(2);
assert.equal(process.platform, 'darwin');
assert.equal(profile, process.env.HOME + '/Library/Application Support/Google/Chrome');
assert.match(profile, /^\/(private\/)?tmp\/safe-[^/]+\//);
assert.equal(new URL(url).hostname, '127.0.0.1');
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
  '--headless=new', '--remote-debugging-pipe', '--enable-unsafe-extension-debugging',
  '--user-data-dir=' + profile, '--no-first-run', '--no-default-browser-check',
  '--disable-background-networking', '--disable-sync', '--use-mock-keychain', 'about:blank'
], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] });
const pending = new Map();
let serial = 0, buffer = '';
chrome.stdio[4].setEncoding('utf8').on('data', chunk => {
  const messages = (buffer + chunk).split('\0');
  buffer = messages.pop();
  for (const message of messages) {
    const data = JSON.parse(message);
    pending.get(data.id)?.(data);
  }
});
function send(method, params = {}, sessionId) {
  return new Promise((resolve, reject) => {
    const id = ++serial;
    const timeout = setTimeout(() => reject(Error('Timeout: ' + method)), 25000);
    pending.set(id, response => {
      clearTimeout(timeout);
      pending.delete(id);
      if (response.error) reject(Error(method + ': ' + response.error.message));
      else resolve(response.result);
    });
    chrome.stdio[3].write(JSON.stringify({ method, params, sessionId, id }) + '\0');
  });
}
async function until(label, f) {
  const end = Date.now() + 18000;
  while (Date.now() < end) {
    const value = await f();
    if (value) return value;
    await sleep(100);
  }
  throw Error('Timed out waiting for ' + label);
}
async function evaluate(session, expression) {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, session);
  if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description || 'Evaluation failed');
  return r.result.value;
}
const attach = async targetId => (await send('Target.attachToTarget', { targetId, flatten: true })).sessionId;
try {
  const { id } = await send('Extensions.loadUnpacked', { path });
  assert.equal(id, 'hddmibpmdhgncihjhnadmlcbkfadobni');
  const target = await until('extension worker', async () =>
    (await send('Target.getTargets')).targetInfos.find(t => t.type === 'service_worker' && t.url.startsWith('chrome-extension://' + id + '/')));
  const worker = await attach(target.targetId);
  const bg = code => evaluate(worker, code);
  await until('extension context', () => bg("typeof hello === 'function' && !!globalThis.chrome?.runtime?.id"));
  assert.equal(await bg('chrome.runtime.getManifest().version'), version);
  console.log('Chrome loaded bundled extension ' + version);
  assert.equal(await bg('hello().then(() => state)'), 'not_paired');
  console.log('Native bridge connected, awaiting consent');
  console.log('pair');
  assert.equal(await bg('pair().then(r => r.paired && state)'), 'locked');
  console.log('unlock');
  await until('unlocked notification', () => bg("state === 'unlocked'"));
  console.log('Pairing approved');
  const page = await attach((await send('Target.createTarget', { url: 'about:blank' })).targetId);
  await send('Page.navigate', { url }, page);
  await until('automatic fill', () => evaluate(page,
    "document.querySelector('#u')?.value === 'someone' && document.querySelector('#p')?.value === 'not a real one'"));
  console.log('Automatic fill verified');
  const match = "raw('match', { url:" + JSON.stringify(url) + " })";
  assert.equal(await bg(match + '.then(r => r.entries.length)'), 1);
  console.log('lock');
  await until('locked notification', () => bg("state === 'locked'"));
  assert.equal(await bg(match + ".then(r => r.state === 'locked' && r.entries.length === 0)"), true);
  await send('Page.reload', {}, page);
  await until('fresh login form', () => evaluate(page, "document.querySelector('#p')?.value === ''"));
  await sleep(900);
  assert.equal(await evaluate(page, "u.value === '' && p.value === ''"), true);
  console.log('Locked vault withheld credentials');
} finally {
  if (chrome.exitCode === null && !chrome.signalCode) {
    const closed = once(chrome, 'exit');
    chrome.kill();
    const force = setTimeout(() => chrome.kill('SIGKILL'), 4000);
    await closed;
    clearTimeout(force);
  }
}
