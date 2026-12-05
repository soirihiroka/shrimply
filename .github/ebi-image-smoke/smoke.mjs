import { readdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const samples = import.meta.dir;
const root = resolve(samples, '../..');
const files = (await readdir(samples)).filter(name => name.startsWith('sample.')).sort();
function source(base) {
  return files.map((name, i) => `let texture${i}=read<Texture>("${base}${name}")\nassert(texture${i}.size()==[8,4], message="${name} size")\nlet image${i}=<Image src="${base}${name}" width={80pt}/>\n`).join('')
    + `Animation(children=[${files.map((_, i) => `image${i}`).join(',')}])\n`;
}
if (process.argv[2] === 'native') {
  await Bun.write(join(samples, 'main.ebi'), source(''));
  process.exit(0);
}
const { chromium } = await import(pathToFileURL(join(process.env.RUNNER_TEMP, 'codec-browser/node_modules/playwright/index.mjs')));
const runtime = join(root, 'crates/ebi/target/image-smoke/pkg');
const server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(request) {
  const path = new URL(request.url).pathname;
  if (path === '/') return new Response('<!doctype html><title>Ebi image smoke</title>', {headers: {'Content-Type': 'text/html'}});
  return new Response(Bun.file(join(path.startsWith('/runtime/') ? runtime : samples, path.split('/').pop())));
}});
const browser = await chromium.launch({ headless: true });
try {
  const page = await browser.newPage();
  await page.goto(server.url.href);
  await page.evaluate(async source => {
    const { default: init, Evaluator } = await import('/runtime/ebi_web.js');
    await init();
    const evaluator = new Evaluator(640, 480, 60, true);
    const evaluation = await evaluator.evaluate(source, '{}');
    evaluation.free();
    evaluator.free();
  }, source(server.url.href));
  console.log(`Browser decoded ${files.join(', ')} via both Texture and Image`);
} finally {
  await browser.close();
  await server.stop();
}
