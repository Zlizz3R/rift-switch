#!/usr/bin/env node
// The stats job (.github/workflows/stats.yml): ranked solo and ARAM games from Riot's official API
// (match-v5 with timelines – the purchase order the League client doesn't hand out) counted per
// champion and position, published as builds.json.gz for every Rift Switch to read. The API key stays
// in the job (a GitHub secret); the file holds counts only – no names, no PUUIDs (the players met in
// ARAM games are asked for their next games, kept in memory during the run only).
//
//   RIOT_API_KEY=… node tools/stats/collect.js [--state state.json.gz] [--out out/]
//
// Env: PLATFORMS (euw1,kr,na1), PLAYERS per platform (300), MAX_MATCHES per run (3600),
// RATE requests per second at most (15), TIERS (CHALLENGER,GRANDMASTER,MASTER,DIAMOND,EMERALD),
// BUDGET_MIN minutes of collecting (45; the job is stopped after 60, the file must be out by then),
// ARAM_SHARE of the time and games for ARAM (0.3), KEEP_DAYS the games are counted (90: a patch goes
// when its newest game is older).
// The pace follows the key's own limits (X-App-Rate-Limit): a development or personal key allows
// 100 requests in 2 minutes – for each region on its own, as Riot counts them. So every host has its
// own pace here and the regions are read side by side. The pace is a sliding count of the requests'
// starts, not a fixed gap: a wait that ran late (the event loop is busy with the other regions'
// answers) is made up at once, so a window takes nearly all its requests (a fixed gap of 1.2 s left
// 15–17 % unused, Dec 2026). A 429 is not risked on purpose: its Retry-After costs more than it brings,
// and Riot may block a key that keeps running over its limits. At the end each host's line says how full its
// windows really were (X-App-Rate-Limit-Count), what the waits and the answers took and how many 429s came.
//
// A broken connection ("terminated", ECONNRESET …), a 429 or a 5xx is tried again up to 5 times with
// a growing wait (a 429 waits as long as Retry-After says). The tallies so far are written every few
// minutes (CHECKPOINT_MIN, 5) – always to a temporary file first, then renamed, so out/ never holds a
// half-written file. When a request fails for good the run keeps what it has, logs why (message,
// cause code, host, stack – never the key) and still ends with exit code 0 and "degraded=true" in
// $GITHUB_OUTPUT: the workflow then publishes and starts the next run anyway.
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { itemKinds, itemStyles, addGame, prune, stamp, spans } = require('./agg');

const KEY = process.env.RIOT_API_KEY;
const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const STATE = arg('--state', 'state.json.gz');
const OUT = arg('--out', 'out');
const PLATFORMS = (process.env.PLATFORMS || 'euw1,kr,na1').split(',').map(s => s.trim()).filter(Boolean);
const PLAYERS = +(process.env.PLAYERS || 300);
const MAX_MATCHES = +(process.env.MAX_MATCHES || 3600);
const RATE = +(process.env.RATE || 15);
const TIERS = (process.env.TIERS || 'CHALLENGER,GRANDMASTER,MASTER,DIAMOND,EMERALD').split(',');
const REGION = { euw1: 'europe', eun1: 'europe', tr1: 'europe', ru: 'europe', me1: 'europe', na1: 'americas', br1: 'americas', la1: 'americas', la2: 'americas', kr: 'asia', jp1: 'asia', oc1: 'sea', sg2: 'sea', tw2: 'sea', vn2: 'sea' };
const DAYS = 3;
const KEEP_DAYS = +(process.env.KEEP_DAYS || 90);
const BUDGET_MS = +(process.env.BUDGET_MIN || 45) * 60000;
const ARAM_SHARE = Math.max(0, Math.min(1, +(process.env.ARAM_SHARE || 0.3)));
const ARAM_QUEUE = 450;
// ARAM: Mayhem – read beside ARAM from the same players (Live's win rates in Mayhem)
const MAYHEM_QUEUE = 2400;
const T0 = Date.now();
const timeLeft = () => BUDGET_MS - (Date.now() - T0);

let sleep = ms => new Promise(r => setTimeout(r, ms));
let calls = 0;
// "20:1,100:120" -> [[20, 1], [100, 120]] (requests, seconds); null without a window
const windowsOf = h => { const w = String(h || '').split(',').map(x => x.split(':').map(Number)).filter(([n, s]) => n > 0 && s > 0); return w.length ? w : null; };
// what a personal or development key allows, until Riot's first answer says it
const KEY_WINDOWS = [[20, 1], [100, 120]];
// room for the way to Riot (it counts a request when it arrives): 0.25 s and 1 % of the window
const roomOf = secs => 250 + secs * 10;
// "1:1,45:120" and "20:1,100:120" -> the longest window's { count, limit, secs }, null without it
function fill(count, limit) {
  const read = h => String(h || '').split(',').map(x => x.split(':').map(Number)).filter(([n, s]) => n >= 0 && s > 0).sort((a, b) => b[1] - a[1])[0];
  const c = read(count), l = read(limit);
  return c && l && c[1] === l[1] ? { count: c[0], limit: l[0], secs: l[1] } : null;
}
// one host's pace and what is measured of it
const newLimiter = () => ({ last: 0, limits: KEY_WINDOWS, sent: [], calls: 0, waits: 0, planned: 0, waited: 0, free: 0, answer: 0, answered: 0, s429: 0, retries: 0, windows: [] });
const limiters = new Map();
const limiter = host => { if (!limiters.has(host)) limiters.set(host, newLimiter()); return limiters.get(host); };
// Riot's count goes up within a window and starts again with the next one: each window's highest is kept
function meter(l, f, now) {
  if (!f) return;
  const w = l.windows[l.windows.length - 1];
  if (w && f.count >= w.count) Object.assign(w, { count: f.count, limit: f.limit, at: now });
  else l.windows.push({ at: now, count: f.count, limit: f.limit, secs: f.secs });
}
// what a host's line in the log says
function meterLine(host, l) {
  // the first and the last window are cut off by the run's start and end
  const whole = l.windows.length > 2 ? l.windows.slice(1, -1) : l.windows;
  const top = whole.reduce((a, w) => (!a || w.count > a.count ? w : a), null);
  const avg = whole.reduce((a, w) => a + w.count, 0) / Math.max(1, whole.length);
  const ms = (sum, n) => Math.round(sum / Math.max(1, n));
  return `rate ${host}: ${l.calls} requests, ` + (top
    ? `${whole.length} windows of ${top.secs} s, ${avg.toFixed(1)} of ${top.limit} used on average, at most ${top.count} at ${new Date(top.at).toISOString().slice(11, 19)} UTC`
    : 'no count from Riot')
    + `; waited ${l.waits} times (${ms(l.planned, l.waits)} ms planned, ${ms(l.waited, l.waits)} ms real), answers ${ms(l.answer, l.answered)} ms, ${l.free} without a wait; ${l.s429} × 429, ${l.retries} retries`;
}
const RETRIES = 5;
const NET_CODES = new Set(['ECONNRESET', 'ETIMEDOUT', 'UND_ERR_SOCKET', 'ECONNREFUSED', 'EPIPE', 'EAI_AGAIN', 'ENOTFOUND',
  'UND_ERR_CONNECT_TIMEOUT', 'UND_ERR_HEADERS_TIMEOUT', 'UND_ERR_BODY_TIMEOUT', 'UND_ERR_CLOSED']);
// a connection that broke (also while the answer was still coming: undici's "terminated")
function isNetError(e) {
  if (!e) return false;
  if (e.name === 'TimeoutError' || e.name === 'AbortError') return true;
  if (/^(terminated|fetch failed|other side closed)/i.test(String(e.message || ''))) return true;
  const c = e.cause || {};
  return NET_CODES.has(e.code) || NET_CODES.has(c.code) || NET_CODES.has(c.name);
}
// the path without match ids or PUUIDs (the log of a public repository is public)
const maskPath = p => String(p || '').split('?')[0].replace(/by-puuid\/[^/]+/, 'by-puuid/…').replace(/matches\/[A-Za-z0-9]+_\d+/, 'matches/…');
// message, cause (code and host) and stack of an error – headers (the key) are never part of it
class FetchError extends Error {}
// one line: message and cause (a FetchError's message has the cause already)
function line(e, host) {
  const c = (e && e.cause) || {};
  const cause = e instanceof FetchError ? '' : [c.code || c.name, c.message && c.message !== (e && e.message) ? c.message : '', c.host || c.hostname || host].filter(Boolean).join(' ');
  return `${(e && e.message) || e}${cause ? ` (cause: ${cause})` : ''}`;
}
// the line and the stack of the first failure
function describe(e, host) {
  const stack = (e instanceof FetchError && e.cause instanceof Error && e.cause.stack) || (e && e.stack);
  return `${line(e, host)}${stack ? `\n${stack}` : ''}`;
}
const backoff = n => Math.min(60, 2 * 2 ** n) * 1000 + Math.floor(Math.random() * 500);
// GET as JSON; network errors, 429 and 5xx up to RETRIES times again. { ok, status, json };
// throws a FetchError when it fails for good
async function getJson(url, { headers = {}, before = async () => {}, onResponse = () => {}, timeoutMs = 30000 } = {}) {
  const u = new URL(url);
  const where = `${u.host}${maskPath(u.pathname)}`;
  for (let n = 0; ; n++) {
    let why;
    try {
      await before();
      const r = await fetch(url, { headers, signal: AbortSignal.timeout(timeoutMs) });
      onResponse(r);
      if (r.ok) return { ok: true, status: r.status, json: await r.json() };
      if (r.status !== 429 && r.status < 500) return { ok: false, status: r.status };
      if (n >= RETRIES) throw new FetchError(`HTTP ${r.status} from ${where} after ${RETRIES} retries`);
      const ra = +r.headers.get('retry-after');
      why = `HTTP ${r.status}`;
      const wait = r.status === 429 && ra > 0 ? ra * 1000 + 250 : backoff(n);
      console.warn(`retry ${n + 1}/${RETRIES} in ${(wait / 1000).toFixed(1)} s: ${where}: ${why}`);
      await sleep(wait);
      continue;
    } catch (e) {
      if (e instanceof FetchError) throw e;
      if (!isNetError(e)) throw Object.assign(new FetchError(`${where}: ${line(e, u.host)}`), { cause: e });
      if (n >= RETRIES) throw Object.assign(new FetchError(`${where} failed ${RETRIES + 1} times: ${line(e, u.host)}`), { cause: e });
      why = describe(e, u.host).split('\n')[0];
    }
    const wait = backoff(n);
    console.warn(`retry ${n + 1}/${RETRIES} in ${(wait / 1000).toFixed(1)} s: ${where}: ${why}`);
    await sleep(wait);
  }
}
// waits until one more request keeps every window of the key: at most n starts in any s seconds
// (plus room for the way), and at most RATE a second. Every try counts, retries too.
async function gate(l) {
  const before = Date.now();
  let wait = l.last ? l.last + 1000 / RATE - before : 0;
  for (const [n, secs] of l.limits) {
    const k = l.sent.length - n;
    if (k >= 0) wait = Math.max(wait, l.sent[k] + secs * 1000 + roomOf(secs) - before);
  }
  if (wait > 0) {
    await sleep(wait);
    l.waits++; l.planned += wait; l.waited += Date.now() - before;
  } else if (l.last) l.free++;
  l.last = Date.now();
  l.sent.push(l.last);
  const keep = Math.max(...l.limits.map(w => w[0]));
  if (l.sent.length > keep) l.sent.splice(0, l.sent.length - keep);
}
// one request at a time for each host (main reads a region from one place only)
async function riot(host, p) {
  const l = limiter(host);
  l.calls++;
  calls++;
  let tries = 0;
  const r = await getJson(`https://${host}.api.riotgames.com${p}`, {
    headers: { 'X-Riot-Token': KEY },
    before: () => gate(l),
    onResponse: res => {
      const limit = res.headers.get('x-app-rate-limit');
      // (an answer without the header – a 5xx – leaves the windows as they are)
      const w = windowsOf(limit);
      if (w) l.limits = w;
      meter(l, fill(res.headers.get('x-app-rate-limit-count'), limit), Date.now());
      if (res.status === 429) l.s429++;
      if (!tries++) { l.answer += Date.now() - l.last; l.answered++; } else l.retries++;
    },
  });
  if (r.ok) return r.json;
  if (r.status === 401 || r.status === 403) throw new FetchError(`Riot API refused the key (${r.status})`);
  return null;
}

const shuffle = a => { for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; } return a; };

async function players(pf) {
  const out = new Set();
  for (const t of TIERS) {
    if (['CHALLENGER', 'GRANDMASTER', 'MASTER'].includes(t)) {
      const l = await riot(pf, `/lol/league/v4/${t.toLowerCase()}leagues/by-queue/RANKED_SOLO_5x5`);
      for (const e of (l && l.entries) || []) if (e.puuid) out.add(e.puuid);
    } else {
      for (const d of ['I', 'II', 'III', 'IV']) {
        const l = await riot(pf, `/lol/league/v4/entries/RANKED_SOLO_5x5/${t}/${d}?page=1`);
        for (const e of l || []) if (e.puuid) out.add(e.puuid);
      }
    }
  }
  return shuffle([...out]).slice(0, PLAYERS);
}

// no file = the first run; a broken one stops the run (never publish empty tallies over the real ones)
function readState() {
  const s = fs.existsSync(STATE) ? JSON.parse(zlib.gunzipSync(fs.readFileSync(STATE)).toString()) : { seen: {}, tallies: {} };
  // patches from before the times were kept: counted as new (they were the newest three)
  s.times = s.times || {};
  for (const p of Object.keys(s.tallies)) if (s.times[p] == null) s.times[p] = Date.now();
  return s;
}

// write a file so that it is either the old one or the whole new one (temporary file, then rename)
function writeAtomic(file, data) {
  const tmp = `${file}.tmp`;
  fs.writeFileSync(tmp, data);
  fs.renameSync(tmp, file);
}
const CHECKPOINT_MS = +(process.env.CHECKPOINT_MIN || 5) * 60000;
let state = null;
let lastSave = Date.now();
let added = 0;
let aramAdded = 0;
// the app's files (one per span it can pick: 90 days, 30 days, the newest patch) and state.json.gz
// from the tallies so far
function save(at) {
  prune(state.tallies, { times: state.times, days: KEEP_DAYS, at: Date.now() });
  fs.mkdirSync(OUT, { recursive: true });
  const files = spans(state.tallies, state.times, Date.now());
  for (const [name, f] of Object.entries(files)) {
    const text = JSON.stringify({ ...f, at });
    // the app unpacks 256 MB at most (builds.rs fetch): time to slim the file (agg.js MU_MIN) well before
    if (text.length > 100e6) console.log(`::warning::${name} is ${Math.round(text.length / 1e6)} MB unpacked – the app stops at 256 MB`);
    writeAtomic(path.join(OUT, name), zlib.gzipSync(text));
  }
  const file = files['builds.json.gz'];
  writeAtomic(path.join(OUT, 'state.json.gz'), zlib.gzipSync(JSON.stringify(state)));
  lastSave = Date.now();
  return file;
}
const checkpoint = at => { if (Date.now() - lastSave >= CHECKPOINT_MS) { save(at); console.log(`checkpoint: ${added} ranked and ${aramAdded} ARAM games so far`); } };
function output(k, v) {
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `${k}=${v}\n`);
}

async function main() {
  if (!KEY) throw new Error('RIOT_API_KEY missing');
  state = readState();
  const now = Date.now();
  // match ids are remembered two weeks (a game is counted once)
  for (const [id, t] of Object.entries(state.seen)) if (now - t > 14 * 86400000) delete state.seen[id];
  const dd = async u => { const r = await getJson(u); if (!r.ok) throw new FetchError(`Data Dragon: HTTP ${r.status}`); return r.json; };
  const ver = (await dd('https://ddragon.leagueoflegends.com/api/versions.json'))[0];
  const itemJson = await dd(`https://ddragon.leagueoflegends.com/cdn/${ver}/data/en_US/item.json`);
  const kinds = itemKinds(itemJson);
  const styles = itemStyles(itemJson);
  const since = Math.floor((now - DAYS * 86400000) / 1000);
  const perPf = Math.ceil(MAX_MATCHES / PLATFORMS.length);
  const perRanked = Math.ceil(perPf * (1 - ARAM_SHARE));
  const perAram = perPf - perRanked;
  // one game: match and timeline into the tallies; false when it isn't of the queue
  const take = async (region, id, queue) => {
    const m = await riot(region, `/lol/match/v5/matches/${id}`);
    if (!m || !m.info || m.info.queueId !== queue) { state.seen[id] = now; return null; }
    const tl = await riot(region, `/lol/match/v5/matches/${id}/timeline`);
    state.seen[id] = now;
    const ok = tl && addGame(state.tallies, m, tl, kinds, styles);
    if (ok) stamp(state.times, m);
    checkpoint(now);
    return ok ? m : null;
  };
  const pfs = PLATFORMS.filter(pf => REGION[pf] || console.warn('unknown platform', pf));
  // the regions side by side (each has limits of its own), the platforms of one region one after the
  // other with a share of the time each; games are read right after each player's list
  const regions = new Map();
  for (const pf of pfs) regions.set(REGION[pf], [...(regions.get(REGION[pf]) || []), pf]);
  const readPlatform = async (pf, share) => {
    const region = REGION[pf];
    const slot = timeLeft() / share;
    const rankedUntil = Date.now() + slot * (1 - ARAM_SHARE);
    const until = Date.now() + slot;
    const pool = await players(pf);
    let n = 0;
    for (const puuid of pool) {
      if (n >= perRanked || Date.now() > rankedUntil) break;
      const list = await riot(region, `/lol/match/v5/matches/by-puuid/${puuid}/ids?queue=420&type=ranked&startTime=${since}&count=20`);
      for (const id of list || []) {
        if (state.seen[id] || n >= perRanked || Date.now() > rankedUntil) continue;
        if (await take(region, id, 420)) { n++; added++; }
      }
    }
    // ARAM: the same players' ARAM games, then the players met there first (they play ARAM)
    let a = 0;
    const queue = [...pool];
    const asked = new Set();
    while (queue.length && a < perAram && Date.now() < until) {
      const puuid = queue.shift();
      if (asked.has(puuid)) continue;
      asked.add(puuid);
      for (const q of [ARAM_QUEUE, MAYHEM_QUEUE]) {
        if (a >= perAram || Date.now() > until) break;
        const list = await riot(region, `/lol/match/v5/matches/by-puuid/${puuid}/ids?queue=${q}&startTime=${since}&count=10`);
        for (const id of list || []) {
          if (state.seen[id] || a >= perAram || Date.now() > until) continue;
          const m = await take(region, id, q);
          if (!m) continue;
          a++; aramAdded++;
          for (const p of m.info.participants || []) if (p.puuid && !asked.has(p.puuid) && queue.length < 3000) queue.unshift(p.puuid);
        }
      }
    }
    console.log(`${pf}: ${n} ranked games, ${a} ARAM games`);
  };
  // a region that fails for good doesn't stop the others; the run is "degraded" afterwards
  const done = await Promise.allSettled([...regions.values()].map(async list => {
    for (const [i, pf] of list.entries()) await readPlatform(pf, list.length - i);
  }));
  const failed = done.find(x => x.status === 'rejected');
  if (failed) throw failed.reason;
  const file = save(now);
  output('degraded', 'false');
  console.log(`added ${added} ranked and ${aramAdded} ARAM games, ${calls} requests; file: ${file.n.toFixed(0)} ranked games, patches ${file.patches.join(', ')}, ${Object.keys(file.champs).length} champions`);
}

const logRates = () => { for (const [host, l] of limiters) console.log(meterLine(host, l)); };
// a request that failed for good: keep what the run has and end normally, marked "degraded"
async function run() {
  try {
    await main();
    logRates();
  } catch (e) {
    logRates();
    console.error(`::error::stats run degraded: ${describe(e)}`);
    output('degraded', 'true');
    if (!state) process.exit(1);
    try {
      const file = save(Date.now());
      console.log(`kept ${added} ranked and ${aramAdded} ARAM games of this run; file: ${file.n.toFixed(0)} ranked games`);
    } catch (e2) {
      console.error(`could not save the tallies: ${describe(e2)}`);
      process.exit(1);
    }
  }
}

if (require.main === module) run();
module.exports = { fill, meter, meterLine, newLimiter, riot, getJson, isNetError, describe, line, maskPath, writeAtomic, _setSleep: f => { sleep = f; } };
