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

function previewMarkup() {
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
  </div>
  <div class="ebi-webgl-warning" role="status" hidden>
    <strong>WebGL 2 fallback</strong> Some effects may look different or require WebGPU.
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
    ${highlighted === undefined ? "" : copyCodeMarkup}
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

