/* The page's own checker against the recorded answers: node web/test.js [CALLS.jsonl ...] */
const fs = require('fs'), path = require('path'), {Core, zip, unzip} = require('./core.js'), here = path.join(__dirname, '..');
const core = new Core(new WebAssembly.Module(fs.readFileSync(path.join(here, '../ronri-web/ronri.wasm')))), text = new TextDecoder(), enc = new TextEncoder();
const same = (a, b) => typeof a !== 'object' || !a || !b ? Object.is(a, b) || a === b : Array.isArray(a) ? Array.isArray(b) && a.length === b.length && a.every((x, i) => same(x, b[i])) : Object.keys(a).length === Object.keys(b).length && Object.keys(a).every(k => k in b && same(a[k], b[k]));
let papers = 0, asked = 0, bad = 0, time = 0;
for (const file of process.argv.slice(2).length ? process.argv.slice(2) : [path.join(here, 'golden/calls.jsonl')])
  for (const l of fs.readFileSync(file, 'utf8').split('\n').filter(Boolean)) {
    const c = JSON.parse(l), at = x => typeof x === 'string' ? x.split(c.root).join('/papers') : x; core.start(); papers++;
    for (const [k, v] of Object.entries(c.files)) core.put(k, enc.encode(v), 0);
    for (const s of c.steps) {
      const t = performance.now(); let got; asked++;
      try { got = core.call({call: s.call, body: s.body, now: s.now, rand: s.rand, time: asked}); } catch (e) { got = {trap: String(e)}; }
      time += performance.now() - t;
      let ok;
      if (s.crash) ok = !got.trap; else if (s.error) ok = got.error === at(s.error);
      else if (s.call === 'list') ok = same(s.out.files.map(x => x.name).sort(), got.out?.files.map(x => x.name).sort());
      else if (s.slim) ok = got.out && Object.keys(s.out).every(k => same(s.out[k], got.out[k])); else ok = same(s.out, got.out);
      if (!ok && bad++ < 5) console.log(papers - 1, s.call, JSON.stringify(got).slice(0, 300));
      if (got.trap) break;
    }
  }
console.log(`${papers} papers, ${asked} requests, ${bad} answered otherwise, ${(time / asked).toFixed(1)} ms each`);
(async () => {
  const files = [['a b.tex', enc.encode('x'.repeat(5000))], ['図/é.txt', enc.encode('データ')]], back = await unzip(new Uint8Array(await zip(files).arrayBuffer()));
  if (!same(back.map(([n, d]) => [n, text.decode(d)]), files.map(([n, d]) => [n, text.decode(d)]))) { console.log('zip failed'); bad++; }
  process.exit(bad ? 1 : 0);
})();
