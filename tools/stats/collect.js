#!/usr/bin/env node
// The stats job (.github/workflows/stats.yml): ranked solo games from Riot's official API (match-v5
// with timelines – the purchase order the League client doesn't hand out) counted per champion and
// position, published as builds.json.gz for every Rift Switch to read. The API key stays in the job
// (a GitHub secret); the file holds counts only – no names, no PUUIDs.
//
//   RIOT_API_KEY=… node tools/stats/collect.js [--state state.json.gz] [--out out/]
//
// Env: PLATFORMS (euw1,kr,na1), PLAYERS per platform (300), MAX_MATCHES per run (2500),
// RATE requests per second at most (15), TIERS (CHALLENGER,GRANDMASTER,MASTER,DIAMOND,EMERALD),
// BUDGET_MIN minutes of collecting (45; the job is stopped after 60, the file must be out by then).
// The pace follows the key's own limits (X-App-Rate-Limit): a development or personal key allows
// 100 requests in 2 minutes, so one run counts some hundred games; a production key many more.
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { itemKinds, addGame, finish, prune } = require('./agg');

const KEY = process.env.RIOT_API_KEY;
const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const STATE = arg('--state', 'state.json.gz');
const OUT = arg('--out', 'out');
const PLATFORMS = (process.env.PLATFORMS || 'euw1,kr,na1').split(',').map(s => s.trim()).filter(Boolean);
const PLAYERS = +(process.env.PLAYERS || 300);
const MAX_MATCHES = +(process.env.MAX_MATCHES || 2500);
const RATE = +(process.env.RATE || 15);
const TIERS = (process.env.TIERS || 'CHALLENGER,GRANDMASTER,MASTER,DIAMOND,EMERALD').split(',');
const REGION = { euw1: 'europe', eun1: 'europe', tr1: 'europe', ru: 'europe', me1: 'europe', na1: 'americas', br1: 'americas', la1: 'americas', la2: 'americas', kr: 'asia', jp1: 'asia', oc1: 'sea', sg2: 'sea', tw2: 'sea', vn2: 'sea' };
const DAYS = 3;
const BUDGET_MS = +(process.env.BUDGET_MIN || 45) * 60000;
const T0 = Date.now();
const timeLeft = () => BUDGET_MS - (Date.now() - T0);

const sleep = ms => new Promise(r => setTimeout(r, ms));
let last = 0;
let calls = 0;
let gap = 1000 / RATE;
// "20:1,100:120" -> the gap between two requests that keeps every window
const gapOf = h => Math.max(0, ...String(h || '').split(',').map(x => { const [n, s] = x.split(':').map(Number); return n > 0 && s > 0 ? s * 1000 / n : 0; }));
// at most RATE requests a second and never faster than the key allows; a 429 waits as long as Riot says
async function riot(host, p, tries = 4) {
  const wait = last + gap - Date.now();
  if (wait > 0) await sleep(wait);
  last = Date.now();
  calls++;
  const r = await fetch(`https://${host}.api.riotgames.com${p}`, { headers: { 'X-Riot-Token': KEY } }).catch(() => null);
  if (r) gap = Math.max(1000 / RATE, gapOf(r.headers.get('x-app-rate-limit')) * 1.05);
  if (r && r.ok) return r.json();
  if (tries > 0 && (!r || r.status === 429 || r.status >= 500)) {
    const ra = r && +r.headers.get('retry-after');
    await sleep((ra > 0 ? ra : 5) * 1000);
    return riot(host, p, tries - 1);
  }
  if (r && (r.status === 401 || r.status === 403)) throw new Error(`Riot API refused the key (${r.status})`);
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

function readState() {
  try { return JSON.parse(zlib.gunzipSync(fs.readFileSync(STATE)).toString()); } catch { return { seen: {}, tallies: {} }; }
}

async function main() {
  if (!KEY) throw new Error('RIOT_API_KEY missing');
  const state = readState();
  const now = Date.now();
  // match ids are remembered two weeks (a game is counted once)
  for (const [id, t] of Object.entries(state.seen)) if (now - t > 14 * 86400000) delete state.seen[id];
  const ver = (await (await fetch('https://ddragon.leagueoflegends.com/api/versions.json')).json())[0];
  const kinds = itemKinds(await (await fetch(`https://ddragon.leagueoflegends.com/cdn/${ver}/data/en_US/item.json`)).json());
  const since = Math.floor((now - DAYS * 86400000) / 1000);
  let added = 0;
  const perPf = Math.ceil(MAX_MATCHES / PLATFORMS.length);
  const pfs = PLATFORMS.filter(pf => REGION[pf] || console.warn('unknown platform', pf));
  // every platform gets its share of the time; games are read right after each player's list
  for (const [i, pf] of pfs.entries()) {
    const region = REGION[pf];
    const until = Date.now() + timeLeft() / (pfs.length - i);
    let n = 0;
    for (const puuid of await players(pf)) {
      if (n >= perPf || Date.now() > until) break;
      const list = await riot(region, `/lol/match/v5/matches/by-puuid/${puuid}/ids?queue=420&type=ranked&startTime=${since}&count=20`);
      for (const id of list || []) {
        if (state.seen[id] || n >= perPf || Date.now() > until) continue;
        const m = await riot(region, `/lol/match/v5/matches/${id}`);
        if (!m || !m.info || m.info.queueId !== 420) { state.seen[id] = now; continue; }
        const tl = await riot(region, `/lol/match/v5/matches/${id}/timeline`);
        state.seen[id] = now;
        if (!tl) continue;
        if (addGame(state.tallies, m, tl, kinds)) { n++; added++; }
      }
    }
    console.log(`${pf}: ${n} games`);
  }
  prune(state.tallies, 3);
  fs.mkdirSync(OUT, { recursive: true });
  const file = finish(state.tallies, { keep: 2, at: now });
  fs.writeFileSync(path.join(OUT, 'builds.json.gz'), zlib.gzipSync(JSON.stringify(file)));
  fs.writeFileSync(path.join(OUT, 'state.json.gz'), zlib.gzipSync(JSON.stringify(state)));
  console.log(`added ${added} games, ${calls} requests; file: ${file.n.toFixed(0)} games, patches ${file.patches.join(', ')}, ${Object.keys(file.champs).length} champions`);
}

main().catch(e => { console.error(e.message); process.exit(1); });
