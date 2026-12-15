// tools/release.js: setting the version touches only the package's own version line.
const test = require('node:test');
const assert = require('node:assert/strict');
const { setVersion, getVersion, validVersion, repoOf, releaseState } = require('../tools/release.js');

test('release: the version is set in tauri.conf.json, package.json and Cargo.toml only where it belongs', () => {
  const conf = '{\n  "productName": "Rift Switch",\n  "version": "1.3.1",\n  "x": { "version": "9" }\n}';
  assert.equal(getVersion('conf', setVersion('conf', conf, '1.3.2')), '1.3.2');
  assert.match(setVersion('conf', conf, '1.3.2'), /"x": \{ "version": "9" \}/);
  const cargo = '[package]\nname = "rift-switch"\nversion = "1.3.1"\n\n[dependencies]\nserde = { version = "1" }\ntokio = "1"\n';
  const out = setVersion('cargo', cargo, '1.3.2');
  assert.equal(getVersion('cargo', out), '1.3.2');
  assert.match(out, /serde = \{ version = "1" \}/);
  assert.ok(validVersion('1.3.2') && !validVersion('1.3') && !validVersion('v1.3.2'));
});

test('release: done only when GitHub shows it as the latest release, with its installer', () => {
  assert.equal(repoOf('https://github.com/Zlizz3R/rift-switch.git'), 'Zlizz3R/rift-switch');
  assert.equal(repoOf('git@github.com:Zlizz3R/rift-switch.git'), 'Zlizz3R/rift-switch');
  assert.equal(repoOf('https://example.com/x/y'), null);
  const run = (name, status, conclusion = null) => ({ name, status, conclusion, html_url: 'https://x/' + name });
  const rel = { draft: false, html_url: 'https://r', assets: [{ name: 'Rift Switch_1.3.7_x64-setup.exe' }] };
  // building: waiting, with the run's state
  assert.deepEqual(releaseState('1.3.7', null, 'v1.3.6', [run('Release', 'in_progress')]), { state: 'waiting', why: 'the release workflow is in progress', url: 'https://x/Release' });
  assert.equal(releaseState('1.3.7', null, 'v1.3.6', []).state, 'waiting');
  // a draft, or no installer yet, or another one still "latest": not done
  assert.equal(releaseState('1.3.7', { ...rel, draft: true }, 'v1.3.6', []).state, 'waiting');
  assert.equal(releaseState('1.3.7', { ...rel, assets: [] }, 'v1.3.7', []).state, 'waiting');
  assert.match(releaseState('1.3.7', rel, 'v1.3.6', []).why, /Latest release" still shows v1.3.6/);
  assert.deepEqual(releaseState('1.3.7', rel, 'v1.3.7', [run('Release', 'completed', 'success')]), { state: 'done', url: 'https://r' });
  // a failed run: said at once, with its link
  assert.deepEqual(releaseState('1.3.7', null, 'v1.3.6', [run('Release', 'completed', 'failure')]), { state: 'failed', why: '"Release" ended with failure', url: 'https://x/Release' });
  // the tag pushed again after a failure at GitHub: the new run (listed first) counts, not the old one
  assert.equal(releaseState('1.3.7', null, 'v1.3.6', [run('Release', 'in_progress'), run('Release', 'completed', 'failure')]).state, 'waiting');
});
