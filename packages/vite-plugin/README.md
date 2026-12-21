# @shrimply/vite-plugin

Connect a web animation to the Shrimply timeline. Shrimply opens a URL in a fresh Chromium profile and waits for each requested frame. You run your own development server. The editor needs a Chromium-based browser and has no Node.js requirement.

Install from a checkout with `npm install -D /path/to/shrimply/packages/vite-plugin` in your Vite project. The plugin runs only during development. Its entry point is ESM and includes TypeScript declarations.

## CSS and Web Animations

In `vite.config.mjs` or `vite.config.mts`:

```js
import {defineConfig} from 'vite';
import shrimply from '@shrimply/vite-plugin';

export default defineConfig({
  plugins: [shrimply({duration: 4, fps: 60})],
});
```

Start Vite as usual. In Shrimply, select **+ → Web Animation** on a video track and enter the page URL, for example `http://localhost:5173/`. The duration is in seconds. The default rate is 60 fps. On seek, the plugin pauses animations returned by `document.getAnimations()` and sets their current time. In a regular tab they continue playing.

Choose **+ → Browser** for a live website. It needs no plugin and runs on its own clock, even when the timeline is paused or moving backward. Web clips capture visuals only. Keep the server available during preview and export. Use **Reload webpage** in the Inspector after changing scenes or restarting the server.

## Custom rendering

Use `shrimply({duration: 4, entry: 'src/seek.ts'})` for canvas, WebGL or a custom animation library. The entry can also be a JavaScript module. Export a function that draws a complete frame, including when the time moves backward. Return a promise if the frame needs asynchronous work.

```ts
import type {Seek} from '@shrimply/vite-plugin';

const seek: Seek = ({time, width}) => {
  const dot = document.querySelector<HTMLElement>('#dot')!;
  dot.style.transform = `translateX(${width * time / 4}px)`;
};
export default seek;
```

The callback receives `{scene, frame, time, fps, width, height}`. Frames are zero-based within the scene. Time is in seconds and dimensions are CSS pixels. For a page outside Vite, import `install` from `@shrimply/vite-plugin/client` and call `install({duration: 4, seek})` or `install({fps: 60, scenes: [{name: 'Intro', frames: 240}], seek})`. For asynchronous setup, assign the initialization promise to `window.shrimplyReady` before the page finishes loading.

## Motion Canvas

Keep your existing Motion Canvas dependencies. In a standard Motion Canvas 3 project with `vite.config.ts`, import the ESM plugin dynamically so the config works with the CommonJS Motion Canvas plugin.

```ts
import motionCanvas from '@motion-canvas/vite-plugin';

export default async () => {
  const {default: shrimply} = await import('@shrimply/vite-plugin');
  return {
    plugins: [shrimply({motionCanvas: 'src/project.ts'}), motionCanvas()],
  };
};
```

Run `npm start` in the Motion Canvas project. Append `/__shrimply/` to the server origin, for example `http://localhost:9000/__shrimply/`, and paste that URL into **Web Animation**. The plugin renders the project canvas at the timeline viewport size. Select a scene in the Inspector. The project supplies the frame rate and duration. The normal Motion Canvas editor stays at its usual URL.

For existing clips from the file-based integration, enter the plugin URL in the Inspector. Shrimply never opens or executes a local TypeScript project.
