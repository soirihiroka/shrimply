import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

function parseArgs(argv) {
  const args = {};
  for (let i = 0; i < argv.length; i++) {
    const key = argv[i];
    if (key.startsWith('--') && i + 1 < argv.length) {
      args[key.slice(2)] = argv[++i];
    }
  }
  return args;
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const root = args.root;
  const entry = args.entry;
  const apiUrl = args.api;
  const token = args.token;
  const readyFile = args['ready-file'];
  const harnessFile = args['harness-file'];
  if (!root || !entry || !apiUrl || !token || !readyFile || !harnessFile) {
    throw new Error('Missing required Motion Canvas worker arguments');
  }

  const pkgJson = path.join(root, 'package.json');
  const requireFromProject = createRequire(pkgJson);
  let viteEntry;
  try {
    const vitePkgPath = requireFromProject.resolve('vite/package.json');
    const viteDir = path.dirname(vitePkgPath);
    const vitePkg = JSON.parse(fs.readFileSync(vitePkgPath, 'utf8'));
    const esmRel =
      vitePkg.exports?.['.']?.import?.default ||
      vitePkg.exports?.['.']?.import ||
      vitePkg.module;
    viteEntry = esmRel
      ? path.resolve(viteDir, esmRel)
      : requireFromProject.resolve('vite');
  } catch (error) {
    throw new Error(
      `Could not resolve "vite" from ${root}. Run npm/pnpm/bun install in the Motion Canvas project first: ${error.message}`,
    );
  }
  const viteMod = await import(pathToFileURL(viteEntry).href);
  const createServer = viteMod.createServer ?? viteMod.default?.createServer;
  if (typeof createServer !== 'function') {
    throw new Error('Resolved vite module does not export createServer');
  }
  const harnessTemplate = fs.readFileSync(harnessFile, 'utf8');
  const entrySpec = entry.startsWith('/') ? entry : `/${entry}`;

  const virtualId = '/__shrimply_mc_harness.mjs';
  const resolvedVirtualId = '\0__shrimply_mc_harness.mjs';
  const harnessSource = [
    `import project from ${JSON.stringify(`${entrySpec}?project`)};`,
    `import { Renderer, PlaybackState, Vector2 } from '@motion-canvas/core';`,
    `const __SHRIMPLY_API__ = ${JSON.stringify(apiUrl)};`,
    `const __SHRIMPLY_TOKEN__ = ${JSON.stringify(token)};`,
    harnessTemplate,
  ].join('\n');

  const shrimplyPlugin = {
    name: 'shrimply-motion-canvas-harness',
    enforce: 'pre',
    resolveId(id) {
      if (id === virtualId || id === resolvedVirtualId) {
        return resolvedVirtualId;
      }
      return null;
    },
    load(id) {
      if (id === resolvedVirtualId) {
        return harnessSource;
      }
      return null;
    },
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        const rawUrl = req.url || '';
        const pathname = rawUrl.split('?')[0];
        if (pathname !== '/__shrimply_mc') {
          next();
          return;
        }
        try {
          const html = await server.transformIndexHtml(
            rawUrl,
            `<!doctype html>
<html>
  <head><meta charset="utf-8" /></head>
  <body style="margin:0;padding:0;background:transparent;overflow:hidden">
    <script type="module" src="${virtualId}"></script>
  </body>
</html>`,
          );
          res.statusCode = 200;
          res.setHeader('Content-Type', 'text/html; charset=utf-8');
          res.setHeader('Cache-Control', 'no-store');
          res.end(html);
        } catch (error) {
          res.statusCode = 500;
          res.setHeader('Content-Type', 'text/plain; charset=utf-8');
          res.end(String(error?.stack || error));
        }
      });
    },
  };

  const server = await createServer({
    root,
    plugins: [shrimplyPlugin],
    server: {
      host: '127.0.0.1',
      port: 0,
      strictPort: false,
      hmr: false,
      open: false,
    },
    clearScreen: false,
    logLevel: 'error',
  });

  await server.listen();
  const address = server.httpServer?.address();
  if (!address || typeof address === 'string') {
    throw new Error('Vite server did not bind a TCP port');
  }
  const url = `http://127.0.0.1:${address.port}/__shrimply_mc`;
  const tmpFile = `${readyFile}.tmp`;
  fs.writeFileSync(tmpFile, JSON.stringify({ url }), 'utf8');
  fs.renameSync(tmpFile, readyFile);

  const shutdown = async () => {
    try {
      await server.close();
    } catch (_) {
      // ignore close errors during teardown
    }
    process.exit(0);
  };
  process.on('SIGTERM', shutdown);
  process.on('SIGINT', shutdown);
}

main().catch(error => {
  process.stderr.write(`${error?.stack || error}\n`);
  process.exit(1);
});
