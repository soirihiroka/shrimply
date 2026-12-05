const { createServer } = require('node:http');
const { readFileSync } = require('node:fs');
const { execFileSync } = require('node:child_process');
const { chromium } = require('playwright-core');

(async () => {
  const demos = ['functions-and-data', 'distributions'].map(name =>
    readFileSync('docs/source/ebi/charts/' + name + '.md', 'utf8').match(/\x60\x60\x60ebi-demo-open\n([\s\S]+?)\n\x60\x60\x60/)[1]);
  const wasmRoot = 'crates/ebi/target/docs-web/pkg/';
  const site = createServer((req, res) => {
    if (req.url === '/ebi_web.js' || req.url === '/ebi_web_bg.wasm') {
      res.setHeader('Content-Type', req.url.endsWith('.js') ? 'text/javascript' : 'application/wasm');
      res.end(readFileSync(wasmRoot + req.url.slice(1)));
    } else {
      res.setHeader('Content-Type', 'text/html');
      res.end('<!doctype html><title>Ebi chart probe</title>');
    }
  });
  await new Promise(resolve => site.listen(0, '127.0.0.1', resolve));
  const executablePath = execFileSync('which', ['google-chrome'], {encoding: 'utf8'}).trim();
  let browser;
  try {
    browser = await chromium.launch({ executablePath, headless: true, args: ['--no-sandbox'] });
    const page = await browser.newPage();
    await page.goto('http://127.0.0.1:' + site.address().port);
    await page.evaluate(async programs => {
      const mod = await import('/ebi_web.js');
      await mod.default();
      await mod.load_default_fonts();
      for (const program of programs) {
        const evaluator = new mod.Evaluator(640, 360, 30, false);
        try {
          (await evaluator.evaluate(program, '{}')).free();
        } finally {
          evaluator.free();
        }
      }
    }, demos);
    console.log('Chrome evaluated both real-data chart demos.');
  } finally {
    await browser?.close();
    site.close();
  }
})().catch(error => { console.error(error); process.exit(1); });
