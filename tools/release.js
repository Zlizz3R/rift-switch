// Makes a release the way GitHub Actions will accept it – every check the release workflow runs,
// here first, so a tag never fails there again ("tag not on main", `cargo fmt`):
//
//   node tools/release.js 1.3.2          set the version, check everything, commit, tag (no push)
//   node tools/release.js 1.3.2 --push   … and push main and the tag, then wait until the release is
//                                        under "Releases" on GitHub as the latest one, with its installer
//   node tools/release.js 1.3.2 --wait   only the waiting, for a tag pushed already
//
// A release is done only when GitHub's Releases tab shows it as the newest version: pushing the tag
// starts the workflow (build about 25 minutes, without a cache, then "publish" creates the release), and this tool
// waits for exactly that – or says which run failed, with its link.
//
// Steps: on main with nothing uncommitted · an entry for the version in ui/changelog.js · the version
// set in tauri.conf.json, Cargo.toml and package.json · cargo fmt --check · cargo clippy -D warnings ·
// npm test (window tests + cargo test) · commit "Version x.y.z" · tag vx.y.z on that commit · the local
// build (npm run dist) of that version, so "Rift Switch.cmd" starts it too (maintainer 2026-12-16: the
// local copy still said 1.4.8 after 1.4.9 was out) – a running Rift Switch is not closed: its exe is
// renamed to rift-switch.old.exe first, as the guide says.
const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

const ROOT = path.join(__dirname, '..');
const FILES = {
  conf: 'src-tauri/tauri.conf.json',
  cargo: 'src-tauri/Cargo.toml',
  pkg: 'package.json',
};

// the text of each file with the version set (only the package's own version line)
function setVersion(name, text, v) {
  if (name === 'cargo') return text.replace(/^(\[package\][\s\S]*?^version\s*=\s*")[^"]*(")/m, `$1${v}$2`);
  return text.replace(/^(\s*"version"\s*:\s*")[^"]*(")/m, `$1${v}$2`);
}
function getVersion(name, text) {
  const m = name === 'cargo' ? text.match(/^\[package\][\s\S]*?^version\s*=\s*"([^"]*)"/m) : text.match(/^\s*"version"\s*:\s*"([^"]*)"/m);
  return m ? m[1] : null;
}
const validVersion = v => /^\d+\.\d+\.\d+$/.test(v);

// The local build of the new version (npm run dist). Windows locks a running exe but lets it be
// renamed: an old rift-switch.old.exe goes (or, still running, is moved aside), the current exe takes its
// name. A failing build only warns – the release itself is in order.
function buildLocal(v) {
  step(`Local build of ${v} (npm run dist)`);
  const dir = path.join(ROOT, 'src-tauri', 'target', 'release');
  const exe = path.join(dir, 'rift-switch.exe');
  const old = path.join(dir, 'rift-switch.old.exe');
  try {
    if (fs.existsSync(exe)) {
      if (fs.existsSync(old)) {
        try { fs.unlinkSync(old); } catch { fs.renameSync(old, path.join(dir, `rift-switch.old-${Date.now()}.exe`)); }
      }
      fs.renameSync(exe, old);
    }
    sh('npm run dist');
    console.log(`\n✔ src-tauri\\target\\release\\rift-switch.exe is ${v} – "Rift Switch.cmd" starts it.`);
  } catch (e) {
    console.warn(`\n⚠ The local build failed (${e.message.split('\n')[0]}) – run "npm run dist" yourself.`);
  }
}

const sh = (cmd, opt = {}) => execSync(cmd, { cwd: ROOT, stdio: opt.quiet ? 'pipe' : 'inherit', encoding: 'utf8', ...opt });
const step = s => console.log(`\n▶ ${s}`);

// ---------- waiting for the release on GitHub ----------
// "owner/repo" from the origin's address (https or ssh)
function repoOf(url) {
  const m = /github\.com[:/]([^/]+)\/([^/]+?)(?:\.git)?\/?$/.exec(String(url || '').trim());
  return m ? `${m[1]}/${m[2]}` : null;
}
// where the release of v stands: release = GitHub's release of the tag (null: none yet), latest = the
// tag of "Latest release", runs = the workflow runs of the tag →
// { state: 'done' | 'failed' | 'waiting', why, url }
function releaseState(v, release, latest, runs) {
  const tag = 'v' + v;
  // a tag pushed again (a run failed at GitHub): only the newest run of each workflow counts – GitHub
  // lists the newest first
  runs = (runs || []).filter((r, i, all) => all.findIndex(x => x.name === r.name) === i);
  const bad = (runs || []).find(r => r.status === 'completed' && r.conclusion && r.conclusion !== 'success');
  if (bad) return { state: 'failed', why: `"${bad.name}" ended with ${bad.conclusion}`, url: bad.html_url };
  if (release && !release.draft) {
    const exe = (release.assets || []).some(a => /-setup\.exe$/.test(a.name));
    if (!exe) return { state: 'waiting', why: 'release there, the installer not yet' };
    if (latest !== tag) return { state: 'waiting', why: `"Latest release" still shows ${latest || 'nothing'}` };
    return { state: 'done', url: release.html_url };
  }
  const run = (runs || []).find(r => r.name === 'Release');
  return { state: 'waiting', why: run ? `the release workflow is ${run.status.replace('_', ' ')}` : 'the release workflow has not started yet', url: run && run.html_url };
}
// (every 90 s: GitHub allows 60 questions an hour without signing in, three per look)
async function waitForRelease(v, { minutes = 60, every = 90 } = {}) {
  const repo = repoOf(sh('git remote get-url origin', { quiet: true }));
  if (!repo) fail('origin is not a GitHub repository – look at the Releases tab yourself.');
  const api = async p => {
    const r = await fetch(`https://api.github.com/repos/${repo}${p}`, { headers: { 'User-Agent': 'rift-switch-release-tool', Accept: 'application/vnd.github+json' } });
    return r.status === 404 ? null : r.ok ? r.json() : Promise.reject(new Error(`GitHub answered ${r.status}`));
  };
  step(`Waiting for the release on https://github.com/${repo}/releases (up to ${minutes} min)`);
  const until = Date.now() + minutes * 60000;
  let last = '';
  for (;;) {
    let s;
    try {
      const [release, latest, runs] = await Promise.all([api(`/releases/tags/v${v}`), api('/releases/latest'), api(`/actions/runs?branch=v${v}&per_page=10`)]);
      s = releaseState(v, release, latest && latest.tag_name, runs && runs.workflow_runs);
    } catch (e) { s = { state: 'waiting', why: e.message }; }
    if (s.state === 'done') { console.log(`\n✔ v${v} is the latest release on GitHub: ${s.url}`); return; }
    if (s.state === 'failed') fail(`The release of v${v} failed: ${s.why} – ${s.url}`);
    if (s.why !== last) { console.log(`  … ${s.why}${s.url ? ' – ' + s.url : ''}`); last = s.why; }
    if (Date.now() > until) fail(`v${v} is not under Releases after ${minutes} minutes (${s.why}). Look at https://github.com/${repo}/actions`);
    await new Promise(r => setTimeout(r, every * 1000));
  }
}

async function main() {
  const args = process.argv.slice(2);
  const v = String(args.find(a => !a.startsWith('--')) || '').replace(/^v/, '');
  const push = args.includes('--push');
  if (!validVersion(v)) fail('Usage: node tools/release.js 1.2.3 [--push | --wait]');
  if (args.includes('--wait')) return waitForRelease(v);

  step('Branch and working tree');
  const branch = sh('git rev-parse --abbrev-ref HEAD', { quiet: true }).trim();
  if (branch !== 'main') fail(`On "${branch}" – releases come from main only.`);
  if (sh('git status --porcelain', { quiet: true }).trim()) fail('Uncommitted changes – commit them first.');
  if (sh(`git tag -l v${v}`, { quiet: true }).trim()) fail(`Tag v${v} exists already.`);
  try { sh('git fetch origin main --quiet', { quiet: true }); } catch { fail('Could not reach origin.'); }
  try { sh('git merge-base --is-ancestor origin/main HEAD', { quiet: true }); } catch { fail('origin/main has commits this main lacks – pull first.'); }

  step('Changelog');
  delete require.cache[require.resolve('../ui/changelog.js')];
  const { CHANGELOG } = require('../ui/changelog.js');
  const e = CHANGELOG.find(x => x.v === v);
  if (!e || !(e.en || []).length || !(e.de || []).length) fail(`ui/changelog.js has no entry (en + de) for ${v}.`);
  if (CHANGELOG[0].v !== v) fail(`The entry for ${v} must be the first one in ui/changelog.js.`);

  // the checks first – they don't need the new version; a failing one leaves nothing changed
  step('cargo fmt --check');
  sh('cargo fmt --check', { cwd: path.join(ROOT, 'src-tauri') });
  step('cargo clippy');
  sh('cargo clippy --all-targets -- -D warnings', { cwd: path.join(ROOT, 'src-tauri') });
  step('npm test');
  sh('npm test');

  // then the version, committed and tagged – if anything goes wrong here, the files go back
  const touched = [...Object.values(FILES), 'src-tauri/Cargo.lock'];
  try {
    step(`Version ${v}`);
    for (const [name, file] of Object.entries(FILES)) {
      const p = path.join(ROOT, file);
      const before = fs.readFileSync(p, 'utf8');
      const after = setVersion(name, before, v);
      if (getVersion(name, after) !== v) throw new Error(`Could not set the version in ${file}.`);
      if (after !== before) fs.writeFileSync(p, after);
    }
    // Cargo.lock takes the new version of the app itself (nothing else changes)
    sh('cargo update --workspace --offline', { cwd: path.join(ROOT, 'src-tauri') });
    step('Commit and tag');
    if (sh('git status --porcelain', { quiet: true }).trim()) {
      sh(`git add ${touched.join(' ')}`);
      sh(`git commit -m "Version ${v}"`);
    }
    sh(`git tag v${v}`);
  } catch (e) {
    // nothing committed yet: the files as they were; committed: the commit stays, no tag
    try { sh(`git checkout -- ${touched.join(' ')}`, { quiet: true }); } catch { /* nothing to undo */ }
    fail(`${e.message.split('\n')[0]} – the version files are as before.`);
  }
  buildLocal(v);
  if (push) {
    step('Push');
    try {
      sh('git push origin main');
      sh(`git push origin v${v}`);
    } catch {
      fail(`Push failed. The commit and tag v${v} are here – push them when it works again:  git push origin main; git push origin v${v}`);
    }
    console.log(`\n✔ v${v} pushed – GitHub Actions builds and publishes the release.`);
    await waitForRelease(v);
  } else {
    console.log(`\n✔ v${v} tagged. Publish with:  git push origin main; git push origin v${v}`);
  }
}
function fail(msg) {
  console.error(`\n✖ ${msg}`);
  process.exit(1);
}

if (require.main === module) {
  main().catch(e => fail(e.message.split('\n')[0]));
}
module.exports = { setVersion, getVersion, validVersion, repoOf, releaseState };
