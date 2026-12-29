'use strict';
/* The page asks the app here, where it would ask a server otherwise. */
window.desk = (() => {
  const {invoke} = window.__TAURI__.core;
  const call = async (what, body) => { try { return await invoke('call', {what, body: JSON.stringify(body)}); } catch (e) { throw new Error(typeof e === 'string' ? e : 'That did not work'); } };
  /* the app asks this before it closes, or before it changes the folder */
  const finish = async () => { let ok = true; try { ok = window.finish ? await window.finish() : true; } catch { ok = false; } invoke('finished', {ok}); };
  /* Windows would load the page anew */
  if (!/Mac/.test(navigator.platform)) addEventListener('keydown', e => { const run = e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'r'; if (run || e.key === 'F5') { e.preventDefault(); if (!e.repeat) window.act?.('run'); } });
  return {call, finish};
})();
