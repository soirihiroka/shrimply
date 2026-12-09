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
