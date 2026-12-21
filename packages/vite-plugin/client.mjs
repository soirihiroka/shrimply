// Freeze the document's animation clock only in a timeline capture tab.
function seekAnimations({time}) {
  for (const animation of document.getAnimations()) {
    animation.pause();
    animation.currentTime = time * 1000;
  }
}

export function install({duration, fps = 60, seek = seekAnimations, scenes}) {
  if (!scenes) {
    if (!Number.isFinite(duration) || duration <= 0) {
      throw new Error('Shrimply needs a positive duration in seconds');
    }
    scenes = [{name: 'Page', frames: Math.ceil(duration * fps)}];
  }
  if (!Number.isFinite(fps) || fps <= 0 || typeof seek !== 'function' ||
      !scenes.length || scenes.some(s => !s.name || !Number.isSafeInteger(s.frames) || s.frames < 1) ||
      new Set(scenes.map(s => s.name)).size !== scenes.length) {
    throw new Error('Invalid Shrimply frame rate, seek callback or scenes');
  }
  window.shrimply = {
    version: 1, fps, scenes,
    async seek({scene, frame}) {
      await seek({scene, frame, fps, time: frame / fps, width: innerWidth, height: innerHeight});
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => resolve()));
    },
  };
}
