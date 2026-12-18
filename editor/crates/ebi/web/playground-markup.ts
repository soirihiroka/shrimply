import previous from "../../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/go-previous-symbolic.svg" with { type: "text" };
import next from "../../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/go-next-symbolic.svg" with { type: "text" };
import fullscreen from "../../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/view-fullscreen-symbolic.svg" with { type: "text" };
import restore from "../../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/view-restore-symbolic.svg" with { type: "text" };
import play from "../../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/media-playback-start-symbolic.svg" with { type: "text" };
import pause from "../../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/media-playback-pause-symbolic.svg" with { type: "text" };

export const editorInset = 12;
export const editorRowHeight = 22;

function icon(svg: string) {
  return svg.replace("<svg ", '<svg aria-hidden="true" ').replaceAll("#2e3436", "currentColor");
}

export function editorHeight(rows: number) {
  return 2 * editorInset + Math.min(20, Math.max(5, rows)) * editorRowHeight;
}

export const previewWidth = 640;
export const previewHeight = 360;

export function previewMarkup() {
  return `
  <div class="ebi-preview" tabindex="-1">
    <canvas data-preview width="${previewWidth}" height="${previewHeight}" role="img" aria-label="Ebi animation preview"></canvas>
    <div class="ebi-loading">
      <svg class="ebi-spinner" viewBox="0 0 32 32" width="32" height="32" aria-hidden="true">
        <circle cx="16" cy="16" r="14" opacity=".15"/>
        <circle cx="16" cy="16" r="14" pathLength="100"/>
      </svg>
      <span class="ebi-loading-stage" role="status">Loading Ebi…</span>
    </div>
    <button type="button" class="ebi-preview-activate" data-activate-preview>
      ${icon(play)}
      <span>Preview</span>
    </button>
    <div class="ebi-playbar" role="group" aria-label="Playback controls" aria-hidden="true" tabindex="-1">
      <button type="button" data-playback aria-label="Pause" title="Pause" hidden>
        ${icon(pause)}${icon(play)}
      </button>
      <input class="ebi-timeline" type="range" min="0" step="any" value="0" aria-label="Animation position" hidden>
      <div class="ebi-pages" hidden>
        <button type="button" data-previous aria-label="Previous page">
          ${icon(previous)}
        </button>
        <span data-page aria-live="polite"></span>
        <button type="button" data-next aria-label="Next page">
          ${icon(next)}
        </button>
        <button type="button" data-fullscreen aria-label="Fullscreen">
          ${icon(fullscreen)}${icon(restore)}
        </button>
      </div>
    </div>
    <output class="ebi-preview-status" role="status"></output>
  </div>`;
}


export function webglWarningMarkup() {
  return `<div class="ebi-webgl-warning" role="status" tabindex="0" aria-label="WebGL 2 fallback: Some effects may look different or require WebGPU." hidden>
    <svg class="ebi-webgl-warning-icon" width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M7.90625.09375C7.378906.066406 6.867188.375 6.46875 1.0625l-6.25 11.59375C-.316406 13.621094.265625 15 1.3125 15h13.15625c.980469 0 1.902344-1.160156 1.21875-2.34375L9.375 1.125C8.976562.480469 8.433594.121094 7.90625.09375M9 4v5c.007812.527344-.472656 1-1 1s-1.007812-.472656-1-1V4zm-1 7c.550781 0 1 .449219 1 1s-.449219 1-1 1-1-.449219-1-1 .449219-1 1-1m0 0"/></svg>
    <div class="ebi-webgl-warning-popover" role="tooltip"><strong>WebGL 2 fallback</strong><span>Some effects may look different or require WebGPU.</span></div>
  </div>`;
}

export type PlaygroundMode = "expression" | "animation";

export function playgroundMarkup(source: string, mode: PlaygroundMode, {
  highlighted, active = true,
}: { highlighted?: string; active?: boolean; } = {}) {
  const height = editorHeight(source.split("\n").length);
  const preview = mode === "animation";
  return `
  ${preview ? `<div class="ebi-preview-slot" ${active ? "data-loading" : "data-inactive"}>${previewMarkup()}</div>` : ""}
  <div class="ebi-editor" style="--ebi-editor-height:${height}px">
    ${highlighted === undefined ? "" : `<pre class="ebi-editor-fallback" tabindex="0"><code>${highlighted}</code></pre>`}
    <canvas tabindex="0" role="textbox" aria-label="Source" aria-multiline="true" inert${highlighted === undefined ? "" : " hidden"}></canvas>
    <div class="ebi-hover" role="tooltip" hidden></div>
    ${preview || highlighted !== undefined ? `<div class="ebi-editor-actions">${preview ? webglWarningMarkup() : ""}${highlighted === undefined ? "" : copyCodeMarkup}</div>` : ""}
  </div>
  <section class="ebi-reflection" aria-label="Inputs" hidden>
    <header><h3>Inputs</h3><button type="button" disabled>Reset</button></header>
    <div class="ebi-input-list"></div>
  </section>
  <output class="ebi-evaluation-status" role="status"></output>
  ${preview ? "" : `<section class="ebi-result" aria-label="Result" hidden>
    <details class="ebi-result-panel" open>
      <summary><h3>Result <span class="ebi-result-type"></span></h3></summary>
      <div class="ebi-result-view">
        <div class="ebi-result-content"></div>
        <canvas class="ebi-inspector-canvas" aria-hidden="true" hidden></canvas>
      </div>
    </details>
  </section>`}`;
}
import { copyCodeMarkup } from "./code-copy";

