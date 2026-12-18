// The Stream page (its nav button right after Tools): the game live to up to three friends, straight from this PC –
// and watching a friend's. Two cards: streaming (start, the room code, copied; who watches, remove one; end) and
// watching (a code, then its own window, watch.html). The game's sound is a switch on the first card (setting
// streamSound). A dot on the nav button while the room is open. The background part: src-tauri/src/stream.rs (calls 'stream-…', 'watch').
let sts = { data: null, busy: false, timer: 0 };

async function loadSt() {
  const r = await api.streamState();
  if (r) sts.data = r;
  renderSt();
  // while streaming and on the page: the viewers' numbers every two seconds
  clearTimeout(sts.timer);
  if (sts.data && sts.data.on && view === 'stream') sts.timer = setTimeout(loadSt, 2000);
}

function stLine(d) {
  if (d.failed) return `<div class="gs-status"><i></i>${esc(t('st.failed'))}</div>`;
  if (!d.open) return `<div class="gs-status loading"><i></i>${esc(t('st.opening'))}</div>`;
  if (d.captureError) return `<div class="gs-status"><i></i>${esc(t('st.captureFail'))}</div>`;
  if (d.live) return `<div class="gs-status ok"><i></i>${esc(t('st.live', { codec: d.codec, size: d.size || '', mbps: d.mbps }))}</div>`;
  return `<div class="gs-status loading"><i></i>${esc(t('st.waiting'))}</div>`;
}

function stViewer(v, i) {
  const what = !v.live ? t('st.connecting') : v.hidden ? t('st.hidden')
    : [v.secs != null ? fmtSince(v.secs) : '', v.rtt != null ? v.rtt + ' ms' : '', v.loss ? v.loss + ' %' : ''].filter(Boolean).join(' · ');
  return `<div class="st-viewer${v.hidden ? ' hidden' : ''}"><b>${esc(t('st.viewer', { n: i + 1 }))}</b><span>${esc(what)}</span>
    <button class="btn small" data-st="kick" data-stid="${+v.id}">${esc(t('st.kick'))}</button></div>`;
}
const fmtSince = s => (s < 60 ? s + ' s' : Math.floor(s / 60) + ' min');

function renderSt() {
  const box = $('stBox');
  if (!box) return;
  const d = sts.data || { on: false };
  $('streamDot').hidden = !d.on;
  const head = `<div class="gs-head"><h2>${esc(t('st.title'))}</h2><p class="fine">${esc(t('st.intro'))}</p></div>`;
  // the game's sound: before and while streaming, a running stream follows at once (stream.rs set_sound)
  const sound = `<label class="toggle st-sound"><input type="checkbox" id="stSound"${S.settings.streamSound !== false ? ' checked' : ''}><span class="sw"></span>
    <span><b>${esc(t('st.sound'))}</b><small>${esc(t(d.soundError ? 'st.soundFail' : 'st.soundT'))}</small></span></label>`;
  const host = d.on ? `${stLine(d)}
    <div class="gs-main">
      <div class="st-code"><span class="fine">${esc(t('st.code'))}</span><b>${esc(d.code)}</b>
        <button class="btn small" data-st="copy">${esc(t('st.copy'))}</button></div>
      ${d.direct === false ? `<p class="fine">${esc(t('st.noDirect'))}</p>` : ''}
      ${sound}
      <div class="gs-h"><h3>${esc(t('st.viewers'))}${d.viewers && d.viewers.length ? ` <small>${d.viewers.length}/3</small>` : ''}</h3></div>
      ${d.viewers && d.viewers.length ? d.viewers.map(stViewer).join('') : `<p class="fine">${esc(t('st.none'))}</p>`}
      <div class="gs-row"><button class="btn" data-st="stop">${esc(t('st.stop'))}</button></div>
    </div>`
    : `<div class="gs-main">
      ${sound}
      <div class="gs-row"><button class="btn gold" data-st="start">${esc(t('st.start'))}</button></div>
      <p class="gs-safe">${esc(t('st.note'))}</p>
    </div>`;
  box.innerHTML = head + host;
}

async function stDo(act, b) {
  const d = sts.data || {};
  if (act === 'copy') {
    const ok = await copyText(d.code || '');
    return toast(ok ? t('st.copied') : t('copy.failed'), !ok);
  }
  if (act === 'watch') {
    const code = ($('stCode').value || '').trim();
    const r = await api.watch(code);
    if (!r || !r.ok) toast(t('st.why.' + ((r && r.why) || 'window')), true);
    return;
  }
  if (act === 'kick') return api.streamKick(+b.dataset.stid).then(loadSt);
  if (sts.busy) return;
  sts.busy = true;
  $('stBox').classList.add('busy');
  try {
    if (act === 'start') {
      const r = await api.streamStart();
      if (r && r.on) {
        sts.data = r;
        if (await copyText(r.code)) toast(t('st.copied'));
      } else toast(t('st.why.' + ((r && r.why) || 'net')), true);
    } else if (act === 'stop') {
      sts.data = await api.streamStop();
    }
  } finally {
    sts.busy = false;
    $('stBox').classList.remove('busy');
    loadSt();
  }
}

document.addEventListener('click', e => {
  const b = e.target.closest('#stBox [data-st], #stWatchBox [data-st]');
  if (b && !b.disabled) stDo(b.dataset.st, b);
});
document.addEventListener('keydown', e => {
  if (e.key === 'Enter' && e.target && e.target.id === 'stCode') stDo('watch');
});
document.addEventListener('change', e => {
  if (!e.target || e.target.id !== 'stSound') return;
  S.settings = { ...S.settings, streamSound: e.target.checked };
  api.setSetting('streamSound', e.target.checked);
});
// the room changed (a viewer came, the game window went …): the page and the nav dot follow, on any page
if (api.onStreamChanged) api.onStreamChanged(() => loadSt());
// a window opened while the room is open (after the tray) shows the dot at once
loadSt();
