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
      const cards = [...document.querySelectorAll('#home .more .card')], reach = b => { const q = b.getBoundingClientRect(), e = document.elementFromPoint(q.left + q.width / 2, q.top + q.height / 2); return q.width > 30 && b.contains(e); };
      await say('start page is laid out', cards.length >= 3 && cards.every(c => c.offsetWidth > 250 && c.offsetHeight > 30 && c.querySelector('p').offsetHeight > 8 && reach(c.querySelector('button'))), cards.map(c => `${c.offsetWidth}x${c.offsetHeight}`).join());
      await press('Add Examples'); await say('examples', !!await until(() => $('#home').textContent.includes('sleep.tex')));
      await press('sleep.tex'); await say('paper opens', !!await until(() => S.name === 'sleep.tex' && document.querySelectorAll('.node').length > 5), S.v.errors + ' errors');
      await say('picture of a PDF figure', !!await until(() => [...document.querySelectorAll('#map img')].some(i => i.naturalWidth > 100), 15000)); await t('picture', 'main map');
      await say('nothing on the map scrolls', [...document.querySelectorAll('.node, .node *')].every(e => !/auto|scroll/.test(getComputedStyle(e).overflow)));
      const from = performance.now(); await t('menu', 'run');
      const ask = await until(() => document.querySelector('dialog[open]'), 8000); await say('asks before running', !!ask, ask?.textContent.slice(0, 160)); await nap(500); await t('picture', 'main ask');
      ask && [...ask.querySelectorAll('button')].find(b => b.textContent === 'Allow and Run').click();
      await say('runs and typesets', !!await until(() => S.run?.pages?.length && !S.running, 120000), `${S.run?.pages?.length} pages, ${$('#toast').textContent} ${JSON.stringify(S.run?.diags || '').slice(0, 300)} ${S.v.programs.map(p => p.status + ' ' + (p.error || ''))}, ${Math.round(performance.now() - from)} ms`);
      await t('menu', 'view:pdf'); await say('pages show', !!await until(() => [...document.querySelectorAll('#panel img')].some(i => i.naturalWidth > 800), 15000)); await t('picture', 'main pdf');
      // from the map to the PDF and back
      const lit = async () => { if (!await until(() => S.tab === 'pdf' && document.querySelector('.hit0.flash'), 5000)) return false; const own = (await boxesOf(S.run, places(S.sel).lines[0]))[0].page, p = $('#panel').getBoundingClientRect(); return !!await until(() => [...document.querySelectorAll(`.sheet[data-page="${own}"] .hit0`)].some(e => { const c = e.getBoundingClientRect(); return c.top >= p.top && c.bottom <= p.bottom; }), 3000); };
      const missed = []; for (const id of Object.keys(S.v.nodes)) { view('map'); select({node: id}); $('#toast').textContent = ''; await t('menu', 'across'); if (!await lit() || S.tab !== 'pdf' || S.sel.node !== id) missed.push(id); if ((['stats', 'plot'].includes(id)) !== $('#toast').textContent.includes('not printed itself')) missed.push(id + ' says ' + $('#toast').textContent); } await say('every object shows in the PDF', !missed.length, missed.join()); await t('picture', 'main across');
      const wrong = []; for (const n of Object.values(S.v.nodes).filter(n => n.start >= 0 && !['code', 'formula'].includes(n.kind))) {
        // an object can begin in the middle of a line: try some places on its lines
        const own = (await Promise.all(printedAt(n.id).map(x => boxesOf(S.run, x)))).flat().filter(b => b.w > 4 && b.h > 2 && b.h < 300), spots = own.slice(0, 3).flatMap(b => [.03, .5, .97].map(k => [b, k])); let found = '';
        for (const [b, k] of spots) {
          view('pdf'); select(null); const p = document.querySelector(`.sheet[data-page="${b.page}"]`), [w, H] = S.run.pages[b.page - 1]; p.scrollIntoView(); const q = p.getBoundingClientRect(), o = {clientX: q.left + (b.x + b.w * k) / w * q.width, clientY: q.top + (b.y + b.h / 2) / H * q.height, bubbles: true};
          $('#toast').textContent = ''; p.dispatchEvent(new MouseEvent('click', {...o, detail: 1})); p.dispatchEvent(new MouseEvent('dblclick', {...o, detail: 2})); await until(() => S.tab === 'map' || $('#toast').textContent, 4000);
          if (S.sel?.node !== n.id) continue; await nap(50); const e = document.querySelector('.node.flash'), m = $('#map').getBoundingClientRect(), c = e?.getBoundingClientRect(); found = e?.dataset.id === n.id && c.left >= m.left && c.right <= m.right && c.top >= m.top && c.bottom <= m.bottom ? 'yes' : 'out of sight'; break;
        }
        if (found !== 'yes') wrong.push(`${n.id} ${found}`);
      } await say('every passage shows on the map', !wrong.length, wrong.join());
      // larger and smaller, also with two fingers on a trackpad
      view('pdf'); const wide = () => document.querySelector('.sheet').getBoundingClientRect().width, before0 = wide(); $('#panel').scrollTop = 0; await t('menu', 'in'); await t('menu', 'in'); await until(() => S.page > 1.4, 3000); await say('PDF larger', Math.abs(wide() / before0 - 1.44) < .02, `${before0} ${wide()}`);
      const pinch = (el, k) => { const b = el.getBoundingClientRect(), go = (type, scale) => { const e = new Event(type, {bubbles: true, cancelable: true}); Object.assign(e, {scale, clientX: b.left + b.width / 2, clientY: b.top + b.height / 2}); el.dispatchEvent(e); return e.defaultPrevented; }; return [go('gesturestart', 1), go('gesturechange', 1 + (k - 1) / 2), go('gesturechange', k), go('gestureend', k)].every(Boolean); };
      const z = S.page; await say('PDF with two fingers', pinch($('#panel'), 2) && Math.abs(S.page / z - 2) < .01, S.page); if (devicePixelRatio < 1.5) zoomPage(2); /* a plain screen needs more dots only later */ await say('large pages are sharp', !!await until(() => [...document.querySelectorAll('.sheet img')].some(i => i.naturalWidth > 2300), 12000), [...document.querySelectorAll('.sheet img')].map(i => i.naturalWidth).join()); await t('picture', 'main large');
      await t('menu', 'fit'); await until(() => S.page === 1, 3000); await say('PDF fits again', Math.abs(wide() - before0) < 1 && !!await until(() => document.querySelector('.sheet img').naturalWidth < 2300 || devicePixelRatio * wide() / S.run.pages[0][0] >= 2.2, 3000), document.querySelector('.sheet img').naturalWidth);
      view('map'); const k = S.cam.k; await say('map with two fingers', pinch($('#map'), 1.5) && Math.abs(S.cam.k / k - 1.5) < .01, S.cam.k); await t('menu', 'fit'); await nap(200); { const m = $('#map').getBoundingClientRect(); await say('map fits again', S.auto && [...document.querySelectorAll('.node')].every(e => { const c = e.getBoundingClientRect(); return c.left >= m.left && c.right <= m.right && c.bottom <= m.bottom; }), S.cam.k); }
      // only what is related
      const bright = () => [...document.querySelectorAll('.node:not(.dim)')].map(e => e.dataset.id).sort().join(); select({node: 'C2'}); const both = bright(); S.scope = 'up'; map(); const up = bright(); S.scope = 'down'; map(); const dn = bright(); S.scope = 'all'; map(); await t('picture', 'main related'); await t('menu', 'related'); await until(() => !S.related, 3000); const none = document.querySelectorAll('.dim').length; await t('menu', 'related'); await until(() => S.related, 3000); await say('only related paths', up === 'C2,stats,tab:recall' && dn === 'C1,C2,K1,Q1,R1' && both === 'C1,C2,K1,Q1,R1,stats,tab:recall' && !none && document.querySelectorAll('.node.dim').length === 6, `${up} | ${dn} | ${both} | ${none}`); select(null); await say('nothing fades without a selection', !document.querySelector('.dim'));
      await t('menu', 'view:pdf'); await until(() => S.tab === 'pdf', 3000);
      let blank = 0; for (let i = 0; i < 25; i++) { S.run.shots = {}; panel(true); await nap(i % 6 * 3); panel(true); if (!await until(() => { const p = [...document.querySelectorAll('#panel .sheet img')]; return p.length && p[0].naturalWidth > 800; }, 1500)) blank++; } await say('no page stays blank', !blank, blank);
      let back = 0; const a = performance.now(), all = Array.from({length: 600}, (_, i) => (i % 3 ? api('page', {name: S.name, page: 1 + i % 2}) : api('analyze', {name: S.name, text: S.text})).then(() => back++)); await Promise.race([Promise.all(all), nap(20000)]); await say('600 requests at once', back === 600, `${back} came back, ${Math.round(performance.now() - a)} ms`);
      for (const v of ['code', 'check', 'claude', 'versions']) { await t('menu', 'view:' + v); await nap(500); await say('view ' + v, S.tab === v && $('#panel').textContent.length > 20, $('#panel').textContent.slice(0, 200)); await t('picture', `main ${v}`); }
      await t('menu', 'view:check'); await nap(300); const told = [...document.querySelectorAll('#panel .say')].map(b => b.textContent);
      await say('says what the paper says', told.length === 3 && /^Title.*Tied to: nothing$/.test(told[0]) && told[1].startsWith('Q1') && /^K1.*Judged by: /.test(told[2]) && verdictLine() === 'No errors in form', told.join(' | '));
      await t('menu', 'view:versions'); await nap(300); await say('no card for the Claude app', !$('#panel').textContent.includes('Claude App'));
      // numbers, what if, the story, and the four levels of the map
      view('numbers'); await say('numbers', !!await until(() => $('#panel').textContent.includes('Tied to Nothing') || $('#panel').textContent.includes('No number of the text is left'), 5000), $('#panel').textContent.slice(0, 160)); await t('picture', 'main numbers');
      const words = S.text; view('map'); await setAside('A1'); await until(() => S.aside, 5000); await say('what if', $('#aside').offsetHeight > 20 && /K1/.test($('#aside').textContent) && S.text === words, $('#aside').textContent.slice(0, 200)); await t('picture', 'main aside'); await setAside(''); await say('put back', !S.aside && $('#aside').hidden);
      const drawn = async k => { setLevel(k); return !!await until(() => !stale() && level() === k && document.querySelectorAll('.node').length, 5000) && document.querySelectorAll('.node').length; };
      const all0 = await drawn(4), three = await drawn(3), one = await drawn(1); await say('levels without a story', one > 0 && one < three && three <= all0 && !hasStory() && $('#levels').querySelectorAll('button')[1].disabled, `${one} ${three} ${all0}`);
      await commit({op: 'story_new', one: {text: 'Sleep loss impairs memory.', ties: ['K1']}, beats: [{text: 'Does sleep loss matter?', ties: ['Q1']}, {text: 'Recall fell after a night without sleep.', ties: ['C1']}, {text: 'So memory suffers.', ties: ['K1']}], asides: []});
      const two = await drawn(2); await say('the story on the map', hasStory() && two >= 3 && /Recall fell after a night/.test($('#map').textContent), two); await t('picture', 'main story');
      view('check'); await nap(300); await commit({op: 'story_agree', by: 'A. B.', on: '2026-01-02', seen: S.v.story.seen, held: S.v.story.held}); const agreed = S.v.story.status; await commit({op: 'story_set', n: 2, text: 'Recall rose after a night without sleep.'}); await say('agreement ends with a change', agreed === 'agreed' && S.v.story.status === 'changed', `${agreed} ${S.v.story.status}`);
      await drawn(4); await say('clean after the story', errors.filter(e => !e.includes('example.com')).length === 0, errors.join(' | '));
      await t('menu', 'view:map'); const n = 300, times = [];
      for (let i = 0; i < 20; i++) { const a = performance.now(); await api('analyze', {name: S.name, text: S.text + `% ${i}\n`}); times.push(performance.now() - a); } times.sort((a, b) => a - b); await say('one check', times[10] < 60, `${times[10].toFixed(1)} ms`);
      const deep = await api('analyze', {name: S.name, text: S.text.replace('\\end{document}', '\\begin{logic}\nassert ' + '('.repeat(200000) + '\n\\end{logic}\n\\end{document}')}).then(() => 'answered', e => e.message); await say('endless brackets', !!deep && !!(await api('list')).files, deep);
      await t('menu', 'tutorial'); await until(async () => (await t('windows')).includes('tutorial|'), 8000); await nap(1200); await t('picture', 'tutorial tutorial'); await say('tutorial window', (await t('windows')).includes('tutorial/index.html'), await t('windows'));
      await t('link', 'tutorial'); await say('the tutorial leads to the licences', !!await until(async () => (await t('windows')).split('\n').some(x => x.startsWith('tutorial|') && x.includes('/licences.html')), 8000), await t('windows')); await nap(1000); await t('picture', 'tutorial licences');
      await t('menu', 'licences'); await say('licences window', !!await until(async () => (await t('windows')).includes('licences.html'), 8000));
      await t('menu', 'view:numbers'); await say('numbers in the menu', !!await until(() => S.tab === 'numbers', 3000));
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
  } catch (e) { await say('the test itself', false, `${e} ${e.stack || ''}`); }
})();
