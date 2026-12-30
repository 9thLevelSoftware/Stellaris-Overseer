/* STATE WIRE background: starting with the computer and running without a window.
 *
 * The tick box under Display in wire control, and what the page says while the program
 * moves or closes.
 * The server owns the setting: it is the system's own start-up entry (/api/background).
 */
(function () {
  'use strict';
  const A = window.Overseer, MF = window.MF, H = MF.H, S = MF.S;
  const $ = s => document.querySelector(s);
  const esc = H.esc;

  let st = null;     // /api/background
  let pid = null;    // the copy that said so
  let busy = false;

  const where = () => ({windows: 'next to the clock', macos: 'in the menu bar'})[st.system] || 'in the system tray';

  // what the box does, or what is going on, in one plain sentence
  function note() {
    if (st.blocked) {
      return st.system === 'windows'
        ? 'Windows has it switched off. Turn it on under <b>Startup apps</b> in the Task Manager.'
        : 'Your desktop’s own settings have it switched off. Turn it on there.';
    }
    if (st.here && !st.on) return 'It won’t start with your computer again, but keeps running for now.';
    if (!st.records) return st.on ? 'It stays ready without a window, even with this page closed.' : 'Then it’s always ready, without a window.';
    const reads = 'reads each new save while you play, even with this page closed, so your History has no gaps.';
    return st.here ? `R${reads.slice(1)}` : st.on ? 'From the next start on, it reads each new save while you play, so your History has no gaps.' : `Then it ${reads}`;
  }

  // ------------------------------------------------------------------ the box in wire control
  // the whole card ticks it; Quit lies on top as a link of its own
  function box() {
    if (!st) return '<div class="bgbox"></div>';
    const quit = st.here ? ` <button class="lnk" data-bg-quit title="${st.icon ? `Close Overseer completely. Its icon ${where()} can do that too` : 'Close Overseer completely'}">Quit Overseer</button>` : '';
    return `<div class="bgbox${st.on ? ' on' : ''}"><button class="bgbox-t" data-bg="${st.on ? 'off' : 'on'}" role="checkbox" aria-checked="${st.on}" aria-describedby="bgWhy"${busy ? ' aria-disabled="true"' : ''}><i aria-hidden="true">${st.on ? H.g('check') : ''}</i><b>Start with my computer</b></button>
      <p id="bgWhy">${note()}${quit}</p></div>`;
  }

  function paint() {
    const s = $('#wc .bgbox');
    if (s) {
      const had = s.contains(document.activeElement);
      s.outerHTML = box();
      if (had) { const b = $('#wc .bgbox-t'); if (b) b.focus({preventScroll: true}); }
    }
    const p = MF.hist && MF.hist.page && MF.hist.page();
    if (p && p.chart) p.chart.draw();
  }

  async function ask(path, body) {
    const r = await fetch(path, body ? {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body)} : undefined);
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(j.error || String(r.status));
    return j;
  }
  async function refresh() {
    try { st = await ask('/api/background'); paint(); } catch (e) { /* the poll shows a lost server */ }
  }

  async function turn(on) {
    if (busy || !st || st.on === on) return;
    busy = true; paint();
    try {
      st = await ask('/api/background', {on});
      if (st.moving) A.leave({loading: 'Moving to the background', back: moved});
      else MF.toast(on ? 'Overseer starts with your computer' : 'Overseer no longer starts with your computer');
    } catch (e) {
      MF.toast('That didn’t work', 'warning', esc(e.message || e));
      await refresh();
    } finally { busy = false; paint(); }
  }
  async function moved() {
    await refresh();
    if (!st || !st.here) return;
    MF.toast('Overseer now starts with your computer', 'good', st.icon
      ? `It runs as an icon ${where()}${st.system === 'windows' ? ', maybe behind the ^ arrow' : ''}. You can close this page.`
      : 'You can close this page. To quit, open wire control (O).');
  }
  async function quit() {
    try {
      await ask('/api/quit', {});
      A.leave({error: 'Overseer is closed. Start it again and this page carries on.'});
      if (MF.ctl && MF.ctl.isOpen()) MF.ctl.esc();
    } catch (e) { MF.toast('That didn’t work', 'warning', esc(e.message || e)); }
  }

  document.addEventListener('click', ev => {
    const b = ev.target.closest && ev.target.closest('[data-bg],[data-bg-quit]');
    if (!b || b.disabled) return;
    if (b.dataset.bg) turn(b.dataset.bg === 'on');
    else quit();
  });

  // another copy answers now: after a move, an update or a new start
  A.on('poll', p => { if (p.pid !== pid) { pid = p.pid; refresh(); } });

  MF.bg = {box, refresh, on: () => !!st && st.on && !st.blocked};
})();
