import { spawn } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import {
  appendFileSync, createReadStream, createWriteStream, existsSync, globSync,
  mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, truncateSync, writeFileSync,
} from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { setTimeout as delay } from 'node:timers/promises';

const env = process.env;
const cacheInputs = ['scope', 'key', 'restore-prefix', 'root', 'paths', 'mode'];
const savedInputs = JSON.parse(env.STATE_cacheInputs ?? 'null');
const input = (name) => (savedInputs?.[name] ?? env['INPUT_' + name.toUpperCase()] ?? '').trim();
const scope = input('scope');
const key = input('key');
const prefix = input('restore-prefix');
const mode = input('mode');
const token = input('token');
const root = resolve(input('root').replace(/^~(?=[\\/]|$)/, homedir()));
const releaseTag = 'ci-build-cache';
const releaseName = 'CI build cache';
const releases = `${env.GITHUB_API_URL}/repos/${env.GITHUB_REPOSITORY}/releases`;
const partSize = 1900 * 1024 * 1024;
const staleIncompleteAgeMs = 60 * 60 * 1000;
const transientConnectionErrors = new Set([
  'ECONNRESET', 'ECONNREFUSED', 'ENOTFOUND', 'ETIMEDOUT', 'EAI_AGAIN', 'EPIPE',
  'ERR_STREAM_PREMATURE_CLOSE', 'UND_ERR_SOCKET', 'UND_ERR_CLOSED',
  'UND_ERR_CONNECT_TIMEOUT', 'UND_ERR_HEADERS_TIMEOUT', 'UND_ERR_BODY_TIMEOUT',
]);
const isTransientError = (error) => Boolean(
  error?.unavailable
  || transientConnectionErrors.has(error?.code)
  || transientConnectionErrors.has(error?.cause?.code)
  || error?.cause?.errors?.some((inner) => isTransientError(inner)),
);
const hash = (value) => createHash('sha256').update(value).digest('hex');
const keyHash = hash(key);
const prefixHash = prefix && hash(prefix);
const label = Buffer.byteLength(key) <= 240 ? key : `sha256:${keyHash}:${prefixHash}`;
let scratch;

async function request(url, { retry, ...options } = {}) {
  const method = options.method ?? 'GET';
  const retryable = retry ?? (method === 'GET' || method === 'DELETE');
  for (let attempt = 0; ; attempt += 1) {
    let response;
    try {
      response = await fetch(url, {
        ...options,
        headers: {
          Authorization: `Bearer ${token}`,
          Accept: 'application/vnd.github+json',
          'X-GitHub-Api-Version': '2022-11-28',
          ...options.headers,
        },
      });
    } catch (error) {
      if (isTransientError(error)) {
        Object.assign(error, { unavailable: true });
        if (retryable && attempt < 2) {
          await delay(1000 * (attempt + 1));
          continue;
        }
      }
      throw error;
    }
    if (response.ok || (method === 'DELETE' && response.status === 404)) return response;
    const unavailable = response.status === 408 || response.status === 429 || response.status >= 500;
    if (retryable && unavailable && attempt < 2) {
      const retryAfter = Number(response.headers.get('retry-after'));
      await response.body?.cancel().catch(() => {});
      await delay(Number.isFinite(retryAfter) && retryAfter > 0
        ? Math.min(retryAfter * 1000, 30_000)
        : 1000 * (attempt + 1));
      continue;
    }
    const details = await response.json().catch(() => null);
    const message = details?.errors?.[0]?.message || details?.message;
    throw Object.assign(new Error(`${method} ${new URL(url).pathname} returned HTTP ${response.status}${message ? ` (${message})` : ''}`), { status: response.status, unavailable });
  }
}

async function* pages(url) {
  for (let page = 1; ; page += 1) {
    const response = await request(`${url}?per_page=100&page=${page}`);
    yield await response.json();
    if (!response.headers.get('link')?.includes('rel="next"')) return;
  }
}

async function findDraft() {
  for await (const entries of pages(releases)) {
    const draft = entries.find((entry) => entry.draft &&
      (entry.tag_name === releaseTag || entry.name === releaseName));
    if (draft) return draft;
  }
}

async function getDraft(save) {
  const draft = await findDraft();
  if (draft || !save) return draft;
  try {
    const response = await request(releases, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        tag_name: releaseTag,
        name: releaseName,
        draft: true,
        target_commitish: env.GITHUB_SHA,
      }),
    });
    return await response.json();
  } catch (error) {
    const concurrentDraft = await findDraft();
    if (!concurrentDraft) throw error;
    return concurrentDraft;
  }
}

async function listAssets(draft, includeIncomplete = false) {
  const assets = [];
  for await (const entries of pages(`${releases}/${draft.id}/assets`)) {
    assets.push(...(includeIncomplete ? entries : entries.filter((entry) => entry.state === 'uploaded')));
  }
  return assets;
}

function snapshots(assets) {
  return assets
    .filter((asset) => asset.name.startsWith(`${scope}--`) && /\.(?:tar\.zst|json)$/.test(asset.name))
    .map((asset) => ({ asset, key: asset.label, parts: asset.name.endsWith('.json') }))
    .sort((left, right) => right.asset.id - left.asset.id);
}

async function download(asset, destination, append = false) {
  const startSize = append && existsSync(destination) ? statSync(destination).size : 0;
  for (let attempt = 1; ; attempt += 1) {
    try {
      const response = await request(`${releases}/assets/${asset.id}`, {
        retry: false,
        headers: { Accept: 'application/octet-stream' },
      });
      const digest = createHash('sha256');
      const verify = async function* (stream) {
        for await (const bytes of stream) {
          digest.update(bytes);
          yield bytes;
        }
      };
      await pipeline(response.body, verify, createWriteStream(destination, { flags: append ? 'a' : 'w' }));
      if (`sha256:${digest.digest('hex')}` !== asset.digest) {
        throw Object.assign(new Error(`Invalid digest for ${asset.name}`), { unavailable: true });
      }
      return;
    } catch (error) {
      if (existsSync(destination)) truncateSync(destination, startSize);
      const unavailable = isTransientError(error);
      if (!unavailable || attempt === 3) throw Object.assign(error, { unavailable });
      console.log(`Retrying ${asset.name} download after ${error.cause?.code ?? error.code ?? error.message}`);
      await delay(1000 * attempt);
    }
  }
}

async function archiveParts(snapshot, assets) {
  const descriptor = join(scratch, `parts-${snapshot.asset.id}.json`);
  await download(snapshot.asset, descriptor);
  const ids = JSON.parse(readFileSync(descriptor, 'utf8'));
  if (!Array.isArray(ids) || ids.length < 2) throw new Error('Invalid cache part list');
  const partPrefix = snapshot.asset.name.slice(0, -5) + '--part-';
  return ids.map((id) => {
    const part = assets.find((asset) => asset.id === id && asset.name.startsWith(partPrefix));
    if (!part) throw new Error(`Missing cache part ${id}`);
    return part;
  });
}

async function upload(draft, file, name, label = '') {
  const url = new URL(draft.upload_url.split('{')[0]);
  url.search = new URLSearchParams({ name, label });
  const size = statSync(file).size;
  for (let attempt = 1; ; attempt += 1) {
    const body = createReadStream(file);
    try {
      const response = await request(url, {
        method: 'POST',
        headers: {
          'Content-Type': 'application/octet-stream',
          'Content-Length': String(size),
        },
        body,
        duplex: 'half',
      });
      return await response.json();
    } catch (error) {
      body.destroy();
      const unavailable = isTransientError(error);
      if (!unavailable && error.status !== 422) throw error;
      const asset = (await listAssets(draft, true)).find((entry) => entry.name === name);
      if (asset?.state === 'uploaded' && asset.size === size && (asset.label ?? '') === label) return asset;
      if (asset?.state === 'starter') await removeAsset(asset);
      else if (asset || !unavailable) throw error;
      if (attempt === 3) throw Object.assign(error, { unavailable });
      console.log(`Retrying ${name} upload after ${error.cause?.code ?? error.code ?? error.message}`);
      await delay(1000 * attempt);
    }
  }
}

async function removeAsset(asset) {
  await request(`${releases}/assets/${asset.id}`, { method: 'DELETE' });
}

const earlyCloseErrors = new Set(['EPIPE', 'EOF', 'ECONNRESET', 'ERR_STREAM_PREMATURE_CLOSE']);

async function runArchive(sourceCommand, destinationCommand, allowTrailingInput = false) {
  const source = spawn(...sourceCommand, { cwd: root, stdio: ['ignore', 'pipe', 'inherit'] });
  const destination = spawn(...destinationCommand, { cwd: root, stdio: ['pipe', 'inherit', 'inherit'] });
  let sourceError = null;
  let destinationError = null;
  let pipeError = null;
  let killedSource = false;
  let killedDestination = false;
  const stopSource = () => {
    killedSource = true;
    source.stdout.unpipe(destination.stdin);
    source.stdout.destroy();
    source.kill();
  };
  const stopDestination = () => {
    killedDestination = true;
    destination.stdin.destroy();
    destination.kill();
  };
  const complete = (child) => new Promise((resolve) => {
    let settled = false;
    const finish = (error) => {
      if (settled) return;
      settled = true;
      resolve(error);
    };
    child.once('error', finish);
    child.once('close', (code, signal) => finish(
      code === 0 ? null : new Error(`${child.spawnfile} exited with ${signal ? `signal ${signal}` : `code ${code}`}`),
    ));
  });
  const sourceDone = complete(source).then((error) => {
    sourceError = error;
    if (error && !killedSource) stopDestination();
  });
  const destinationDone = complete(destination).then((error) => {
    destinationError = error;
    if (error && !killedDestination) stopSource();
  });
  const onDestinationStop = (error) => {
    if (allowTrailingInput && (!error || earlyCloseErrors.has(error.code))) {
      source.stdout.unpipe(destination.stdin);
      source.stdout.resume();
      return;
    }
    if (!pipeError) pipeError = new Error(error?.message ?? `${destination.spawnfile} closed stdin prematurely`);
    destination.stdin.destroy();
    stopSource();
  };
  destination.stdin.on('error', onDestinationStop);
  destination.stdin.on('close', () => {
    if (!source.stdout.readableEnded) onDestinationStop(null);
  });
  source.stdout.on('error', (error) => {
    if (!pipeError) pipeError = new Error(error.message);
    stopDestination();
  });
  source.stdout.pipe(destination.stdin);
  await Promise.all([sourceDone, destinationDone]);
  const primary = (!killedDestination && destinationError)
    || (!killedSource && sourceError)
    || destinationError
    || sourceError
    || pipeError;
  if (primary) throw primary;
}

async function restore(assets) {
  const entries = snapshots(assets);
  const isExact = (entry) => entry.key === key || entry.key?.startsWith(`sha256:${keyHash}:`);
  const isPrefix = (entry) => Boolean(prefix) && (prefix === '*'
    || entry.key?.startsWith(prefix)
    || (entry.key?.startsWith('sha256:') && entry.key.endsWith(`:${prefixHash}`)));
  const candidates = [
    ...entries.filter(isExact),
    ...entries.filter((entry) => !isExact(entry) && isPrefix(entry)),
  ];
  if (!candidates.length) {
    console.log(`No ${scope} cache for ${key}`);
    return false;
  }

  const archive = join(scratch, 'cache.tar.zst');
  for (const snapshot of candidates) {
    rmSync(archive, { force: true });
    try {
      const parts = snapshot.parts ? await archiveParts(snapshot, assets) : [snapshot.asset];
      for (const part of parts) await download(part, archive, true);
    } catch (error) {
      console.log(`::warning::Could not download ${scope} cache ${snapshot.asset.name}: ${error.message}`);
      continue;
    }
    const rootExisted = existsSync(root);
    mkdirSync(root, { recursive: true });
    try {
      await runArchive(['zstd', ['-qdc', archive]], ['tar', ['-xf', '-']], true);
    } catch (error) {
      if (!rootExisted) rmSync(root, { recursive: true, force: true });
      console.log(`::warning::Could not extract ${scope} cache ${snapshot.asset.name}: ${error.message}`);
      continue;
    }
    console.log(`Restored ${scope} cache ${snapshot.key} (${statSync(archive).size} bytes)`);
    return isExact(snapshot);
  }
  return false;
}

async function save(draft, allAssets, listedAt) {
  const assets = allAssets.filter((asset) => asset.state === 'uploaded');
  const entries = snapshots(assets);

  const paths = [...new Set(input('paths').split(/\r?\n/).map((path) => path.trim()).filter(Boolean)
    .flatMap((pattern) => globSync(pattern, { cwd: root }))
    .map((path) => path.replaceAll('\\', '/')))];
  if (!paths.length) {
    console.log(`No files found for ${scope} cache`);
    return;
  }
  const archive = join(scratch, 'cache.tar.zst');
  await runArchive(['tar', ['-cf', '-', '--', ...paths]], ['zstd', ['-qT0', '-o', archive, '-']]);
  const size = statSync(archive).size;
  const stem = `${scope}--${keyHash.slice(0, 24)}-${env.GITHUB_RUN_ID}-${env.GITHUB_RUN_ATTEMPT}-${randomUUID()}`;
  const uploaded = [];
  let manifestAttempted = false;
  try {
    if (size < 2 * 1024 * 1024 * 1024) {
      await upload(draft, archive, `${stem}.tar.zst`, label);
    } else {
      const part = join(scratch, 'part.zst');
      for (let start = 0; start < size; start += partSize) {
        const end = Math.min(start + partSize, size);
        await pipeline(createReadStream(archive, { start, end: end - 1 }), createWriteStream(part));
        uploaded.push(await upload(draft, part, `${stem}--part-${uploaded.length}.zst`));
      }
      writeFileSync(part, JSON.stringify(uploaded.map((asset) => asset.id)));
      manifestAttempted = true;
      await upload(draft, part, `${stem}.json`, label);
    }
  } catch (error) {
    if (!uploaded.length) throw error;
    // Preserve parts if the manifest may have been committed.
    const current = manifestAttempted ? await listAssets(draft).catch(() => null) : [];
    if (!current?.some((asset) => asset.name === `${stem}.json`)) {
      if (current) await Promise.allSettled(uploaded.map(removeAsset));
      throw error;
    }
  }
  console.log(`Saved ${scope} cache ${key} (${size} bytes)`);

  const prunedIds = new Set();
  for (const older of entries.slice(1)) {
    try {
      const parts = older.parts
        ? assets.filter((asset) => asset.name.startsWith(`${older.asset.name.slice(0, -5)}--part-`))
        : [];
      await removeAsset(older.asset);
      prunedIds.add(older.asset.id);
      for (const part of parts) {
        await removeAsset(part);
        prunedIds.add(part.id);
      }
    } catch (error) {
      console.log(`::warning::Could not prune ${older.asset.name}: ${error.message}`);
    }
  }

  const manifestNames = new Set(assets.filter((asset) => asset.name.endsWith('.json')).map((asset) => asset.name));
  const stemActivity = new Map();
  for (const asset of allAssets) {
    const partMatch = /^(.+)--part-\d+\.zst$/.exec(asset.name);
    if (!partMatch) continue;
    const updatedAt = Date.parse(asset.updated_at ?? asset.created_at ?? '');
    if (Number.isFinite(updatedAt)) {
      stemActivity.set(partMatch[1], Math.max(stemActivity.get(partMatch[1]) ?? -Infinity, updatedAt));
    }
  }
  for (const asset of allAssets) {
    if (prunedIds.has(asset.id) || !asset.name.startsWith(`${scope}--`)) continue;
    const partMatch = /^(.+)--part-\d+\.zst$/.exec(asset.name);
    if (asset.state !== 'starter' && (!partMatch || manifestNames.has(`${partMatch[1]}.json`))) continue;
    const updatedAt = partMatch
      ? stemActivity.get(partMatch[1])
      : Date.parse(asset.updated_at ?? asset.created_at ?? '');
    if (!Number.isFinite(updatedAt) || listedAt - updatedAt <= staleIncompleteAgeMs) continue;
    try {
      await removeAsset(asset);
    } catch (error) {
      console.log(`::warning::Could not prune stale ${asset.name}: ${error.message}`);
    }
  }
}

async function main() {
  const phase = env.STATE_cachePhase;
  if (phase === 'skip') return;
  if (!/^[A-Za-z0-9.-]+$/.test(scope) || !key || !['cache', 'restore', 'save'].includes(mode)) {
    throw new Error('Invalid release cache scope, key, or mode');
  }
  const saving = phase === 'save' || mode === 'save';
  const reportRestore = (hit) => {
    appendFileSync(env.GITHUB_OUTPUT, `cache-hit=${hit}\ncache-primary-key=${key}\n`);
  };
  const isPullRequest = env.GITHUB_EVENT_NAME?.startsWith('pull_request');
  let allowPrRestore = false;
  if (isPullRequest && !saving && env.GITHUB_REPOSITORY && env.GITHUB_EVENT_PATH) {
    try {
      const event = JSON.parse(readFileSync(env.GITHUB_EVENT_PATH, 'utf8'));
      allowPrRestore = event.pull_request?.head?.repo?.full_name === env.GITHUB_REPOSITORY;
    } catch {}
  }
  if (isPullRequest && !allowPrRestore) {
    if (!saving) reportRestore(false);
    appendFileSync(env.GITHUB_STATE, 'cachePhase=skip\n');
    return;
  }
  scratch = mkdtempSync(join(env.RUNNER_TEMP, 'release-cache-'));
  let hit = false;
  let unavailable = false;
  try {
    const draft = await getDraft(saving);
    const listedAt = Date.now();
    const assets = draft ? await listAssets(draft, saving) : [];
    if (saving) await save(draft, assets, listedAt);
    else if (draft) hit = await restore(assets);
  } catch (error) {
    if (mode === 'save' || !error.unavailable) throw error;
    unavailable = true;
    console.log(`::warning::Release cache ${scope} is unavailable: ${error.message}`);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  if (!saving) reportRestore(hit);
  if (!phase) {
    const saveAfterBuild = !saving && !hit && !unavailable && mode === 'cache' && !isPullRequest;
    const state = saveAfterBuild
      ? `cacheInputs=${JSON.stringify(Object.fromEntries(cacheInputs.map((name) => [name, input(name)])))}\n`
      : '';
    appendFileSync(env.GITHUB_STATE, `cachePhase=${saveAfterBuild ? 'save' : 'skip'}\n${state}`);
  }
}

try {
  await main();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
