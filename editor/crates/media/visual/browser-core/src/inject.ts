// Shrimply embeds this expression verbatim. Keep it valid in Chromium too.
(async (target = {scene: '', frame: -1}) => {
  await window.shrimplyReady;
  const api = window.shrimply;
  if (api?.version !== 1 || typeof api.seek !== 'function') {
    throw new Error('Open a Shrimply plugin URL in Web Animation, or use Browser for live pages.');
  }
  if (target.frame >= 0) {
    await api.seek(target);
    return;
  }
  const rate = Math.round(api.fps * 1_000_000);
  if (!Number.isSafeInteger(rate) || rate <= 0) throw new Error('Invalid Web Animation frame rate');
  return {scenes: api.scenes.map(({name, frames}) => ({
    name, frame_count: frames, fps_numerator: rate, fps_denominator: 1_000_000,
  }))};
})
