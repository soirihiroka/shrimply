import "./language-picker";
import { addCodeBlockCopy } from "../editor/crates/ebi/web/code-copy";
import "./header";

addCodeBlockCopy(document);

const platform = (navigator as Navigator & { userAgentData?: { platform: string } }).userAgentData?.platform || navigator.userAgent;
const ios = /iPhone|iPad|iPod|iOS/i.test(platform) || (/Mac/i.test(platform) && navigator.maxTouchPoints > 1);
const system = ([
  [ios, "ios"],
  [/Android/i.test(platform), "android"],
  [/Windows/i.test(platform), "windows"],
  [/Mac/i.test(platform), "macos"],
  [/Linux/i.test(platform) && !/CrOS|Chrome OS/i.test(platform), "linux"],
] as const).find(([matches]) => matches)?.[1];

const selected = document.querySelector<HTMLInputElement>("#install-" + system);
if (selected) selected.checked = true;

const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

const rawCard = document.querySelector<HTMLElement>(".bento-raw");
const rawVideo = rawCard?.querySelector<HTMLVideoElement>(".bento-bg-video");
if (rawCard && rawVideo) {
  let reverseFrame = 0;
  let lastFrame = 0;
  let reverseTime = 0;
  const stopReverse = () => {
    if (!reverseFrame) return;
    cancelAnimationFrame(reverseFrame);
    reverseFrame = 0;
  };
  const stepReverse = (now: number) => {
    if (reducedMotion.matches) {
      reverseFrame = 0;
      return;
    }
    const dt = lastFrame ? Math.min(Math.max(0, (now - lastFrame) / 1000), 0.1) : 0;
    lastFrame = now;
    reverseTime = Math.max(0, reverseTime - dt);
    if (reverseTime <= 0.001) {
      rawVideo.currentTime = 0;
      reverseFrame = 0;
      return;
    }
    if (!rawVideo.seeking) rawVideo.currentTime = reverseTime;
    reverseFrame = requestAnimationFrame(stepReverse);
  };
  rawCard.addEventListener("pointerenter", (event) => {
    if (event.pointerType === "touch" || reducedMotion.matches) return;
    stopReverse();
    rawVideo.play().catch(() => {});
  });
  rawCard.addEventListener("pointerleave", (event) => {
    if (event.pointerType === "touch") return;
    rawVideo.pause();
    if (reducedMotion.matches || rawVideo.currentTime <= 0.001) return;
    stopReverse();
    lastFrame = 0;
    reverseTime = rawVideo.currentTime;
    reverseFrame = requestAnimationFrame(stepReverse);
  });
  reducedMotion.addEventListener("change", () => {
    if (!reducedMotion.matches) return;
    stopReverse();
    rawVideo.pause();
  });
}

const tracks = document.querySelector<HTMLElement>(".bento-tracks");
const playhead = tracks?.querySelector<HTMLElement>(".bento-playhead");
const lane = tracks?.querySelector<HTMLElement>(".bento-lane");
if (playhead && lane) {
  const scrub = (clientX: number) => {
    const { left, width } = lane.getBoundingClientRect();
    if (!width) return;
    const ratio = Math.max(0, Math.min(1, (clientX - left) / width));
    playhead.style.setProperty("--playhead", ratio.toFixed(4));
  };
  playhead.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    playhead.dataset.dragging = "";
    playhead.setPointerCapture(event.pointerId);
    scrub(event.clientX);
  });
  playhead.addEventListener("pointermove", (event) => {
    if (playhead.hasPointerCapture(event.pointerId)) scrub(event.clientX);
  });
  playhead.addEventListener("lostpointercapture", () => {
    delete playhead.dataset.dragging;
  });
}

const openStage = document.querySelector<HTMLButtonElement>(".bento-open-stage");
if (openStage) {
  const updateMotion = () => { openStage.disabled = reducedMotion.matches; };
  updateMotion();
  reducedMotion.addEventListener("change", updateMotion);
  openStage.addEventListener("click", () => {
    if (reducedMotion.matches) return;
    openStage.querySelector(".bento-open-disc")?.animate(
      { transform: ["rotate(0turn)", "rotate(1turn)"] },
      { duration: 850, easing: "cubic-bezier(.45, 0, .15, 1)", composite: "add" },
    );
  });
}
