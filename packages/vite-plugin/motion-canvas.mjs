// Vite supplies project, Motion Canvas imports and install() in the virtual module.
const renderer = new Renderer(project);
const {fps, background} = project.meta.getFullRenderingSettings();
const playback = renderer.playback;
playback.fps = fps;
playback.state = PlaybackState.Rendering;
let size;
async function configure() {
  size = new Vector2(innerWidth, innerHeight);
  const settings = {size, resolutionScale: 1};
  renderer.stage.configure({...settings, colorSpace: 'srgb', background});
  await renderer.reloadScenes(settings);
  await playback.recalculate();
  await playback.reset();
}
await configure();
document.body.append(renderer.stage.finalBuffer);
const scenes = playback.onScenesRecalculated.current.map(scene => ({
  name: scene.name, frames: Math.max(1, scene.lastFrame - scene.firstFrame),
}));
const all = 'All Scenes';
if (scenes.length > 1 && !scenes.some(s => s.name === all)) {
  scenes.unshift({name: all, frames: playback.duration});
}
install({
  fps, scenes,
  async seek({scene, frame, width, height}) {
    if (size.width !== width || size.height !== height) await configure();
    const selected = playback.onScenesRecalculated.current.find(s => s.name === scene);
    await playback.seek((selected?.firstFrame ?? 0) + frame);
    await renderer.stage.render(playback.currentScene, playback.previousScene);
  },
});
