import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  appendFileSync, createReadStream, createWriteStream, globSync, mkdirSync,
  mkdtempSync, readFileSync, rmSync, statSync, writeFileSync,
} from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { pipeline } from 'node:stream/promises';

const env = process.env;
const input = (name) => (env['INPUT_' + name.toUpperCase()] ?? '').trim();
const scope = input('scope');
const seedScope = {
  'flatpak-dep': 'native',
  'flatpak-cargo-sources': 'sources',
  'flatpak-cargo-target': 'target',
}[scope];
const key = input('key');
const prefix = input('restore-prefix');
const mode = input('mode');
const token = input('token');
const root = resolve(input('root').replace(/^~(?=[\\/]|$)/, homedir()));
const releaseTag = 'ci-build-cache';
const releaseName = 'CI build cache';
const releases = `${env.GITHUB_API_URL}/repos/${env.GITHUB_REPOSITORY}/releases`;
const partSize = 1900 * 1024 * 1024;
let scratch;

async function request(url, options = {}) {
  const response = await fetch(url, {
    ...options,
    headers: {
      Authorization: `Bearer ${token}`,
      Accept: 'application/vnd.github+json',
      'X-GitHub-Api-Version': '2022-11-28',
      ...options.headers,
    },
  });
  if (!response.ok) {
    if (options.method === 'DELETE' && response.status === 404) return response;
    throw new Error(`${options.method ?? 'GET'} ${new URL(url).pathname} returned HTTP ${response.status}`);
  }
  return response;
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

async function listAssets(draft) {
  const assets = [];
  for await (const entries of pages(`${releases}/${draft.id}/assets`)) {
    assets.push(...entries.filter((entry) => entry.state === 'uploaded'));
  }
  return assets;
}

function snapshots(assets) {
  const entries = [];
  for (const asset of assets) {
    const namespaced = asset.name.startsWith(`${scope}--`) ||
      (seedScope && asset.name.startsWith(`${seedScope}--`));
    if (namespaced && /\.(?:tar\.zst|json)$/.test(asset.name)) {
      entries.push({ asset, key: asset.label, parts: asset.name.endsWith('.json') });
    } else if (seedScope && asset.name.startsWith(`${seedScope}-`) && asset.name.endsWith('.tar.zst')) {
      entries.push({ asset, key: asset.name.slice(seedScope.length + 1, -8), parts: false });
    }
  }
  return entries.sort((left, right) => right.asset.id - left.asset.id);
}

async function download(asset, destination, append = false) {
  const response = await request(`${releases}/assets/${asset.id}`, {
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
    throw new Error(`Invalid digest for ${asset.name}`);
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
  const response = await request(url, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/octet-stream',
      'Content-Length': String(statSync(file).size),
    },
    body: createReadStream(file),
    duplex: 'half',
  });
  return await response.json();
}

async function removeAsset(asset) {
  await request(`${releases}/assets/${asset.id}`, { method: 'DELETE' });
}

async function runArchive(sourceCommand, destinationCommand) {
  const source = spawn(...sourceCommand, { cwd: root, stdio: ['ignore', 'pipe', 'inherit'] });
  const destination = spawn(...destinationCommand, { cwd: root, stdio: ['pipe', 'inherit', 'inherit'] });
  const complete = (child) => new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('close', (code) => {
      if (code === 0) resolve();
      else reject(new Error(`${child.spawnfile} exited with code ${code}`));
    });
  });
  const results = await Promise.allSettled([
    complete(source), complete(destination), pipeline(source.stdout, destination.stdin),
  ]);
  const failure = results.find((result) => result.status === 'rejected');
  if (failure) throw failure.reason;
}

async function restore(assets) {
  const entries = snapshots(assets);
  const snapshot = entries.find((entry) => entry.key === key) ??
    (prefix && entries.find((entry) => prefix === '*' || entry.key?.startsWith(prefix)));
  if (!snapshot) {
    console.log(`No ${scope} cache for ${key}`);
    return false;
  }

  const archive = join(scratch, 'cache.tar.zst');
  try {
    const parts = snapshot.parts ? await archiveParts(snapshot, assets) : [snapshot.asset];
    for (const part of parts) await download(part, archive, true);
  } catch (error) {
    console.log(`::warning::Could not download ${scope} cache: ${error.message}`);
    return false;
  }
  mkdirSync(root, { recursive: true });
  await runArchive(['zstd', ['-qdc', archive]], ['tar', ['-xf', '-']]);
  console.log(`Restored ${scope} cache ${snapshot.key} (${statSync(archive).size} bytes)`);
  return snapshot.key;
}

async function save(draft, assets) {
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
  const digest = createHash('sha256').update(key).digest('hex').slice(0, 24);
  const stem = `${scope}--${digest}-${env.GITHUB_RUN_ID}-${env.GITHUB_RUN_ATTEMPT}`;
  const uploaded = [];
  try {
    if (size < 2 * 1024 * 1024 * 1024) {
      await upload(draft, archive, `${stem}.tar.zst`, key);
    } else {
      const part = join(scratch, 'part.zst');
      for (let start = 0; start < size; start += partSize) {
        const end = Math.min(start + partSize, size);
        await pipeline(createReadStream(archive, { start, end: end - 1 }), createWriteStream(part));
        uploaded.push(await upload(draft, part, `${stem}--part-${uploaded.length}.zst`));
      }
      writeFileSync(part, JSON.stringify(uploaded.map((asset) => asset.id)));
      await upload(draft, part, `${stem}.json`, key);
    }
  } catch (error) {
    const saved = snapshots(await listAssets(draft)).some((entry) => entry.asset.name === `${stem}.json`);
    if (!saved) {
      await Promise.allSettled(uploaded.map(removeAsset));
      throw error;
    }
  }
  console.log(`Saved ${scope} cache ${key} (${size} bytes)`);

  for (const older of entries.slice(1)) {
    try {
      const parts = older.parts ? await archiveParts(older, assets) : [];
      await removeAsset(older.asset);
      for (const part of parts) await removeAsset(part);
    } catch (error) {
      console.log(`::warning::Could not prune ${older.asset.name}: ${error.message}`);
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
  const reportRestore = (restored) => {
    appendFileSync(env.GITHUB_OUTPUT, `cache-hit=${restored === key}\ncache-restored=${Boolean(restored)}\ncache-primary-key=${key}\n`);
  };
  if (env.GITHUB_EVENT_NAME?.startsWith('pull_request')) {
    if (!saving) reportRestore(false);
    appendFileSync(env.GITHUB_STATE, 'cachePhase=skip\n');
    return;
  }
  scratch = mkdtempSync(join(env.RUNNER_TEMP, 'release-cache-'));
  let restored = false;
  try {
    const draft = await getDraft(saving);
    const assets = draft ? await listAssets(draft) : [];
    if (saving) await save(draft, assets);
    else if (draft) restored = await restore(assets);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  if (!saving) reportRestore(restored);
  if (!phase) appendFileSync(env.GITHUB_STATE, `cachePhase=${!saving && restored !== key && mode === 'cache' ? 'save' : 'skip'}\n`);
}

try {
  await main();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
