// The stats job's state on disk – its files are the assets of the release "stats-data":
//   state.json.gz           the game ids seen (two weeks) and each patch's newest game (times): small
//   tally-<patch>.json.gz   one patch's counts, one file per patch
// A run loads a patch only when it counts games into it and writes back only the patches it changed;
// the app's files are made from all patches, one patch at a time (agg.js spansOf), so the memory is
// one patch, not the sum of them (the whole state at once ran out of the default heap on 2026-12-18).
// An old state.json.gz carries the counts inside (`tallies`): they are split into the patches' files
// on the first save. A patch whose file is missing stops the run before anything is written: its
// counts would be lost, and the state lists the patch.
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const agg = require('./agg');

const DAY_MS = 86400000;
const tallyName = patch => `tally-${patch}.json.gz`;

// write a file so that it is either the old one or the whole new one (temporary file, then rename)
function writeAtomic(file, data) {
  const tmp = `${file}.tmp`;
  fs.writeFileSync(tmp, data);
  fs.renameSync(tmp, file);
}
const readGz = file => JSON.parse(zlib.gunzipSync(fs.readFileSync(file)).toString());

// the state: { seen, times, tallies (the patches loaded), dirty (changed: written on a save),
// removed (dropped by a save: their files go), shardsDir }
function openState(stateFile, shardsDir) {
  const old = fs.existsSync(stateFile) ? readGz(stateFile) : null;
  if (old && old.tallies) {
    // the old format: each patch's counts go to their own file at once and leave the memory – the whole
    // state held at once ran out of the default heap (2026-12-18). Every patch is dirty: all are written.
    const times = old.times || {};
    const patches = Object.keys(old.tallies);
    fs.mkdirSync(shardsDir, { recursive: true });
    for (const p of patches) {
      if (times[p] == null) times[p] = Date.now();
      writeAtomic(path.join(shardsDir, tallyName(p)), zlib.gzipSync(JSON.stringify(old.tallies[p])));
      delete old.tallies[p];
    }
    return { seen: old.seen || {}, times, tallies: {}, dirty: new Set(patches), removed: new Set(), shardsDir };
  }
  const times = (old && old.times) || {};
  const gone = Object.keys(times).filter(p => !fs.existsSync(path.join(shardsDir, tallyName(p))));
  if (gone.length) {
    throw new Error(`The counts of ${gone.join(', ')} are missing (${gone.map(tallyName).join(', ')}) – nothing is published, the others stay.`);
  }
  return { seen: (old && old.seen) || {}, times, tallies: {}, dirty: new Set(), removed: new Set(), shardsDir };
}

// a patch's counts into memory (a patch that is new to the state has none yet)
function loadPatch(st, patch) {
  if (!(patch in st.tallies) && st.times[patch] != null) {
    st.tallies[patch] = readGz(path.join(st.shardsDir, tallyName(patch)));
  }
  return st.tallies[patch];
}

// the patch has changed in this run: its file is written on the next save
const markDirty = (st, patch) => st.dirty.add(patch);

// The app's files, the state, the changed patches and the list of removed ones go to outDir. The
// workflow uploads them in that order: the state first (a game counted is then never counted again),
// the patches after it, the app's files last. changed.txt and removed.txt name the files.
// Returns the 90-day file (for the log).
function save(st, outDir, { now = Date.now(), at = now, keepDays = 90, log = console.log } = {}) {
  for (const p of agg.expiredPatches(st.times, keepDays, now)) {
    delete st.tallies[p];
    delete st.times[p];
    st.dirty.delete(p);
    st.removed.add(p);
  }
  fs.mkdirSync(outDir, { recursive: true });
  const names = Object.keys(st.times);
  const load = p => (p in st.tallies ? st.tallies[p] : readGz(path.join(st.shardsDir, tallyName(p))));
  const files = agg.spansOf(names, load, st.times, now);
  for (const [name, f] of Object.entries(files)) {
    const text = JSON.stringify({ ...f, at });
    // the app unpacks 256 MB at most (builds.rs fetch): time to slim the file (agg.js MU_MIN) well before
    if (text.length > 100e6) log(`::warning::${name} is ${Math.round(text.length / 1e6)} MB unpacked – the app stops at 256 MB`);
    writeAtomic(path.join(outDir, name), zlib.gzipSync(text));
  }
  writeAtomic(path.join(outDir, 'state.json.gz'), zlib.gzipSync(JSON.stringify({ seen: st.seen, times: st.times })));
  // the changed patches: from memory when loaded, else their file as it is (an old state's are written to
  // the shards folder when it is opened, so they are there)
  const changed = [...st.dirty].filter(p => st.times[p] != null);
  for (const p of changed) {
    if (p in st.tallies) writeAtomic(path.join(outDir, tallyName(p)), zlib.gzipSync(JSON.stringify(st.tallies[p])));
    else fs.copyFileSync(path.join(st.shardsDir, tallyName(p)), path.join(outDir, tallyName(p)));
  }
  fs.writeFileSync(path.join(outDir, 'changed.txt'), changed.map(tallyName).map(f => `${f}\n`).join(''));
  fs.writeFileSync(path.join(outDir, 'removed.txt'), [...st.removed].map(tallyName).map(f => `${f}\n`).join(''));
  return files['builds.json.gz'];
}

module.exports = { openState, loadPatch, markDirty, save, writeAtomic, tallyName };
