const assert = require('node:assert/strict');
const { createServer } = require('node:http');
const { readFileSync } = require('node:fs');
const { execFileSync } = require('node:child_process');
const { chromium } = require('playwright-core');

(async () => {
  const png = readFileSync('crates/ebi/tests/fixtures/media-sample.png');
  const charts = ['functions-and-data', 'distributions'].map(name =>
    readFileSync('docs/source/ebi/charts/' + name + '.md', 'utf8').match(/\x60\x60\x60ebi-demo-open\n([\s\S]+?)\n\x60\x60\x60/)[1]);
  let requests = 0;
  let value = 1;
  const assets = createServer((req, res) => {
    res.setHeader('Access-Control-Allow-Origin', '*');
    res.setHeader('Cache-Control', 'public, max-age=3600');
    if (req.url.startsWith('/values.csv')) {
      requests++;
      res.end('value\n' + value + '\n');
    } else if (req.url === '/image') {
      res.setHeader('Content-Type', 'image/png');
      res.end(png);
    } else {
      res.writeHead(204).end();
    }
  });
  const wasmRoot = 'crates/ebi/target/docs-web/pkg/';
  const site = createServer((req, res) => {
    if (req.url === '/ebi_web.js') {
      res.setHeader('Content-Type', 'text/javascript');
      res.end(readFileSync(wasmRoot + 'ebi_web.js'));
    } else if (req.url === '/ebi_web_bg.wasm') {
      res.setHeader('Content-Type', 'application/wasm');
      res.end(readFileSync(wasmRoot + 'ebi_web_bg.wasm'));
    } else {
      res.setHeader('Content-Type', 'text/html');
      res.end('<!doctype html><title>Ebi HTTP probe</title>');
    }
  });
  for (const server of [assets, site]) {
    await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  }
  const executablePath = execFileSync('which', ['google-chrome'], {encoding: 'utf8'}).trim();
  let browser;
  try {
    browser = await chromium.launch({ executablePath, headless: true, args: ['--no-sandbox'] });
    const page = await browser.newPage();
    await page.goto('http://127.0.0.1:' + site.address().port);
    const origin = 'http://127.0.0.1:' + assets.address().port;
    const evaluateAt = (offset, expected, fresh) => page.evaluate(async ({ origin, offset, expected, fresh }) => {
      const mod = await import('/ebi_web.js');
      await mod.default();
      if (fresh) {
        window.ebiEvaluator?.free();
        window.ebiEvaluator = new mod.Evaluator(480, 270, 30, true);
      }
      const program = [
        'type Row = { value: Number }',
        'let rows = read<List<Row, 1>>("' + origin + '/values.csv?version=1.2#chart")',
        'let texture = read<Texture>("' + origin + '/image")',
        'assert(texture.size() == [160, 96])',
        'assert(read<String>("' + origin + '/empty.txt") == "")',
        'assert(rows[0].value + ' + offset + ' == ' + expected + ')',
      ].join('\n');
      (await window.ebiEvaluator.evaluate(program, '{}')).free();
    }, { origin, offset, expected, fresh });
    await evaluateAt(1, 2, true);
    value = 3;
    await evaluateAt(2, 3, false);
    assert.equal(requests, 1);
    await evaluateAt(2, 5, true);
    assert.equal(requests, 2);
    await page.evaluate(async programs => {
      const mod = await import('/ebi_web.js');
      await mod.load_default_fonts();
      for (const program of programs) {
        const evaluator = new mod.Evaluator(480, 270, 30, false);
        try {
          (await evaluator.evaluate(program, '{}')).free();
        } finally {
          evaluator.free();
        }
      }
    }, charts);
    console.log('Browser cache, restart, remote PNG, empty response and both real CSV charts passed');
  } finally {
    await browser?.close();
    site.close();
    assets.close();
  }
})().catch(error => { console.error(error); process.exit(1); });
