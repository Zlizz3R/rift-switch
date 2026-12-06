// Your own notes on other players – free text and, if you like, a mark (good / bad). Only on this
// PC (src-tauri/src/pnotes.rs, player-notes.json), shown wherever you meet that player again: the
// player page, the cards on Live, the lobby and champion select. Never in streamer mode.
let PNOTES = {};

const pnoteOf = id => (id && PNOTES[id]) || null;
const pnHidden = () => streaming();
// your own accounts have their note on the tile
const pnOwn = id => (S.accounts || []).some(a => a.puuid === id);
// p: { puuid, gameName, tagLine } – the data-* the edit buttons carry
const pnData = p => esc(JSON.stringify({ puuid: p.puuid, gameName: p.gameName || '', tagLine: p.tagLine || '' }));
const PN_ICON = '<svg viewBox="0 0 24 24"><path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/></svg>';

async function loadPnotes() {
  const r = await api.pnotes();
  if (r && typeof r === 'object' && !Array.isArray(r)) PNOTES = r;
}

// the note as a line (Live cards, lobby rows): the mark's colour, the text; a click edits it
function pnoteLine(p, cls = '') {
  const n = pnoteOf(p && p.puuid);
  if (!n || pnHidden() || pnOwn(p.puuid)) return '';
  const mark = n.tone ? `<i class="pn-mark ${n.tone}" title="${esc(t('pn.tone.' + n.tone))}"></i>` : '';
  return `<div class="pnote ${n.tone || 'none'} ${cls}" data-pnedit="${pnData(p)}" title="${esc(t('pn.lineT', { date: fmtDate(n.at) }))}">${mark}<span>${esc(n.t || t('pn.tone.' + n.tone))}</span></div>`;
}
// the player page: the whole note, or a button to write one
function pnoteBlock(p) {
  if (!p || !p.puuid || pnHidden() || pnOwn(p.puuid)) return '';
  const n = pnoteOf(p.puuid);
  if (!n) return `<button class="chip pn-add" data-pnedit="${pnData(p)}">${PN_ICON}${esc(t('pn.add'))}</button>`;
  const mark = n.tone ? `<i class="pn-mark ${n.tone}"></i><b>${esc(t('pn.tone.' + n.tone))}</b>` : '';
  return `<div class="pnote big ${n.tone || 'none'}" data-pnedit="${pnData(p)}" title="${esc(t('pn.editT'))}">
    <div class="pn-top">${mark}<small>${esc(t('pn.yours', { date: fmtDate(n.at) }))}</small>${PN_ICON}</div>
    ${n.t ? `<p>${esc(n.t)}</p>` : ''}</div>`;
}
// a small pencil for a row without a note (lobby, champion select, Live cards)
// keep: the place stays when there is a note (rows whose buttons line up)
const pnoteAddBtn = (p, keep = false) => (p && p.puuid && !pnoteOf(p.puuid) && !pnHidden() && !pnOwn(p.puuid)
  ? `<button class="pn-pen" data-pnedit="${pnData(p)}" title="${esc(t('pn.add'))}">${PN_ICON}</button>` : keep ? '<span class="pn-pen"></span>' : '');

// the editor: text, the mark, delete
function pnEdit(p) {
  const n = pnoteOf(p.puuid) || { t: '', tone: '' };
  let box = $('pnBox');
  if (!box) {
    box = document.createElement('div');
    box.className = 'overlay';
    box.id = 'pnBox';
    document.body.appendChild(box);
  }
  let tone = n.tone || '';
  const name = p.gameName ? p.gameName + (p.tagLine ? '#' + p.tagLine : '') : '?';
  box.innerHTML = `<form class="card login-form pn-form" autocomplete="off">
    <h2>${esc(t('pn.title', { name }))}</h2>
    <p class="fine">${esc(t('pn.private'))}</p>
    <textarea id="pnText" maxlength="500" spellcheck="true" placeholder="${esc(t('pn.ph'))}">${esc(n.t || '')}</textarea>
    <div class="seg pn-tones">${['good', '', 'bad'].map(k => `<button type="button" data-pntone="${k}"${tone === k ? ' class="on"' : ''}>${esc(t('pn.tone.' + (k || 'none')))}</button>`).join('')}</div>
    <div class="row">${pnoteOf(p.puuid) ? `<button type="button" class="btn" data-pndel>${esc(t('common.delete'))}</button>` : ''}<span class="grow"></span>
      <button type="button" class="btn" data-pncancel>${esc(t('common.cancel'))}</button>
      <button type="submit" class="btn gold">${esc(t('common.save'))}</button></div></form>`;
  box.hidden = false;
  const ta = $('pnText');
  ta.focus();
  ta.setSelectionRange(ta.value.length, ta.value.length);
  const close = () => { box.hidden = true; document.removeEventListener('keydown', key, true); };
  const key = e => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
  document.addEventListener('keydown', key, true);
  const save = async (text, tn) => {
    const r = await api.setPnote(p.puuid, { t: text, tone: tn, n: name });
    if (r && typeof r === 'object') PNOTES = r;
    close();
    pnRefresh();
  };
  box.onclick = e => {
    const tb = e.target.closest('[data-pntone]');
    if (tb) { tone = tb.dataset.pntone; box.querySelectorAll('[data-pntone]').forEach(b => b.classList.toggle('on', b === tb)); return; }
    if (e.target.closest('[data-pncancel]') || e.target === box) return close();
    if (e.target.closest('[data-pndel]')) return save('', '');
  };
  box.querySelector('form').onsubmit = e => { e.preventDefault(); save(ta.value, tone); };
}
// Ctrl+Enter saves too (Enter is a new line)
document.addEventListener('keydown', e => {
  if (e.key === 'Enter' && e.ctrlKey && e.target && e.target.id === 'pnText') { e.preventDefault(); e.target.form.requestSubmit(); }
});
// whatever shows a player shows the new note
function pnRefresh() {
  if (view === 'player' && typeof renderPlayer === 'function') renderPlayer();
  if (view === 'live' && typeof renderLive === 'function') renderLive(true);
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-pnedit]');
  if (!b) return;
  e.stopPropagation();
  e.preventDefault();
  try { pnEdit(JSON.parse(b.dataset.pnedit)); } catch { /* not a player */ }
}, true);
loadPnotes();
