// Tools › Stream: the game live to up to three friends, straight from this PC – and watching a friend's.
// The host side: start, the room code (copied), who watches (remove one), end. The viewer side: a code, then
// its own window (watch.html). The background part: src-tauri/src/stream.rs (calls 'stream-…', 'watch').
let sts = { data: null, busy: false, timer: 0 };

async function loadSt() {
  const r = await api.streamState();
  if (r) sts.data = r;
  renderSt();
  // while streaming and on Tools: the viewers' numbers every two seconds
  clearTimeout(sts.timer);
  if (sts.data && sts.data.on && view === 'tools') sts.timer = setTimeout(loadSt, 2000);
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
  const head = `<div class="gs-head"><h2>${esc(t('st.title'))} <span class="info" title="${esc(t('st.help'))}">?</span></h2><p class="fine">${esc(t('st.intro'))}</p></div>`;
  const host = d.on ? `${stLine(d)}
    <div class="gs-main">
      <div class="st-code"><span class="fine">${esc(t('st.code'))}</span><b>${esc(d.code)}</b>
        <button class="btn small" data-st="copy">${esc(t('st.copy'))}</button></div>
      ${d.direct === false ? `<p class="fine">${esc(t('st.noDirect'))}</p>` : ''}
      <div class="gs-h"><h3>${esc(t('st.viewers'))}${d.viewers && d.viewers.length ? ` <small>${d.viewers.length}/3</small>` : ''}</h3></div>
      ${d.viewers && d.viewers.length ? d.viewers.map(stViewer).join('') : `<p class="fine">${esc(t('st.none'))}</p>`}
      <div class="gs-row"><button class="btn" data-st="stop">${esc(t('st.stop'))}</button></div>
    </div>`
    : `<div class="gs-main">
      <div class="gs-row"><button class="btn gold" data-st="start">${esc(t('st.start'))}</button></div>
      <p class="gs-safe">${esc(t('st.note'))}</p>
    </div>`;
  const watchBox = `<div class="gs-main">
      <div class="gs-h"><h3>${esc(t('st.watch'))}</h3></div>
      <div class="gs-row"><input id="stCode" class="st-input" maxlength="12" spellcheck="false" autocomplete="off" placeholder="${esc(t('st.watchPh'))}">
        <button class="btn" data-st="watch">${esc(t('st.watchBtn'))}</button></div>
    </div>`;
  // keep what is being typed while the card is drawn again
  const typed = $('stCode') ? $('stCode').value : '';
  const focus = document.activeElement && document.activeElement.id === 'stCode';
  box.innerHTML = head + host + watchBox;
  $('stCode').value = typed;
  if (focus) $('stCode').focus();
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
  const b = e.target.closest('#stBox [data-st]');
  if (b && !b.disabled) stDo(b.dataset.st, b);
});
document.addEventListener('keydown', e => {
  if (e.key === 'Enter' && e.target && e.target.id === 'stCode') stDo('watch');
});
if (api.onStreamChanged) api.onStreamChanged(() => { if (view === 'tools') loadSt(); });
