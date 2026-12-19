const ALL_SCENES_NAME = 'All Scenes';

function formatError(error) {
  if (!error) return 'Unknown Motion Canvas error';
  if (typeof error === 'string') return error;
  return error.stack || error.message || String(error);
}

async function reportError(error) {
  try {
    await fetch(
      `${__SHRIMPLY_API__}/error?token=${encodeURIComponent(__SHRIMPLY_TOKEN__)}`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ message: formatError(error) }),
      },
    );
  } catch (_) {
    // Rust session already closed or timed out.
  }
}

window.addEventListener('error', event => {
  reportError(event.error || event.message);
});
window.addEventListener('unhandledrejection', event => {
  reportError(event.reason);
});

function fpsToRational(fps) {
  if (!Number.isFinite(fps) || fps <= 0) {
    return [60, 1];
  }
  const rounded = Math.round(fps);
  if (Math.abs(fps - rounded) < 1e-6) {
    return [rounded, 1];
  }
  const scale = 1000;
  return [Math.max(1, Math.round(fps * scale)), scale];
}

async function run() {
  if (document.fonts && document.fonts.ready) {
    await document.fonts.ready;
  }

  const renderer = new Renderer(project);
  const renderSettings = project.meta.getFullRenderingSettings();
  const fps =
    Number.isFinite(renderSettings.fps) && renderSettings.fps > 0
      ? renderSettings.fps
      : 60;
  const [fpsNumerator, fpsDenominator] = fpsToRational(fps);
  const defaultSize =
    renderSettings.size &&
    renderSettings.size.width > 0 &&
    renderSettings.size.height > 0
      ? renderSettings.size
      : new Vector2(1920, 1080);
  const background = renderSettings.background ?? null;

  let activeSizeKey = `${defaultSize.width}x${defaultSize.height}@1`;
  renderer.stage.configure({
    size: defaultSize,
    resolutionScale: 1,
    colorSpace: 'srgb',
    background,
  });
  renderer.playback.fps = fps;
  renderer.playback.state = PlaybackState.Rendering;
  await renderer.reloadScenes({ size: defaultSize, resolutionScale: 1 });
  await renderer.playback.recalculate();
  await renderer.playback.reset();

  let lastFrame = -1;
  let recalculatedScenes = renderer.playback.onScenesRecalculated.current;
  if (!recalculatedScenes || recalculatedScenes.length === 0) {
    throw new Error('Motion Canvas project contains no scenes');
  }

  const hasSyntheticAllScenes =
    recalculatedScenes.length > 1 &&
    !recalculatedScenes.some(scene => scene.name === ALL_SCENES_NAME);
  const scenesMeta = [];
  if (hasSyntheticAllScenes) {
    scenesMeta.push({
      name: ALL_SCENES_NAME,
      frame_count: Math.max(1, renderer.playback.duration),
      fps_numerator: fpsNumerator,
      fps_denominator: fpsDenominator,
    });
  }
  for (const scene of recalculatedScenes) {
    const count = Math.max(1, scene.lastFrame - scene.firstFrame);
    scenesMeta.push({
      name: scene.name,
      frame_count: count,
      fps_numerator: fpsNumerator,
      fps_denominator: fpsDenominator,
    });
  }

  const readyRes = await fetch(
    `${__SHRIMPLY_API__}/ready?token=${encodeURIComponent(__SHRIMPLY_TOKEN__)}`,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ scenes: scenesMeta }),
    },
  );
  if (!readyRes.ok) {
    throw new Error(`Shrimply rejected Motion Canvas metadata (${readyRes.status})`);
  }

  while (true) {
    const nextRes = await fetch(
      `${__SHRIMPLY_API__}/next?token=${encodeURIComponent(__SHRIMPLY_TOKEN__)}`,
    );
    if (!nextRes.ok) {
      throw new Error(`Shrimply render poll failed (${nextRes.status})`);
    }
    const request = await nextRes.json();
    if (request.kind !== 'render') {
      continue;
    }

    const downsample = Math.max(1, Number(request.downsample) || 1);
    const canvasWidth = Math.max(1, Number(request.canvas_width) || defaultSize.width);
    const canvasHeight = Math.max(1, Number(request.canvas_height) || defaultSize.height);
    const resolutionScale = Math.max(1 / downsample, 1 / canvasWidth, 1 / canvasHeight);
    const sizeKey = `${canvasWidth}x${canvasHeight}@${resolutionScale}`;

    if (sizeKey !== activeSizeKey) {
      const size = new Vector2(canvasWidth, canvasHeight);
      renderer.stage.configure({
        size,
        resolutionScale,
        colorSpace: 'srgb',
        background,
      });
      await renderer.reloadScenes({ size, resolutionScale });
      await renderer.playback.recalculate();
      await renderer.playback.reset();
      recalculatedScenes = renderer.playback.onScenesRecalculated.current;
      lastFrame = -1;
      activeSizeKey = sizeKey;
    }

    let rangeStart = 0;
    let rangeCount = Math.max(1, renderer.playback.duration);
    const isAllScenes =
      !request.scene || (hasSyntheticAllScenes && request.scene === ALL_SCENES_NAME);
    if (!isAllScenes) {
      const found = recalculatedScenes.find(s => s.name === request.scene);
      if (!found) {
        throw new Error(`Motion Canvas scene "${request.scene}" was not found`);
      }
      rangeStart = found.firstFrame;
      rangeCount = Math.max(1, found.lastFrame - found.firstFrame);
    }

    const seconds =
      request.time_denominator > 0
        ? request.time_numerator / request.time_denominator
        : 0;
    const localFrame = Math.max(0, Math.floor(seconds * fps + 1e-9));
    const targetFrame = Math.min(rangeStart + rangeCount - 1, rangeStart + localFrame);

    if (targetFrame !== lastFrame) {
      await renderer.playback.seek(targetFrame);
      lastFrame = renderer.playback.frame;
    }
    if (document.fonts && document.fonts.ready) {
      await document.fonts.ready;
    }
    await renderer.stage.render(
      renderer.playback.currentScene,
      renderer.playback.previousScene,
    );

    const canvas = renderer.stage.finalBuffer;
    const w = canvas.width;
    const h = canvas.height;
    const ctx = canvas.getContext('2d');
    const imageData = ctx.getImageData(0, 0, w, h);

    const postRes = await fetch(
      `${__SHRIMPLY_API__}/frame?token=${encodeURIComponent(__SHRIMPLY_TOKEN__)}&width=${w}&height=${h}`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/octet-stream' },
        body: imageData.data,
      },
    );
    if (!postRes.ok) {
      throw new Error(`Shrimply rejected rendered frame (${postRes.status})`);
    }
  }
}

run().catch(reportError);
