(async () => {
  const {invoke} = window.__TAURI__.core, t = (what, arg = '') => invoke('tested', {what, arg});
  const zero = Date.now(), say = (name, ok, more = '') => t('say', JSON.stringify([name, ok, `${((Date.now() - zero) / 1000).toFixed(1)} s ${document.visibilityState} ${more}`]));
  const nap = ms => new Promise(r => setTimeout(r, ms));
  const until = async (fn, ms = 30000) => { const end = Date.now() + ms; for (;;) { let x; try { x = await fn(); } catch {} if (x) return x; if (Date.now() > end) return null; await nap(60); } };
  const press = async (text, root = document) => { const b = await until(() => [...root.querySelectorAll('button')].find(b => b.offsetParent && !b.disabled && b.textContent.includes(text)), 8000); if (b) b.click(); return !!b; };
  const errors = []; addEventListener('error', e => errors.push(String(e.message))); addEventListener('unhandledrejection', e => errors.push(String(e.reason?.message || e.reason))); addEventListener('securitypolicyviolation', e => errors.push(`csp ${e.violatedDirective} ${e.blockedURI}`));
  try {
    if (!sessionStorage.phase) {
      sessionStorage.phase = '1';
      await say('start page', !!await until(() => $('#home').textContent.includes('No Papers')), $('#bar').textContent); await t('picture', 'main home');
      await press('Add Examples'); await say('examples', !!await until(() => $('#home').textContent.includes('sleep.tex')));
      await press('sleep.tex'); await say('paper opens', !!await until(() => S.name === 'sleep.tex' && document.querySelectorAll('.node').length > 5), S.v.errors + ' errors');
      await say('picture of a PDF figure', !!await until(() => [...document.querySelectorAll('#map img')].some(i => i.naturalWidth > 100), 15000)); await t('picture', 'main map');
      await say('nothing on the map scrolls', [...document.querySelectorAll('.node, .node *')].every(e => !/auto|scroll/.test(getComputedStyle(e).overflow)));
      const from = performance.now(); await t('menu', 'run');
      const ask = await until(() => document.querySelector('dialog[open]'), 8000); await say('asks before running', !!ask, ask?.textContent.slice(0, 160)); await nap(500); await t('picture', 'main ask');
      ask && [...ask.querySelectorAll('button')].find(b => b.textContent === 'Allow and Run').click();
      await say('runs and typesets', !!await until(() => S.run?.pages?.length && !S.running, 120000), `${S.run?.pages?.length} pages, ${$('#toast').textContent} ${JSON.stringify(S.run?.diags || '').slice(0, 300)} ${S.v.programs.map(p => p.status + ' ' + (p.error || ''))}, ${Math.round(performance.now() - from)} ms`);
      await t('menu', 'view:pdf'); await say('pages show', !!await until(() => [...document.querySelectorAll('#panel img')].some(i => i.naturalWidth > 800), 15000)); await t('picture', 'main pdf');
      let blank = 0; for (let i = 0; i < 25; i++) { S.run.shots = {}; panel(true); await nap(i % 6 * 3); panel(true); if (!await until(() => { const p = [...document.querySelectorAll('#panel .sheet img')]; return p.length && p[0].naturalWidth > 800; }, 1500)) blank++; } await say('no page stays blank', !blank, blank);
      let back = 0; const a = performance.now(), all = Array.from({length: 600}, (_, i) => (i % 3 ? api('page', {name: S.name, page: 1 + i % 2}) : api('analyze', {name: S.name, text: S.text})).then(() => back++)); await Promise.race([Promise.all(all), nap(20000)]); await say('600 requests at once', back === 600, `${back} came back, ${Math.round(performance.now() - a)} ms`);
      for (const v of ['code', 'check', 'claude', 'versions']) { await t('menu', 'view:' + v); await nap(500); await say('view ' + v, S.tab === v && $('#panel').textContent.length > 20, $('#panel').textContent.slice(0, 200)); await t('picture', `main ${v}`); }
      await say('no card for the Claude app', !$('#panel').textContent.includes('Claude App'));
      await t('menu', 'view:map'); const n = 300, times = [];
      for (let i = 0; i < 20; i++) { const a = performance.now(); await api('analyze', {name: S.name, text: S.text + `% ${i}\n`}); times.push(performance.now() - a); } times.sort((a, b) => a - b); await say('one check', times[10] < 60, `${times[10].toFixed(1)} ms`);
      const deep = await api('analyze', {name: S.name, text: S.text.replace('\\end{document}', '\\begin{logic}\nassert ' + '('.repeat(200000) + '\n\\end{logic}\n\\end{document}')}).then(() => 'answered', e => e.message); await say('endless brackets', !!deep && !!(await api('list')).files, deep);
      await t('menu', 'tutorial'); await until(async () => (await t('windows')).includes('tutorial|'), 8000); await nap(1200); await t('picture', 'tutorial tutorial'); await say('tutorial window', (await t('windows')).includes('tutorial/index.html'), await t('windows'));
      // nothing leads out
      const before = location.href; try { location.href = 'https://example.com/'; } catch {} await nap(700); await say('stays on its page', location.href === before);
      await say('opens no window', !window.open('https://example.com/')); await say('no connection out', await fetch('https://example.com/').then(() => false, () => true));
      for (const c of ['plugin:dialog|open', 'plugin:window|close', 'plugin:webview|create_webview_window']) await say('not allowed: ' + c, await invoke(c, {options: {}}).then(() => false, () => true));
      await say('not outside the folder', await api('open', {name: '../../etc/x.tex'}).then(() => false, e => e.message));
      await say('clean so far', errors.filter(e => !e.includes('example.com')).length === 0, errors.join(' | '));
      // typing, and at once another folder: nothing may be lost
      changed(S.text.replace('\\end{document}', '% typed before the folder\n\\end{document}')); code.set?.(S.text, 0); await t('folder', '@SECOND@');
    } else {
      await until(() => !$('#home').hidden && $('#home').textContent.includes('No Papers')); await say('second folder', $('#bar').textContent.includes('second'), $('#bar').textContent);
      await press('New Paper'); const box = await until(() => document.querySelector('dialog[open] input')); box.value = 'Ein Test 日本語'; await press('Create', document.querySelector('dialog[open]')); await say('new paper', !!await until(() => S.name), S.name);
      const a = code.area; a.focus(); a.setSelectionRange(a.value.length, a.value.length); document.execCommand('insertText', false, '\n% 最後の行'); await say('typing', S.text.includes('最後の行')); await t('picture', 'main second');
      await say('no errors', !errors.length, errors.join(' | ')); await t('close');
    }
  } catch (e) { await say('the test itself', false, String(e.stack || e)); }
})();
