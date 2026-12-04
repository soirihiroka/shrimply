export const editorInset = 12;
export const editorRowHeight = 22;
export const playIcon = "M2 2.5v11c0 1.5 1.27 1.49 1.27 1.49h.13c.25 0 .49-.05.7-.17l9.8-5.6c.43-.24.65-.73.65-1.22s-.22-.98-.65-1.22l-9.8-5.6A1.4 1.4 0 0 0 3.4 1h-.13S2 1 2 2.5Z";
export const pauseIcon = "M3 1h3a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1ZM10 1h3a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1Z";

export function editorHeight(rows: number) {
  return 2 * editorInset + Math.min(20, Math.max(5, rows)) * editorRowHeight;
}

export const previewWidth = 640;
export const previewHeight = 360;

export function previewMarkup() {
  return `
  <div class="ebi-preview">
    <canvas data-preview width="${previewWidth}" height="${previewHeight}" role="img" aria-label="Ebi animation preview"></canvas>
    <svg class="ebi-spinner" viewBox="0 0 32 32" width="32" height="32" role="progressbar" aria-label="Loading preview">
      <circle cx="16" cy="16" r="14" opacity=".15"/>
      <circle cx="16" cy="16" r="14" pathLength="100"/>
    </svg>
    <output class="ebi-preview-status" role="status"></output>
  </div>
  <div class="ebi-playbar" role="group" aria-label="Playback controls" tabindex="-1">
    <button type="button" data-playback aria-label="Pause" title="Pause" hidden>
      <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="${pauseIcon}"/></svg>
    </button>
    <input class="ebi-timeline" type="range" min="0" step="any" value="0" aria-label="Animation position" hidden>
  </div>`;
}

export function playgroundMarkup(source: string) {
  const height = editorHeight(source.split("\n").length);
  return `
  <div class="ebi-preview-slot" hidden></div>
  <div class="ebi-editor" style="--ebi-editor-height:${height}px">
    <div class="ebi-editor-scroll" tabindex="-1">
      <div class="ebi-editor-viewport">
        <canvas tabindex="0" role="textbox" aria-label="Source" aria-multiline="true" inert></canvas>
        ${["horizontal", "vertical"].map(axis => `
        <div class="ebi-scrollbar ebi-scrollbar-${axis}" hidden>
          <span aria-hidden="true"></span>
          <input type="range" min="0" step="any" aria-label="Scroll source ${axis === "horizontal" ? "horizontally" : "vertically"}" aria-orientation="${axis}">
        </div>`).join("")}
      </div>
    </div>
    <div class="ebi-hover" role="tooltip" hidden></div>
    <div class="ebi-completions" aria-label="Completions" hidden></div>
  </div>
  <div class="ebi-example-controls" hidden>
    <button class="ebi-preview-toggle" type="button" aria-pressed="false" hidden>Preview</button>
  </div>
  <section class="ebi-reflection" aria-label="Reflected inputs" hidden>
    <h3>Reflected inputs</h3>
    <p>Enter JSON values or clear a field to use its default.</p>
    <div></div>
  </section>
  <output class="ebi-evaluation-status" role="status"></output>
  <section class="ebi-result" aria-label="Result" hidden>
    <h3>Result</h3>
    <div class="ebi-result-content"></div>
  </section>`;
}
