import {readFileSync} from 'node:fs';

const modulePath = '/__shrimply/client.mjs';
const virtual = '\0shrimply-client.mjs';
const source = file => readFileSync(new URL(file, import.meta.url), 'utf8');

/** Serve the bridge only during development. The production page stays untouched. */
export default function shrimply({duration, fps = 60, entry, motionCanvas} = {}) {
  if (motionCanvas && entry) throw new Error('Choose either motionCanvas or entry');
  const spec = path => JSON.stringify('/' + path.replace(/^\.?[/]/, ''));
  return {
    name: 'shrimply',
    apply: 'serve',
    enforce: 'pre',
    resolveId(id) {
      if (id === modulePath || id === virtual) return virtual;
    },
    load(id) {
      if (id !== virtual) return;
      const client = source('./client.mjs');
      // Publish readiness synchronously, even if a user module has top-level await.
      const setup = motionCanvas
        ? `
          const {default: project} = await import(${spec(motionCanvas + '?project')});
          const {Renderer, PlaybackState, Vector2} = await import('@motion-canvas/core');
          ${source('./motion-canvas.mjs')}`
        : `
          ${entry ? 'const {default: seek} = await import(' + spec(entry) + ');' : ''}
          install({ ...${JSON.stringify({duration, fps})}, ${entry ? 'seek' : ''} });`;
      return `${client}
        window.shrimplyReady = (async () => {
          ${setup}
        })();`;
    },
    transformIndexHtml() {
      if (!motionCanvas) return [{tag: 'script', attrs: {type: 'module', src: modulePath}}];
    },
    configureServer(server) {
      if (!motionCanvas) return;
      server.middlewares.use('/__shrimply/', (req, res, next) => {
        if (req.url.split('?')[0] !== '/') return next();
        res.setHeader('Content-Type', 'text/html; charset=utf-8');
        res.end(`<!doctype html><style>body{margin:0;overflow:hidden}</style>
          <script type="module" src="${modulePath}"></script>`);
      });
    },
  };
}
