/* STATE WIRE edition: new versions of the program.
 *
 * The masthead stamp when a new edition is out (and its progress while it installs,
 * or a "fresh edition" mark after one installed by itself unseen), the edition window
 * that stamp opens (what's new, update now), and the edition line at the foot of wire
 * control with the version and the settings. The stamp is the only way to the window:
 * without one there is nothing in it.
 * The server checks GitHub and installs (/api/update); this file only shows it and
 * passes the clicks on.
 */
(function () {
  'use strict';
  const A = window.Overseer, MF = window.MF, H = MF.H, S = MF.S;
  const $ = s => document.querySelector(s);
  const esc = H.esc;
  const gi = k => `<span class="gi" aria-hidden="true">${H.g(k)}</span>`;

  let st = null;      // /api/update
  let wasFresh = null; // the "installed by itself" mark the window was opened with
  let pu = null;      // the update part of /api/poll
  let lookedNow = false; // CHECK NOW was pressed: then the stamp also shows with checks off

  const MODES = [
    ['ask', 'ASK', 'Check GitHub for new versions and ask before updating'],
    ['auto', 'AUTO', 'Check GitHub for new versions and install them by itself'],
    ['off', 'OFF', 'Never check for new versions']
  ];
  const BUSY = {download: 'DOWNLOADING', verify: 'CHECKING THE DOWNLOAD', install: 'INSTALLING', restart: 'RESTARTING'};
  const PRESS = {download: 'PRINTING', verify: 'CHECKING', install: 'INSTALLING', restart: 'RESTARTING'};
  const cap = t => t ? t.charAt(0).toUpperCase() + t.slice(1) : t;
  const mb = b => (b / 1048576).toFixed(1) + ' MB';
  function day(iso) {
    const d = iso ? new Date(iso) : null;
    return d && !isNaN(d) ? d.toLocaleDateString('en-GB', {day: 'numeric', month: 'short', year: 'numeric'}) : '–';
  }
  function when(secs) {
    if (!secs) return 'never';
    const d = new Date(secs * 1000), now = new Date();
    const t = d.toLocaleTimeString('en-GB', {hour: '2-digit', minute: '2-digit'});
    return d.toDateString() === now.toDateString() ? t : `${d.toLocaleDateString('en-GB', {day: 'numeric', month: 'short'})} ${t}`;
  }
  const newest = () => (st && st.newer && st.newer[0]) || null;

  // ------------------------------------------------------------------ release notes
  // Both styles the release workflow writes: "### ✨ New Features" headings, or
  // "🚀 Features" on a line of its own; bullets, often "**Lead:** text"; `code`; links (as text)
  const EMOJI = /[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{2B00}-\u{2BFF}\u{FE0F}\u{200D}]/gu;
  const LEADS = /^[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{2B00}-\u{2BFF}]/u;
  const isHead = l => /^#{1,6}\s/.test(l) || (LEADS.test(l) && l.replace(EMOJI, '').trim().split(/\s+/).length <= 4 && !/[.:]$/.test(l));
  function parse(md) {
    const secs = [];
    let cur = null;
    for (const raw of String(md || '').split(/\r?\n/)) {
      const line = raw.trim();
      if (!line) continue;
      if (isHead(line)) {
        const t = line.replace(/^#{1,6}\s*/, '').replace(EMOJI, '').trim();
        // "Release (December 13, 2026)": the date is in the release's own header
        cur = !t || /^release\b/i.test(t) ? null : {title: t, items: []};
        if (cur) secs.push(cur);
        continue;
      }
      const b = line.match(/^[-*+]\s+(.*)$/);
      const txt = b ? b[1] : line;
      if (!cur) { cur = {title: '', items: []}; secs.push(cur); }
      const m = txt.match(/^\*\*(.+?)\*\*:?\s*(.*)$/);
      cur.items.push(m ? {lead: m[1].replace(/:$/, ''), text: m[2]} : {lead: '', text: txt});
    }
    return secs.filter(s => s.items.length);
  }
  const inline = t => esc(t)
    .replace(/\*\*(.+?)\*\*/g, '<b>$1</b>')
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\[([^\]]+)\]\([^)\s]+\)/g, '$1');
  const notes = md => parse(md).map(s => `${s.title ? `<div class="edn-h">${esc(s.title)}</div>` : ''}<ul>${s.items.map(i =>
    `<li>${i.lead ? `<b>${esc(i.lead)}.</b> ` : ''}${inline(i.text)}</li>`).join('')}</ul>`).join('');

  // ------------------------------------------------------------------ pieces
  function modeSeg() {
    const off = !st.release_build || st.off_in_config;
    return `<span class="seg mini">${MODES.map(([k, l, t]) => `<button data-ed-mode="${k}" class="${st.mode === k ? 'on' : ''}" title="${t}"${off ? ' disabled' : ''}>${l}</button>`).join('')}</span>`;
  }
  function modeNote() {
    if (!st.release_build) return 'Built from source: pull the new version and build it again. It doesn\'t check by itself.';
    if (st.off_in_config) return 'Turned off in stellaris-overseer.toml ([updates] check = false).';
    if (st.mode === 'off') return 'Never checks for new versions.';
    const next = st.next && st.next * 1000 > Date.now() ? ` Next check ${esc(when(st.next))}.` : '';
    return (st.mode === 'auto'
      ? 'Checks GitHub every 6 hours and installs new versions by itself.'
      : 'Checks GitHub every 6 hours and asks before updating.') + next + ' Nothing about your saves is sent.';
  }
  function progress() {
    const ph = st.phase, dl = ph === 'download';
    const frac = dl ? (st.total ? st.done / st.total : 0) : 1;
    return `<div class="ed-prog${dl ? '' : ' run'}"><div class="ed-pl"><b>${BUSY[ph]}</b><span>${dl && st.total ? `${mb(st.done)} of ${mb(st.total)}` : ph === 'restart' ? 'the page reloads by itself' : ''}</span></div>${H.bar(frac)}</div>`;
  }
  function action(top) {
    if (BUSY[st.phase]) return progress();
    const fail = st.phase === 'failed' ? `<div class="ed-fail">${H.g('warning')}<span>${esc(cap(st.fail || 'the update didn\'t install'))}</span></div>` : '';
    const page = `<a class="ed-page" href="${esc(top.url)}" target="_blank" rel="noopener noreferrer">${H.g('ext')}<span>RELEASE PAGE</span></a>`;
    if (!st.can_install) return `${fail}<div class="ed-block">${esc(st.blocker || '')}</div>${page}`;
    return `${fail}<button class="cta ed-go" data-ed-install>${H.g('update')}<span>${st.phase === 'failed' ? 'TRY AGAIN' : 'UPDATE NOW'}</span></button>
      <p class="ed-how">Downloads ${top.size ? mb(top.size) : 'it'} from GitHub, checks it against GitHub's checksum, then restarts the dashboard.</p>${page}`;
  }
  function ledger(top) {
    const n = st.newer.length;
    const row = (k, v, x) => `<div class="ed-r"><span class="ed-k">${k}</span><span class="ed-v">${v}</span>${x || ''}</div>`;
    return `<div class="ed-l"><div class="ed-rows">${row('YOURS', `<b>${esc(st.version)}</b>`)}
      ${row('NEW', `<b class="ed-new">${esc(top.version)}</b>`, `<span class="stamp mini red">${n > 1 ? n + ' NEW' : 'NEW'}</span>`)}
      ${row('PUBLISHED', esc(day(top.published)))}${top.size ? row('DOWNLOAD', esc(mb(top.size))) : ''}</div>
      <div class="ed-act">${action(top)}</div></div>`;
  }
  const rel = r => `<article class="ed-rel"><header><b>${esc(r.version)}</b><span>${esc(day(r.published))}</span></header><div class="edn">${notes(r.notes) || '<p class="dim">No notes for this release.</p>'}</div></article>`;

  // Tell the server the notes of a version were opened, once per version: an update
  // that installs by itself afterwards isn't marked as unseen.
  const told = new Set();
  function seen(v) {
    if (!v || told.has(v)) return;
    told.add(v);
    A.updateAct('seen', {version: v}).then(s => { st = s; paintAll(); }).catch(() => told.delete(v));
  }

  // ------------------------------------------------------------------ the window
  // nothing newer: the notes of the edition you have, if GitHub listed them
  const mine = () => (st && !newest() && st.release_build && st.installed) || null;
  function render() {
    const w = $('#w-ed'); if (!w) return;
    const top = newest(), own = mine();
    // opening the window clears the server's mark; keep saying so for this visit
    if (st && st.fresh) wasFresh = st.fresh;
    const fresh = own && wasFresh && wasFresh.version === st.version ? wasFresh : null;
    const scroll = (w.querySelector('.ed-news') || {}).scrollTop || 0;
    const sub = top ? `${st.version} → ${top.version}` : fresh ? `UPDATED BY ITSELF FROM ${fresh.from}` : '';
    w.classList.toggle('one', !top);
    w.innerHTML = `${MF.winTitle('EDITION', top ? 'A NEW EDITION IS ON THE WIRE' : own ? `WHAT'S NEW IN ${esc(own.version)}` : 'EDITION', esc(sub))}
      <div class="wb ed" data-autofocus tabindex="-1">${top ? ledger(top) : ''}<div class="ed-news">${top ? `<div class="sub">WHAT'S NEW</div>${st.newer.map(rel).join('')}` : own ? rel(own) : '<p class="wc-note">There are no notes for this version.</p>'}</div></div>`;
    const box = w.querySelector('.ed-news'); if (box) box.scrollTop = scroll;
    if (top || own) seen((top || own).version);
  }
  // ------------------------------------------------------------------ the masthead stamp
  function paintNote() {
    const box = $('#edNote'); if (!box) return;
    const u = pu;
    let cls = '', l1, l2, title;
    if (!u) { box.innerHTML = ''; return; }
    if (BUSY[u.phase]) {
      cls = ' inst'; l1 = PRESS[u.phase]; l2 = u.phase === 'download' ? `${u.pct}%` : '···';
      title = 'Installing the new version';
    } else if (u.phase === 'failed') {
      cls = ' fail'; l1 = 'MISPRINT'; l2 = 'UPDATE FAILED'; title = 'The update didn\'t install. Open to see why';
    } else if (u.avail && (u.mode !== 'off' || lookedNow)) {
      l1 = 'LATE EDITION'; l2 = `${u.avail} IS OUT`; title = `Version ${u.avail} is out. See what's new and update`;
    } else if (u.fresh) {
      // installed by itself before anyone read what's new: until they do
      cls = ' fresh'; l1 = 'FRESH EDITION'; l2 = u.fresh; title = 'Updated by itself. See what\'s new in this edition';
    } else { box.innerHTML = ''; return; }
    box.innerHTML = `<button class="edstamp${cls}" data-ed-open title="${esc(title)}"><span class="ps1">${esc(l1)}</span><span class="ps2">${esc(l2)}</span></button>`;
  }

  // ------------------------------------------------------------------ the line in wire control
  function strip() {
    if (!st) return '<div class="wc-ed"></div>';
    const top = newest();
    let mid;
    if (!st.release_build) mid = 'Built from source';
    else if (BUSY[st.phase]) mid = `${cap(BUSY[st.phase].toLowerCase())}…`;
    else if (top && (st.mode !== 'off' || lookedNow)) mid = `<b>${esc(top.version)} is out</b> · see the stamp at the top`;
    else if (st.checking) mid = 'Checking…';
    else if (st.error) mid = `<span class="err" title="${esc(cap(st.error))}">Couldn’t check</span>`;
    else if (st.off_in_config || (st.mode === 'off' && !lookedNow)) mid = 'Doesn’t check for new versions';
    else mid = st.checked ? `Up to date · checked ${esc(when(st.checked))}` : 'Not checked yet';
    const check = st.release_build && !st.off_in_config && !BUSY[st.phase]
      ? `<button class="lnk" data-ed-check title="Ask GitHub for a new version"${st.checking ? ' disabled' : ''}>Check now</button>` : '';
    return `<div class="wc-ed"><span class="wce-k">${gi('edition')}<b>EDITION</b><span class="wce-v">${esc(st.version)}</span></span><span class="wce-s">${mid}${check}</span>
      <span class="wce-r" title="${esc(modeNote())}"><span class="wc-sub">UPDATES</span>${modeSeg()}</span></div>`;
  }

  function paintAll() {
    paintNote();
    if (S.overlay === 'ed') MF.ed.render();
    const s = $('#wc .wc-ed'); if (s) s.outerHTML = MF.ed.strip();
  }

  let inflight = false;
  async function refresh() {
    if (inflight) return;
    inflight = true;
    try { st = await A.updateStatus(); paintAll(); } catch (e) { /* the poll shows a lost server */ } finally { inflight = false; }
  }
  async function act(what, body) {
    try {
      st = await A.updateAct(what, body);
      paintAll();
    } catch (e) {
      MF.toast(String(e.message || e), 'warning');
      refresh();
    }
  }

  // ------------------------------------------------------------------ events
  document.addEventListener('click', ev => {
    const t = ev.target;
    let b;
    if (t.closest('[data-ed-open]')) { ev.preventDefault(); if (MF.ctl && MF.ctl.isOpen()) MF.ctl.esc(); MF.openOverlay('ed'); return; }
    if ((b = t.closest('[data-ed-check]'))) { if (!b.disabled) { lookedNow = true; act('check'); } return; }
    if (t.closest('[data-ed-install]')) { act('install'); return; }
    if ((b = t.closest('[data-ed-mode]'))) { if (!b.disabled && b.dataset.edMode !== (st && st.mode)) act('mode', {mode: b.dataset.edMode}); }
  });

  A.on('poll', p => {
    const u = p.upd; if (!u) return;
    const changed = !pu || u.rev !== pu.rev;
    pu = u;
    paintNote();
    // the progress of an install changes without a new revision: follow it while it runs
    if (changed || BUSY[u.phase]) refresh();
  });

  MF.ed = {render, strip};
})();
