export const editorInset = 12;
export const editorRowHeight = 22;
export const playIcon = "M2 2.5v11c0 1.5 1.27 1.49 1.27 1.49h.13c.25 0 .49-.05.7-.17l9.8-5.6c.43-.24.65-.73.65-1.22s-.22-.98-.65-1.22l-9.8-5.6A1.4 1.4 0 0 0 3.4 1h-.13S2 1 2 2.5Z";
export const pauseIcon = "M3 1h3a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1ZM10 1h3a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1Z";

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
      <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="${playIcon}"/></svg>
      <span>Preview</span>
    </button>
    <div class="ebi-playbar" role="group" aria-label="Playback controls" aria-hidden="true" tabindex="-1">
      <button type="button" data-playback aria-label="Pause" title="Pause" hidden>
        <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="${pauseIcon}"/></svg>
      </button>
      <input class="ebi-timeline" type="range" min="0" step="any" value="0" aria-label="Animation position" hidden>
      <div class="ebi-pages" hidden>
        <button type="button" data-previous aria-label="Previous page">
          <svg viewBox="0 0 20 20" aria-hidden="true"><path d="m12 5-5 5 5 5"/></svg>
        </button>
        <span data-page aria-live="polite"></span>
        <button type="button" data-next aria-label="Next page">
          <svg viewBox="0 0 20 20" aria-hidden="true"><path d="m8 5 5 5-5 5"/></svg>
        </button>
        <button type="button" data-fullscreen aria-label="Fullscreen">
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <path d="M3 7V3h4m6 0h4v4m0 6v4h-4M7 17H3v-4"/>
            <path d="M3 7h4V3m6 0v4h4m0 6h-4v4m-6 0v-4H3"/>
          </svg>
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

