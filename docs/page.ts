import { createComponent, escape, renderToString, ssr } from "@solidjs/web";
import { posix } from "node:path";
import { highlightCode } from "./highlight";
import { defaultLocale, localeInfo, localePrefix, locales, messages, type LocaleCode } from "./locales";
import { children, pageTree, sections } from "./navigation";

export type Heading = { id: string; title: string; level: number };

type Page = {
  locale: LocaleCode;
  id: string;
  title: string;
  html?: string;
  searchIndex?: string;
  headings: Heading[];
  pages: ReadonlyMap<string, { title: string }>;
  previous?: string;
  next?: string;
};

const origin = "https://shrimply.pages.dev";
const localeFont: Partial<Record<LocaleCode, string>> = {
  ja: "Noto+Sans+JP:wght@400..800",
  "zh-CN": "Noto+Sans+SC:wght@400..800",
  "zh-TW": "Noto+Sans+TC:wght@400..800",
  ko: "Noto+Sans+KR:wght@400..800",
  ar: "Noto+Sans+Arabic:wght@400..800",
  hi: "Noto+Sans+Devanagari:wght@400..800",
};

function webfontStylesheet(locale: LocaleCode) {
  const families = ["Inter:wght@400..800", "JetBrains+Mono:wght@400..700"];
  const scriptFont = localeFont[locale];
  if (scriptFont) families.push(scriptFont);
  return "https://fonts.googleapis.com/css2?" + families.map((f) => "family=" + f).join("&") + "&display=swap";
}
const repository = "https://github.com/soirihiroka/shrimply";
const discussion = "https://yapioca.com/thread/oxB4ibobSf-GU8BdisXgIg/";
const hostedDocsUrl = (path: string) => "/docs/" + path;
const attr = (text: string) => escape(text, true);
const template = (strings: TemplateStringsArray, ...nodes: unknown[]) => ssr([...strings], ...nodes);

async function icon(path: string) {
  let svg = (await Bun.file(new URL(path, import.meta.url)).text())
    .replace(/^<\?xml[^>]*>\s*/, "")
    .replace(/<metadata[\s\S]*?<\/metadata>\s*/g, "")
    .replace(/<defs\b[^>]*>\s*<\/defs>\s*/g, "");
  svg = svg
    .replace(/\s+id="([^"]*)"/g, (match, id: string) => (id && svg.includes(`#${id}`) ? match : ""))
    .replace(/<svg\b([^>]*)>/, (tag, attrs: string) => {
      if (/(?:^|\s)viewBox=/.test(attrs)) return tag;
      const width = attrs.match(/(?:^|\s)width="([\d.]+)(?:px)?"/)?.[1];
      const height = attrs.match(/(?:^|\s)height="([\d.]+)(?:px)?"/)?.[1];
      return width && height ? `<svg viewBox="0 0 ${width} ${height}"${attrs}>` : tag;
    });
  return ssr(`<span class="icon" aria-hidden="true">${svg}</span>`);
}

const adwaita = "../external/adwaita-icon-theme/Adwaita/symbolic/";
const iconDevelopmentKit = "../external/icon-development-kit/icons/";
const [
  chevron, magnifier, pencil, appIcon, sidebarIcon, sourceIcon, installIcon, docsIcon, discussionIcon, translateIcon,
  openIcon, ebiIcon, integrationsIcon, importIcon, collabIcon, computeIcon, rawIcon, playIcon,
  camera3dIcon, sttIcon, ttsIcon, ocrIcon, videoGenIcon, audioGenIcon, cliIcon,
  modifiersIcon, captionsIcon, effectsIcon, recordIcon,
] = await Promise.all([
  icon(adwaita + "ui/pan-end-symbolic.svg"),
  icon(adwaita + "actions/system-search-symbolic.svg"),
  icon(iconDevelopmentKit + "pencil.svg"),
  icon("../assets/icons/dev.shrimply.Shrimply-symbolic.svg"),
  icon(adwaita + "actions/sidebar-show-symbolic.svg"),
  icon(iconDevelopmentKit + "code.svg"),
  icon(adwaita + "actions/document-save-symbolic.svg"),
  icon(iconDevelopmentKit + "book.svg"),
  icon(adwaita + "actions/chat-message-new-symbolic.svg"),
  icon(iconDevelopmentKit + "translate.svg"),
  icon(iconDevelopmentKit + "heart.svg"),
  icon(iconDevelopmentKit + "magic-wand.svg"),
  icon(iconDevelopmentKit + "cubes.svg"),
  icon(iconDevelopmentKit + "import.svg"),
  icon(iconDevelopmentKit + "people.svg"),
  icon(iconDevelopmentKit + "ai-slop.svg"),
  icon(iconDevelopmentKit + "camera-shutter.svg"),
  icon(adwaita + "actions/media-playback-start-symbolic.svg"),
  icon(iconDevelopmentKit + "3d-box.svg"),
  icon(iconDevelopmentKit + "media-view-subtitles.svg"),
  icon(iconDevelopmentKit + "talking.svg"),
  icon(iconDevelopmentKit + "scanner.svg"),
  icon(iconDevelopmentKit + "clapper.svg"),
  icon(iconDevelopmentKit + "music-note.svg"),
  icon(adwaita + "legacy/utilities-terminal-symbolic.svg"),
  icon(iconDevelopmentKit + "mixer-sliders.svg"),
  icon(iconDevelopmentKit + "chat-bubble.svg"),
  icon(iconDevelopmentKit + "layers.svg"),
  icon(iconDevelopmentKit + "video-camera.svg"),
]);

const fossVennArt = ssr(`<svg class="bento-open-art" aria-hidden="true" xmlns="http://www.w3.org/2000/svg" viewBox="88 0 184 184" preserveAspectRatio="xMidYMid meet"><defs><pattern id="foss-hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="5" height="5" fill="#57e389"/><line x1="0" y1="0" x2="0" y2="5" stroke="#26a269" stroke-opacity=".35" stroke-width="2"/></pattern><pattern id="foss-dots" width="5.5" height="5.5" patternUnits="userSpaceOnUse"><rect width="5.5" height="5.5" fill="#f8e45c"/><circle cx="2.75" cy="2.75" r="1.2" fill="#e5a50a" fill-opacity=".55"/></pattern></defs><rect x="-600" y="-200" width="780" height="584" fill="url(#foss-hatch)"/><rect x="180" y="-200" width="780" height="584" fill="url(#foss-dots)"/><circle cx="180" cy="92" r="104" fill="#18181c"/><g fill="#ffffff" font-family="var(--font-mono)" font-size="17" font-weight="900"><text x="0" y="0" transform="translate(114.23 60.33) rotate(-64.29)" text-anchor="middle" dominant-baseline="central">F</text><text x="0" y="0" transform="translate(122.93 46.49) rotate(-51.43)" text-anchor="middle" dominant-baseline="central">R</text><text x="0" y="0" transform="translate(134.49 34.93) rotate(-38.57)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(148.33 26.23) rotate(-25.71)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(180.00 19.00) rotate(0.00)" text-anchor="middle" dominant-baseline="central">&amp;</text><text x="0" y="0" transform="translate(211.67 26.23) rotate(25.71)" text-anchor="middle" dominant-baseline="central">O</text><text x="0" y="0" transform="translate(225.51 34.93) rotate(38.57)" text-anchor="middle" dominant-baseline="central">P</text><text x="0" y="0" transform="translate(237.07 46.49) rotate(51.43)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(245.77 60.33) rotate(64.29)" text-anchor="middle" dominant-baseline="central">N</text><text x="0" y="0" fill-opacity=".45" transform="translate(253.00 92.00) rotate(90.00)" text-anchor="middle" dominant-baseline="central">·</text><text x="0" y="0" transform="translate(245.77 123.67) rotate(115.71)" text-anchor="middle" dominant-baseline="central">F</text><text x="0" y="0" transform="translate(237.07 137.51) rotate(128.57)" text-anchor="middle" dominant-baseline="central">R</text><text x="0" y="0" transform="translate(225.51 149.07) rotate(141.43)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(211.67 157.77) rotate(154.29)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(180.00 165.00) rotate(180.00)" text-anchor="middle" dominant-baseline="central">&amp;</text><text x="0" y="0" transform="translate(148.33 157.77) rotate(205.71)" text-anchor="middle" dominant-baseline="central">O</text><text x="0" y="0" transform="translate(134.49 149.07) rotate(218.57)" text-anchor="middle" dominant-baseline="central">P</text><text x="0" y="0" transform="translate(122.93 137.51) rotate(231.43)" text-anchor="middle" dominant-baseline="central">E</text><text x="0" y="0" transform="translate(114.23 123.67) rotate(244.29)" text-anchor="middle" dominant-baseline="central">N</text><text x="0" y="0" fill-opacity=".45" transform="translate(107.00 92.00) rotate(270.00)" text-anchor="middle" dominant-baseline="central">·</text></g><path d="M12 18H78C99 18 116 37 116 60C116 83 100 102 80 102C91 102 99 92 99 81C99 69 91 61 80 61H48C28 61 12 42 12 18Z M12 77L80 102H34C21 102 12 92 12 77Z M48 77H59C71 77 80 88 80 102Z M38 34A4.5 4.5 0 1 0 29 34A4.5 4.5 0 1 0 38 34Z" fill="#ffa348" fill-rule="evenodd" transform="translate(180 92) scale(.54) translate(-64 -60)"/></svg>`);
const aiSymbolicBg = ssr(`<svg class="bento-bg" aria-hidden="true" xmlns="http://www.w3.org/2000/svg"><defs><pattern id="ai-symbolic-pattern" width="216" height="144" patternUnits="userSpaceOnUse" patternTransform="rotate(-22)"><g fill="currentColor" fill-rule="evenodd"><g transform="translate(6 18) scale(1.25)"><path d="M19.245 5.364c1.322 1.36 1.877 3.216 2.11 5.817.622 0 1.2.135 1.592.654l.73.964c.21.278.323.61.323.955v2.62c0 .339-.173.669-.453.868C20.239 19.602 16.157 21.5 12 21.5c-4.6 0-9.205-2.583-11.547-4.258-.28-.2-.452-.53-.453-.868v-2.62c0-.345.113-.679.321-.956l.73-.963c.392-.517.974-.654 1.593-.654l.029-.297c.25-2.446.81-4.213 2.082-5.52 2.461-2.54 5.71-2.851 7.146-2.864h.198c1.436.013 4.685.323 7.146 2.864zm-7.244 4.328c-.284 0-.613.016-.962.05-.123.447-.305.85-.57 1.108-1.05 1.023-2.316 1.18-2.994 1.18-.638 0-1.306-.13-1.851-.464-.516.165-1.012.403-1.044.996a65.882 65.882 0 00-.063 2.884l-.002.48c-.002.563-.005 1.126-.013 1.69.002.326.204.63.51.765 2.482 1.102 4.83 1.657 6.99 1.657 2.156 0 4.504-.555 6.985-1.657a.854.854 0 00.51-.766c.03-1.682.006-3.372-.076-5.053-.031-.596-.528-.83-1.046-.996-.546.333-1.212.464-1.85.464-.677 0-1.942-.157-2.993-1.18-.266-.258-.447-.661-.57-1.108-.32-.032-.64-.049-.96-.05zm-2.525 4.013c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zm5 0c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zM7.635 5.087c-1.05.102-1.935.438-2.385.906-.975 1.037-.765 3.668-.21 4.224.405.394 1.17.657 1.995.657h.09c.649-.013 1.785-.176 2.73-1.11.435-.41.705-1.433.675-2.47-.03-.834-.27-1.52-.63-1.813-.39-.336-1.275-.482-2.265-.394zm6.465.394c-.36.292-.6.98-.63 1.813-.03 1.037.24 2.06.675 2.47.968.957 2.136 1.104 2.776 1.11h.044c.825 0 1.59-.263 1.995-.657.555-.556.765-3.187-.21-4.224-.45-.468-1.335-.804-2.385-.906-.99-.088-1.875.058-2.265.394zM12 7.615c-.24 0-.525.015-.84.044.03.16.045.336.06.526l-.001.159a2.94 2.94 0 01-.014.25c.225-.022.425-.027.612-.028h.366c.187 0 .387.006.612.028-.015-.146-.015-.277-.015-.409.015-.19.03-.365.06-.526a9.29 9.29 0 00-.84-.044z"/></g><g transform="translate(78 18) scale(1.25)"><path d="M19.713 2.825h-5.907c0-.251-.066-.503-.196-.728L12.819.728A1.46 1.46 0 0 0 11.559 0h-1.58c-.52 0-1 .275-1.26.728l-2.42 4.19a1.45 1.45 0 0 0 0 1.453l.791 1.37c.26.448.74.727 1.26.727h11.36c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-.79-1.37a1.46 1.46 0 0 0-1.26-.728zM.195 9.905l2.951 5.115a1.46 1.46 0 0 0-.531.531l-.791 1.37a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h4.84c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451L5.086 7.083a1.46 1.46 0 0 0-1.26-.728h-1.58c-.52 0-1 .276-1.26.728l-.79 1.37a1.45 1.45 0 0 0 0 1.452m15.888 13.367 2.951-5.115c.217.125.469.196.728.196h1.582c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-2.42-4.191a1.46 1.46 0 0 0-1.259-.728h-1.582c-.52 0-1 .276-1.259.728l-5.678 9.838a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h1.582c.52 0 1-.275 1.26-.728z"/></g><g transform="translate(150 18) scale(1.25)"><path d="M11.995 20.216a1.892 1.892 0 100 3.785 1.892 1.892 0 000-3.785zm0 2.806a.927.927 0 11.927-.914.914.914 0 01-.927.914z"/><path clip-rule="evenodd" d="M21.687 14.144c.237.038.452.16.605.344a.978.978 0 01-.18 1.3l-8.24 6.082a1.892 1.892 0 00-1.147-1.508l8.28-6.08a.991.991 0 01.682-.138z"/><path clip-rule="evenodd" d="M10.122 21.842l-8.217-6.066a.952.952 0 01-.206-1.287.978.978 0 011.287-.206l8.28 6.08a1.893 1.893 0 00-1.144 1.479z"/><path d="M4.273 4.475a.978.978 0 01-.965-.965V1.09a.978.978 0 111.943 0v2.42a.978.978 0 01-.978.965zM4.247 13.034a.978.978 0 100-1.956.978.978 0 000 1.956zM4.247 10.19a.978.978 0 100-1.956.978.978 0 000 1.956zM4.247 7.332a.978.978 0 100-1.956.978.978 0 000 1.956z"/><path d="M19.718 7.307a.978.978 0 01-.965-.979v-2.42a.965.965 0 011.93 0v2.42a.964.964 0 01-.965.979zM19.743 13.047a.978.978 0 100-1.956.978.978 0 000 1.956zM19.743 10.151a.978.978 0 100-1.956.978.978 0 000 1.956zM19.743 2.068a.978.978 0 100-1.956.978.978 0 000 1.956z"/><path d="M11.995 15.917a.978.978 0 01-.965-.965v-2.459a.978.978 0 011.943 0v2.433a.976.976 0 01-.978.991zM11.995 18.762a.978.978 0 100-1.956.978.978 0 000 1.956zM11.995 10.64a.978.978 0 100-1.956.978.978 0 000 1.956zM11.995 7.783a.978.978 0 100-1.956.978.978 0 000 1.956z"/><path d="M15.856 10.177a.978.978 0 01-.965-.965v-2.42a.977.977 0 011.702-.763.979.979 0 01.241.763v2.42a.978.978 0 01-.978.965zM15.869 4.913a.978.978 0 100-1.956.978.978 0 000 1.956zM15.869 15.853a.978.978 0 100-1.956.978.978 0 000 1.956zM15.869 12.996a.978.978 0 100-1.956.978.978 0 000 1.956z"/><path d="M8.121 15.853a.978.978 0 100-1.956.978.978 0 000 1.956zM8.121 7.783a.978.978 0 100-1.956.978.978 0 000 1.956zM8.121 4.913a.978.978 0 100-1.957.978.978 0 000 1.957zM8.134 12.996a.978.978 0 01-.978-.94V9.611a.965.965 0 011.93 0v2.445a.966.966 0 01-.952.94z"/></g><g transform="translate(42 90) scale(1.25)"><path d="M16.278 2c1.156 0 2.093.927 2.093 2.07v12.501a.74.74 0 00.744.709.74.74 0 00.743-.709V9.099a2.06 2.06 0 012.071-2.049A2.06 2.06 0 0124 9.1v6.561a.649.649 0 01-.652.645.649.649 0 01-.653-.645V9.1a.762.762 0 00-.766-.758.762.762 0 00-.766.758v7.472a2.037 2.037 0 01-2.048 2.026 2.037 2.037 0 01-2.048-2.026v-12.5a.785.785 0 00-.788-.753.785.785 0 00-.789.752l-.001 15.904A2.037 2.037 0 0113.441 22a2.037 2.037 0 01-2.048-2.026V18.04c0-.356.292-.645.652-.645.36 0 .652.289.652.645v1.934c0 .263.142.506.372.638.23.131.514.131.744 0a.734.734 0 00.372-.638V4.07c0-1.143.937-2.07 2.093-2.07zm-5.674 0c1.156 0 2.093.927 2.093 2.07v11.523a.648.648 0 01-.652.645.648.648 0 01-.652-.645V4.07a.785.785 0 00-.789-.78.785.785 0 00-.789.78v14.013a2.06 2.06 0 01-2.07 2.048 2.06 2.06 0 01-2.071-2.048V9.1a.762.762 0 00-.766-.758.762.762 0 00-.766.758v3.8a2.06 2.06 0 01-2.071 2.049A2.06 2.06 0 010 12.9v-1.378c0-.357.292-.646.652-.646.36 0 .653.29.653.646V12.9c0 .418.343.757.766.757s.766-.339.766-.757V9.099a2.06 2.06 0 012.07-2.048 2.06 2.06 0 012.071 2.048v8.984c0 .419.343.758.767.758.423 0 .766-.339.766-.758V4.07c0-1.143.937-2.07 2.093-2.07z"/></g><g transform="translate(114 90) scale(1.25)"><path d="M6.897 4c1.915 0 3.516.932 5.43 3.376l.282-.373c.19-.246.383-.484.58-.71l.313-.35C14.588 4.788 15.792 4 17.225 4c1.273 0 2.469.557 3.491 1.516l.218.213c1.73 1.765 2.917 4.71 3.053 8.026l.011.392.002.25c0 1.501-.28 2.759-.818 3.7l-.14.23-.108.153c-.301.42-.664.758-1.086 1.009l-.265.142-.087.04a3.493 3.493 0 01-.302.118 4.117 4.117 0 01-1.33.208c-.524 0-.996-.067-1.438-.215-.614-.204-1.163-.56-1.726-1.116l-.227-.235c-.753-.812-1.534-1.976-2.493-3.586l-1.43-2.41-.544-.895-1.766 3.13-.343.592C7.597 19.156 6.227 20 4.356 20c-1.21 0-2.205-.42-2.936-1.182l-.168-.184c-.484-.573-.837-1.311-1.043-2.189l-.067-.32a8.69 8.69 0 01-.136-1.288L0 14.468c.002-.745.06-1.49.174-2.23l.1-.573c.298-1.53.828-2.958 1.536-4.157l.209-.34c1.177-1.83 2.789-3.053 4.615-3.16L6.897 4zm-.033 2.615l-.201.01c-.83.083-1.606.673-2.252 1.577l-.138.199-.01.018c-.67 1.017-1.185 2.378-1.456 3.845l-.004.022a12.591 12.591 0 00-.207 2.254l.002.188c.004.18.017.36.04.54l.043.291c.092.503.257.908.486 1.208l.117.137c.303.323.698.492 1.17.492 1.1 0 1.796-.676 3.696-3.641l2.175-3.4.454-.701-.139-.198C9.11 7.3 8.084 6.616 6.864 6.616zm10.196-.552l-.176.007c-.635.048-1.223.359-1.82.933l-.196.198c-.439.462-.887 1.064-1.367 1.807l.266.398c.18.274.362.56.55.858l.293.475 1.396 2.335.695 1.114c.583.926 1.03 1.6 1.408 2.082l.213.262c.282.326.529.54.777.673l.102.05c.227.1.457.138.718.138.176.002.35-.023.518-.073.338-.104.61-.32.813-.637l.095-.163.077-.162c.194-.459.29-1.06.29-1.785l-.006-.449c-.08-2.871-.938-5.372-2.2-6.798l-.176-.189c-.67-.683-1.444-1.074-2.27-1.074z"/></g><g transform="translate(186 90) scale(1.25)"><path d="M10.212 8.976V7.62c.127-.01.256-.017.388-.021 3.596-.117 5.957 3.184 5.957 3.184s-2.548 3.647-5.282 3.647a3.227 3.227 0 01-1.063-.175v-4.109c1.4.174 1.681.812 2.523 2.258l1.873-1.627a4.905 4.905 0 00-3.67-1.846 6.594 6.594 0 00-.729.044m0-4.476v2.025c.13-.01.259-.019.388-.024 5.002-.174 8.261 4.226 8.261 4.226s-3.743 4.69-7.643 4.69c-.338 0-.675-.031-1.007-.092v1.25c.278.038.558.057.838.057 3.629 0 6.253-1.91 8.794-4.169.421.347 2.146 1.193 2.501 1.564-2.416 2.083-8.048 3.763-11.24 3.763-.308 0-.603-.02-.894-.048V19.5H24v-15H10.21zm0 9.756v1.068c-3.356-.616-4.287-4.21-4.287-4.21a7.173 7.173 0 014.287-2.138v1.172h-.005a3.182 3.182 0 00-2.502 1.178s.615 2.276 2.507 2.931m-5.961-3.3c1.436-1.935 3.604-3.148 5.961-3.336V6.523C5.81 6.887 2 10.723 2 10.723s2.158 6.427 8.21 7.015v-1.166C5.77 16 4.25 10.958 4.25 10.958h-.002z"/></g></g></pattern></defs><rect width="100%" height="100%" fill="url(#ai-symbolic-pattern)"/></svg>`);
const importTimelineBg = ssr(`<svg class="bento-bg" aria-hidden="true" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 460 280" preserveAspectRatio="xMidYMid slice"><g transform="translate(248 168) rotate(-15) translate(-245 -118)" fill="currentColor"><path d="M20 36h500M64 22v212" fill="none" stroke="currentColor" stroke-width="1.2" stroke-opacity=".35"/><path d="M74 22v10M138 22v10M202 22v10M266 22v10M330 22v10M394 22v10M458 22v10" fill="none" stroke="currentColor" stroke-width="1.4" stroke-opacity=".75"/><path d="M90 22v5M106 22v5M122 22v5M154 22v5M170 22v5M186 22v5M218 22v5M234 22v5M250 22v5M282 22v5M298 22v5M314 22v5M346 22v5M362 22v5M378 22v5M410 22v5M426 22v5M442 22v5M474 22v5M490 22v5M506 22v5" fill="none" stroke="currentColor" stroke-width=".9" stroke-opacity=".4"/><g fill-opacity=".82"><rect x="26" y="48" width="26" height="20" rx="4"/><rect x="26" y="76" width="26" height="22" rx="4"/><rect x="26" y="106" width="26" height="24" rx="4"/><rect x="26" y="138" width="26" height="24" rx="4"/><rect x="26" y="170" width="26" height="24" rx="4"/><rect x="26" y="202" width="26" height="22" rx="4"/></g><g fill-opacity=".14"><rect x="70" y="46" width="446" height="24" rx="4"/><rect x="70" y="75" width="446" height="24" rx="4"/><rect x="70" y="105" width="446" height="26" rx="4"/><rect x="70" y="137" width="446" height="26" rx="4"/><rect x="70" y="169" width="446" height="26" rx="4"/><rect x="70" y="201" width="446" height="24" rx="4"/></g><g fill-opacity=".68"><rect x="76" y="48" width="22" height="20" rx="2.5"/><rect x="100.5" y="48" width="16" height="20" rx="2.5"/><rect x="119.0" y="48" width="28" height="20" rx="2.5"/><rect x="149.5" y="48" width="19" height="20" rx="2.5"/><rect x="171.0" y="48" width="24" height="20" rx="2.5"/><rect x="213.5" y="48" width="15" height="20" rx="2.5"/><rect x="231.0" y="48" width="30" height="20" rx="2.5"/><rect x="263.5" y="48" width="18" height="20" rx="2.5"/><rect x="284.0" y="48" width="26" height="20" rx="2.5"/><rect x="312.5" y="48" width="20" height="20" rx="2.5"/><rect x="351.0" y="48" width="22" height="20" rx="2.5"/><rect x="375.5" y="48" width="17" height="20" rx="2.5"/><rect x="395.0" y="48" width="29" height="20" rx="2.5"/><rect x="426.5" y="48" width="21" height="20" rx="2.5"/><rect x="450.0" y="48" width="18" height="20" rx="2.5"/><rect x="470.5" y="48" width="25" height="20" rx="2.5"/></g><g fill-opacity=".76"><rect x="92" y="77" width="54" height="20" rx="3"/><rect x="228" y="77" width="32" height="20" rx="3"/><rect x="308" y="77" width="65" height="20" rx="3"/><rect x="436" y="77" width="62" height="20" rx="3"/><rect x="74" y="107" width="96" height="22" rx="3"/><rect x="174" y="107" width="64" height="22" rx="3"/><rect x="264" y="107" width="109" height="22" rx="3"/><rect x="377" y="107" width="76" height="22" rx="3"/><rect x="457" y="107" width="52" height="22" rx="3"/><rect x="74" y="139" width="144" height="22" rx="3"/><rect x="222" y="139" width="92" height="22" rx="3"/><rect x="318" y="139" width="124" height="22" rx="3"/><rect x="446" y="139" width="66" height="22" rx="3"/></g><rect x="78.0" y="170.0" width="112.0" height="24.0" rx="3" fill-opacity=".2"/><path d="M78.0 194.0L78.0 192.8L80.0 187.6L82.0 181.5L84.0 176.0L86.0 178.0L88.0 183.2L90.0 189.0L92.0 189.2L94.0 190.6L96.0 191.7L98.0 192.2L100.0 191.4L102.0 189.8L104.0 188.5L106.0 188.0L108.0 187.9L110.0 184.7L112.0 182.8L114.0 184.0L116.0 189.2L118.0 189.8L120.0 183.6L122.0 179.3L124.0 179.4L126.0 178.7L128.0 172.7L130.0 171.7L132.0 175.9L134.0 183.1L136.0 183.2L138.0 184.9L140.0 188.7L142.0 192.5L144.0 191.6L146.0 189.9L148.0 189.7L150.0 190.1L152.0 190.7L154.0 188.8L156.0 187.1L158.0 186.6L160.0 188.5L162.0 188.6L164.0 187.6L166.0 186.1L168.0 184.7L170.0 183.7L172.0 175.4L174.0 171.0L176.0 172.1L178.0 177.8L180.0 177.1L182.0 177.3L184.0 181.6L186.0 189.6L188.0 192.8L190.0 192.8L190.0 194.0Z" fill-opacity=".82"/><rect x="212.0" y="170.0" width="161.0" height="24.0" rx="3" fill-opacity=".2"/><path d="M212.0 194.0L212.0 192.8L214.0 191.1L216.0 190.1L218.0 191.6L220.0 191.7L222.0 192.0L224.0 192.0L226.0 191.9L228.0 190.9L230.0 188.4L232.0 186.5L234.0 186.0L236.0 187.0L238.0 183.9L240.0 182.4L242.0 184.0L244.0 189.2L246.0 190.9L248.0 184.2L250.0 179.8L252.0 179.3L254.0 179.6L256.0 172.7L258.0 171.0L260.0 172.8L262.0 179.9L264.0 179.9L266.0 180.4L268.0 184.8L270.0 190.0L272.0 188.5L274.0 183.3L276.0 181.7L278.0 183.4L280.0 186.7L282.0 185.8L284.0 186.3L286.0 188.3L288.0 191.0L290.0 192.1L292.0 192.2L294.0 191.8L296.0 191.5L298.0 191.6L300.0 189.1L302.0 187.0L304.0 186.1L306.0 186.9L308.0 185.7L310.0 183.7L312.0 184.2L314.0 188.2L316.0 192.8L318.0 185.3L320.0 179.6L322.0 177.8L324.0 179.7L326.0 174.6L328.0 171.0L330.0 171.6L332.0 177.7L334.0 182.1L336.0 181.4L338.0 184.3L340.0 187.9L342.0 189.4L344.0 183.6L346.0 180.8L348.0 181.7L350.0 184.9L352.0 186.0L354.0 186.0L356.0 187.6L358.0 190.2L360.0 192.6L362.0 192.5L364.0 191.7L366.0 191.2L368.0 191.9L370.0 192.4L372.0 192.8L373.0 194.0Z" fill-opacity=".82"/><rect x="377.0" y="170.0" width="126.0" height="24.0" rx="3" fill-opacity=".2"/><path d="M377.0 194.0L377.0 192.8L379.0 192.2L381.0 190.0L383.0 187.5L385.0 186.6L387.0 184.2L389.0 176.8L391.0 172.6L393.0 173.3L395.0 178.5L397.0 175.2L399.0 174.8L401.0 179.5L403.0 187.7L405.0 191.5L407.0 185.2L409.0 183.0L411.0 184.4L413.0 187.0L415.0 185.4L417.0 185.9L419.0 188.0L421.0 190.5L423.0 191.1L425.0 191.1L427.0 191.7L429.0 192.5L431.0 191.9L433.0 188.2L435.0 184.8L437.0 183.0L439.0 183.7L441.0 179.9L443.0 176.4L445.0 177.0L447.0 182.5L449.0 186.9L451.0 186.1L453.0 182.5L455.0 181.4L457.0 183.7L459.0 177.3L461.0 174.6L463.0 176.7L465.0 182.0L467.0 184.3L469.0 184.9L471.0 187.5L473.0 191.1L475.0 192.8L477.0 191.5L479.0 190.5L481.0 190.3L483.0 190.6L485.0 189.2L487.0 187.0L489.0 185.8L491.0 186.5L493.0 188.0L495.0 186.1L497.0 186.5L499.0 188.8L501.0 191.5L503.0 192.8L503.0 194.0Z" fill-opacity=".82"/><rect x="74.0" y="202.0" width="148.0" height="22.0" rx="3" fill-opacity=".2"/><path d="M74.0 224.0L74.0 222.9L76.0 219.5L78.0 216.6L80.0 218.1L82.0 218.9L84.0 219.4L86.0 220.7L88.0 222.6L90.0 222.9L92.0 221.8L94.0 220.5L96.0 219.8L98.0 219.8L100.0 217.5L102.0 214.9L104.0 214.1L106.0 215.8L108.0 217.0L110.0 215.6L112.0 216.8L114.0 217.7L116.0 218.5L118.0 210.6L120.0 205.0L122.0 203.9L124.0 207.3L126.0 207.3L128.0 205.2L130.0 207.5L132.0 213.6L134.0 220.2L136.0 219.8L138.0 216.4L140.0 216.1L142.0 217.9L144.0 216.8L146.0 216.1L148.0 217.2L150.0 219.3L152.0 220.9L154.0 220.8L156.0 221.2L158.0 222.3L160.0 222.9L162.0 221.6L164.0 219.2L166.0 217.4L168.0 217.1L170.0 215.8L172.0 212.1L174.0 210.5L176.0 212.3L178.0 217.3L180.0 215.4L182.0 216.0L184.0 215.3L186.0 215.6L188.0 211.5L190.0 205.1L192.0 203.2L194.0 206.2L196.0 210.5L198.0 208.3L200.0 209.6L202.0 214.3L204.0 220.6L206.0 221.7L208.0 218.3L210.0 217.6L212.0 218.8L214.0 219.5L216.0 218.7L218.0 220.0L220.0 222.4L222.0 222.9L222.0 224.0Z" fill-opacity=".82"/><rect x="242.0" y="202.0" width="184.0" height="22.0" rx="3" fill-opacity=".2"/><path d="M242.0 224.0L242.0 222.9L244.0 222.6L246.0 220.4L248.0 219.7L250.0 221.5L252.0 222.9L254.0 219.1L256.0 215.5L258.0 213.8L260.0 214.4L262.0 211.3L264.0 207.6L266.0 207.3L268.0 211.0L270.0 215.0L272.0 213.6L274.0 215.4L276.0 215.8L278.0 216.9L280.0 210.1L282.0 204.8L284.0 204.1L286.0 207.7L288.0 209.3L290.0 207.6L292.0 209.5L294.0 214.8L296.0 221.5L298.0 220.6L300.0 217.3L302.0 216.7L304.0 218.2L306.0 217.7L308.0 216.7L310.0 217.4L312.0 219.2L314.0 221.0L316.0 220.8L318.0 221.2L320.0 222.3L322.0 222.9L324.0 222.0L326.0 220.1L328.0 218.8L330.0 218.6L332.0 218.2L334.0 215.5L336.0 214.2L338.0 215.2L340.0 218.8L342.0 218.0L344.0 218.0L346.0 216.4L348.0 216.1L350.0 213.3L352.0 206.8L354.0 203.7L356.0 205.3L358.0 210.1L360.0 206.5L362.0 206.5L364.0 210.9L366.0 218.8L368.0 220.4L370.0 213.8L372.0 211.0L374.0 211.9L376.0 213.6L378.0 210.3L380.0 210.1L382.0 213.0L384.0 217.4L386.0 218.2L388.0 218.9L390.0 220.9L392.0 222.3L394.0 222.0L396.0 220.4L398.0 219.9L400.0 220.2L402.0 221.0L404.0 220.1L406.0 219.4L408.0 219.6L410.0 221.0L412.0 221.8L414.0 221.3L416.0 219.4L418.0 218.3L420.0 218.4L422.0 215.5L424.0 218.3L426.0 222.9L426.0 224.0Z" fill-opacity=".82"/><rect x="438.0" y="202.0" width="72.0" height="22.0" rx="3" fill-opacity=".2"/><path d="M438.0 224.0L438.0 222.9L440.0 221.3L442.0 222.7L444.0 213.7L446.0 208.9L448.0 209.5L450.0 213.7L452.0 215.2L454.0 216.3L456.0 218.7L458.0 220.9L460.0 222.1L462.0 221.2L464.0 220.7L466.0 219.1L468.0 218.4L470.0 212.6L472.0 205.7L474.0 203.2L476.0 206.2L478.0 209.7L480.0 209.1L482.0 212.3L484.0 217.8L486.0 222.6L488.0 222.7L490.0 221.6L492.0 220.9L494.0 220.2L496.0 218.0L498.0 212.9L500.0 208.9L502.0 208.7L504.0 213.0L506.0 212.8L508.0 218.8L510.0 222.9L510.0 224.0Z" fill-opacity=".82"/><path d="M369 27h12a1.5 1.5 0 0 1 1.5 1.5v5l-6.5 5.2V232h-2V38.7l-6.5-5.2v-5A1.5 1.5 0 0 1 369 27z"/></g></svg>`);

function installCommand(command: string, language = "bash") {
  return template`<pre><code class="language-${language}">${ssr(highlightCode(command, language))}</code></pre>`;
}

function LanguagePicker({ locale, localeUrl, label }: {
  locale: LocaleCode;
  localeUrl: (code: LocaleCode) => string;
  label: string;
}) {
  return template`<details class="language-picker">
    <summary class="language-toggle" aria-label="${attr(label)}" title="${attr(label)}">${translateIcon}</summary>
    <ul class="language-menu">
      ${locales.map((item) => template`<li><a href="${attr(localeUrl(item.code))}" hreflang="${item.code}" lang="${item.code}"${item.code === locale ? ' aria-current="true"' : ""}><bdi dir="${item.dir}">${escape(item.name)}</bdi></a></li>`)}
    </ul>
  </details>`;
}

function SiteHeader({ locale, docsUrl, languagePicker }: {
  locale: LocaleCode;
  docsUrl?: (path: string) => string;
  languagePicker?: ReturnType<typeof template>;
}) {
  const t = messages[locale];
  const prefix = localePrefix(locale);
  const home = "/" + prefix;
  const docs = docsUrl ? docsUrl("index.html") : hostedDocsUrl(prefix);
  const search = docsUrl ? docsUrl("search.html") : hostedDocsUrl(prefix + "search.html");
  return template`<header class="site-header">
    ${docsUrl ? template`<button id="nav-toggle" type="button" aria-label="${attr(t.navToggle)}"
      aria-controls="sidebar" aria-expanded="false" hidden>${sidebarIcon}</button>` : ""}
    <a class="site-brand" href="${attr(home)}" aria-label="Shrimply"${docsUrl ? "" : ' aria-current="page"'}>
      ${appIcon}<span class="brand-label">Shrimply</span>
    </a>
    <nav aria-label="${attr(t.mainNav)}">
      <a href="${attr(docs)}" aria-label="${attr(t.docs)}"${docsUrl ? ' aria-current="true"' : ""}>${docsIcon}<span>${escape(t.docs)}</span></a>
      <a href="${repository}" aria-label="GitHub">${sourceIcon}<span>GitHub</span></a>
    </nav>
    <button id="search-toggle" type="button" aria-label="${attr(t.searchDocs)}"
      aria-controls="header-search" aria-expanded="false" hidden>${magnifier}</button>
    <form class="header-search" id="header-search" action="${attr(search)}" role="search">
      ${magnifier}
      <input type="search" name="q" aria-label="${attr(t.searchDocs)}" placeholder="${attr(t.searchPlaceholder)}" enterkeyhint="search" required>
    </form>
    ${languagePicker ?? ""}
  </header>`;
}

type DocumentProps = {
  locale: LocaleCode;
  title: string;
  assetUrl?: (path: string) => string;
  head: ReturnType<typeof template>;
  children: ReturnType<typeof template>;
};

function SiteDocument({ locale, title, assetUrl = hostedDocsUrl, head, children }: DocumentProps) {
  const info = localeInfo(locale);
  return template`<html lang="${locale}" dir="${info.dir}"${locale === defaultLocale ? "" : ` data-locale="${locale}"`}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${escape(title)}</title>
  <link rel="icon" href="${attr(assetUrl("_static/shrimply-symbolic.svg"))}" type="image/svg+xml">
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link rel="stylesheet" href="${attr(webfontStylesheet(locale))}">
  <link rel="stylesheet" href="${attr(assetUrl("_static/docs.css"))}">
  ${head}
</head>
<body>${children}</body>
</html>`;
}

function alternateLinks(pathFor: (code: LocaleCode) => string) {
  return template`${locales.map(({ code }) => template`
  <link rel="alternate" hreflang="${code}" href="${attr(origin + pathFor(code))}">`)}
  <link rel="alternate" hreflang="x-default" href="${attr(origin + pathFor(defaultLocale))}">`;
}

function formatInlineTemplate(pattern: string, replacements: Record<string, ReturnType<typeof template>>) {
  return pattern.split(/(\{[a-z]+\})/g).map((part) => {
    const key = part.match(/^\{([a-z]+)\}$/)?.[1];
    return key && key in replacements ? replacements[key] : escape(part);
  });
}

type Installation = { flatpak: string; homebrew: string; powershell: string; obtainium: string };


type BentoCardProps = {
  id: string;
  icon: ReturnType<typeof ssr>;
  title: string;
  body: string;
  visual: ReturnType<typeof template>;
  links: { href: string; label: string }[];
  background?: ReturnType<typeof ssr>;
};

function featureTiles(items: { icon: ReturnType<typeof ssr>; name: string }[]) {
  return template`<ul class="bento-pillars">
    ${items.map(({ icon: featIcon, name }) => template`<li>
      <span class="bento-feature-icon">${featIcon}</span>
      <strong>${escape(name)}</strong>
    </li>`)}
  </ul>`;
}

function BentoCard({ id, icon: cardIcon, title, body, visual, links, background }: BentoCardProps) {
  return template`<article class="bento-card bento-${id}">
      ${background ?? ""}
      <div class="bento-copy">
        <div class="bento-head">
          <span class="bento-icon">${cardIcon}</span>
          <h2>${escape(title)}</h2>
        </div>
        <p class="bento-body">${escape(body)}</p>
      </div>
      <div class="bento-visual">${visual}</div>
      <div class="bento-links">
        ${links.map(({ href, label }) => template`<a class="bento-link" href="${attr(href)}"><span>${escape(label)}</span>${chevron}</a>`)}
      </div>
    </article>`;
}

const importFormats = [
  { name: "Premiere Pro", ext: ".prproj" },
  { name: "Final Cut Pro", ext: ".fcpxml" },
  { name: "DaVinci Resolve", ext: ".drp · .drt" },
  { name: "Kdenlive", ext: ".kdenlive" },
  { name: "OpenTimelineIO", ext: ".otio" },
];

function Landing({ locale, flatpak, homebrew, powershell, obtainium }: Installation & { locale: LocaleCode }) {
  const t = messages[locale];
  const prefix = localePrefix(locale);
  const docs = (path: string) => hostedDocsUrl(prefix + path);
  const localeUrl = (code: LocaleCode) => "/" + localePrefix(code);
  const androidSteps = formatInlineTemplate(t.landing.androidInstall, {
    obtainium: template`<a href="https://obtainium.imranr.dev">Obtainium</a>`,
    add: template`<a href="${attr(obtainium)}">${escape(t.landing.androidAdd)}</a>`,
  });
  const platforms: { id: string; name: string; steps: ReturnType<typeof template>; guide?: string; guideLabel?: string }[] = [
    { id: "linux", name: "Linux", steps: installCommand(flatpak) },
    { id: "macos", name: "macOS", steps: installCommand(homebrew) },
    { id: "windows", name: "Windows", steps: installCommand(powershell, "powershell") },
    { id: "android", name: "Android", steps: template`<p>${androidSteps}</p>` },
    { id: "ios", name: "iOS", steps: template`<p>${escape(t.landing.iosContribute)}</p>`, guide: docs("contributing.html"), guideLabel: t.landing.contributing },
  ];
  const bentoCards: BentoCardProps[] = [
    {
      id: "open",
      icon: openIcon,
      title: t.landing.openTitle,
      body: t.landing.openBody,
      visual: template`<div class="bento-open-stage" aria-hidden="true">${fossVennArt}</div>`,
      links: [
        { href: repository, label: "GitHub" },
        { href: docs("licenses.html"), label: t.landing.licenses },
      ],
    },
    {
      id: "ebi",
      icon: ebiIcon,
      title: t.landing.ebiTitle,
      body: t.landing.ebiBody,
      visual: template`<div class="bento-ebi-stage" aria-hidden="true"><span class="bento-ebi-shape"></span></div>`,
      links: [{ href: docs("ebi/quickstart.html"), label: t.landing.ebiLink }],
    },
    {
      id: "collab",
      icon: collabIcon,
      title: t.landing.collabTitle,
      body: t.landing.collabBody,
      visual: template`<div class="bento-timeline" aria-hidden="true" dir="ltr">
          <div class="bento-ruler">
            <span>0:20</span><span>0:40</span><span>1:00</span><span>1:20</span>
          </div>
          <div class="bento-tracks">
            <div class="bento-track caption-track">
              <span class="bento-track-label caption">S0</span>
              <div class="bento-lane">
                <span class="bento-clip caption" style="--start: 3%; --width: 24%;"></span>
                <span class="bento-clip caption" style="--start: 30%; --width: 28%;"></span>
                <span class="bento-clip caption" style="--start: 62%; --width: 24%;"></span>
              </div>
            </div>
            <div class="bento-track">
              <span class="bento-track-label video">V0</span>
              <div class="bento-lane">
                <span class="bento-clip video" style="--start: 2%; --width: 19%;"></span>
                <span class="bento-clip video peer-moved-clip"></span>
                <span class="bento-clip video" style="--start: 78%; --width: 19%;"></span>
              </div>
            </div>
            <div class="bento-track">
              <span class="bento-track-label audio">A0</span>
              <div class="bento-lane">
                <span class="bento-clip audio" style="--start: 4%; --width: 38%;"></span>
                <span class="bento-clip audio" style="--start: 46%; --width: 44%;"></span>
              </div>
            </div>
            <span class="bento-peer peer-a"><span class="bento-peer-tag">maya</span></span>
            <span class="bento-peer peer-b"><span class="bento-peer-tag">${playIcon}<span>kai</span></span></span>
            <span class="bento-playhead"></span>
          </div>
        </div>`,
      links: [{ href: docs("project-server/index.html"), label: t.sections.projectServer }],
    },
    {
      id: "raw",
      icon: rawIcon,
      title: t.landing.rawTitle,
      body: t.landing.rawBody,
      background: template`<video class="bento-bg-video" autoplay muted loop playsinline aria-hidden="true" poster="${hostedDocsUrl("img/flower-poster.jpg")}">
          <source src="${hostedDocsUrl("img/flower.webm")}" type="video/webm">
          <source src="${hostedDocsUrl("img/flower.mp4")}" type="video/mp4">
        </video>`,
      visual: template`<div class="bento-raw-formats">
          <div class="bento-raw-badge"><strong dir="ltr">R3D</strong><span>RED</span></div>
          <div class="bento-raw-badge"><strong dir="ltr">BRAW</strong><span>Blackmagic</span></div>
          <div class="bento-raw-badge"><strong dir="ltr">ProRes</strong><span>Apple</span></div>
        </div>`,
      links: [{ href: docs("editor/integrations/nonfree-codecs.html"), label: t.landing.rawLink }],
    },
    {
      id: "integrations",
      icon: integrationsIcon,
      title: t.landing.integrationsTitle,
      body: t.landing.integrationsBody,
      visual: template`<div class="bento-integrations-stage" aria-hidden="true">
          <div class="bento-icon-cluster">
            <img class="cluster-icon cluster-shrimply" src="${hostedDocsUrl("_static/shrimply.svg")}" width="128" height="128" alt="">
            <img class="cluster-icon cluster-krita" src="${hostedDocsUrl("img/icon-krita.svg")}" width="128" height="128" alt="">
            <img class="cluster-icon cluster-psd" src="${hostedDocsUrl("img/icon-photoshop.svg")}" width="128" height="125" alt="">
            <img class="cluster-icon cluster-blender" src="${hostedDocsUrl("img/icon-blender.svg")}" width="128" height="103" alt="">
            <span class="cluster-icon cluster-manim"><img src="${hostedDocsUrl("img/icon-manim.svg")}" width="128" height="88" alt=""></span>
          </div>
        </div>`,
      links: [{ href: docs("editor/integrations.html"), label: t.landing.integrationsLink }],
    },
    {
      id: "import",
      icon: importIcon,
      title: t.landing.importTitle,
      body: t.landing.importBody,
      background: importTimelineBg,
      visual: template`<ul class="bento-pills">
          ${importFormats.map(({ name, ext }) => template`<li><span>${escape(name)}</span><code dir="ltr">${escape(ext)}</code></li>`)}
        </ul>`,
      links: [{ href: docs("editor/import.html"), label: t.landing.importLink }],
    },
    {
      id: "ai",
      icon: computeIcon,
      title: t.landing.aiTitle,
      body: t.landing.aiBody,
      background: aiSymbolicBg,
      visual: featureTiles([
        { icon: camera3dIcon, name: t.landing.aiCamera },
        { icon: sttIcon, name: t.landing.aiStt },
        { icon: ttsIcon, name: t.landing.aiTts },
        { icon: ocrIcon, name: t.landing.aiOcr },
        { icon: videoGenIcon, name: t.landing.aiVideo },
        { icon: audioGenIcon, name: t.landing.aiAudio },
        { icon: sourceIcon, name: t.landing.aiAutocomplete },
        { icon: cliIcon, name: t.landing.aiCli },
      ]),
      links: [
        { href: docs("compute-server/index.html"), label: t.sections.computeServer },
        { href: docs("editor/integrations/copilot.html"), label: "GitHub Copilot" },
      ],
    },
    {
      id: "more",
      icon: docsIcon,
      title: t.landing.moreTitle,
      body: t.landing.moreBody,
      visual: featureTiles([
        { icon: modifiersIcon, name: t.landing.moreModifiers },
        { icon: captionsIcon, name: t.landing.moreCaptions },
        { icon: effectsIcon, name: t.landing.moreEffects },
        { icon: recordIcon, name: t.landing.moreRecording },
      ]),
      links: [{ href: docs(""), label: t.landing.documentation }],
    },
  ];
  return createComponent(SiteDocument, {
    locale,
    title: "Shrimply",
    head: template`<meta name="description" content="${attr(t.landing.description)}">${alternateLinks(localeUrl)}
      <script defer src="${hostedDocsUrl("_static/install.js")}"></script>`,
    children: template`${createComponent(SiteHeader, {
      locale,
      languagePicker: createComponent(LanguagePicker, { locale, localeUrl, label: t.language }),
    })}
  <main class="landing">
    <section class="landing-hero" aria-labelledby="landing-title">
      <div class="hero-intro">
        <div class="hero-heading">
          <img class="hero-icon" src="${hostedDocsUrl("_static/shrimply.svg")}" width="128" height="128" alt="">
          <h1 id="landing-title">Shrimply <span>${escape(t.landing.tagline)}</span></h1>
        </div>
        <p>${escape(t.landing.description)}</p>
        <div class="hero-actions">
          <a class="action-link primary" href="#install">${installIcon}${escape(t.landing.install)}</a>
          <a class="action-link" href="${attr(docs(""))}">${docsIcon}${escape(t.landing.documentation)}</a>
        </div>
      </div>
      <div class="hero-preview">
        <img class="landing-screenshot" src="${hostedDocsUrl("img/editor-overview.png")}" width="1150" height="791"
          alt="${attr(t.landing.screenshotAlt)}">
      </div>
    </section>
    <section class="landing-install" id="install" aria-labelledby="install-title">
      <h2 id="install-title">${escape(t.landing.installHeading)}</h2>
      <p>${escape(t.landing.preAlpha)}</p>
      <fieldset class="installation" aria-label="${attr(t.landing.installPlatform)}">
        ${platforms.map(({ id, name, steps, guide = docs("editor/" + id + ".html"), guideLabel = t.landing.platformGuide.replace("{platform}", name) }) => template`
          <input type="radio" name="install-platform" id="install-${id}" aria-controls="install-${id}-instructions"${id === "linux" ? " checked" : ""}>
          <label for="install-${id}" id="install-${id}-label">${name}</label>
          <section class="install-panel" id="install-${id}-instructions" aria-labelledby="install-${id}-label">
            ${steps}
            <a href="${attr(guide)}">${escape(guideLabel)}</a>
          </section>`)}
      </fieldset>
    </section>
    <section class="landing-bento">
      <div class="bento-grid">
        ${bentoCards.map((card) => createComponent(BentoCard, card))}
      </div>
    </section>
    <nav class="landing-links" aria-label="${attr(t.landing.projectLinks)}">
      <a class="landing-card" href="${repository}">${escape(t.landing.viewSource)}${sourceIcon}</a>
      <a class="landing-card" href="${discussion}">${escape(t.landing.discussion)}${discussionIcon}</a>
    </nav>
  </main>
  <footer class="landing-footer">
    <nav aria-label="${attr(t.landing.footerNav)}">
      <section>
        <h2>${escape(t.landing.documentation)}</h2>
        <ul>
          <li><a href="${attr(docs(""))}">${escape(t.landing.overview)}</a></li>
          <li><a href="${attr(docs("ebi/quickstart.html"))}">Ebi</a></li>
        </ul>
      </section>
      <section>
        <h2>${escape(t.landing.community)}</h2>
        <ul><li><a href="${discussion}">${escape(t.landing.discussion)}</a></li></ul>
      </section>
      <section>
        <h2>${escape(t.landing.project)}</h2>
        <ul>
          <li><a href="${repository}">GitHub</a></li>
          <li><a href="${attr(docs("licenses.html"))}">${escape(t.landing.licenses)}</a></li>
        </ul>
      </section>
    </nav>
  </footer>`,
  });
}

function Layout({ locale, id, title, html, headings, pages, searchIndex, previous, next }: Page) {
  const t = messages[locale];
  const home = id === "index";
  const search = id === "search";
  const prefix = localePrefix(locale);
  const pageDir = posix.dirname(prefix + id);
  const assetUrl = (path: string) => posix.relative(pageDir, path);
  const docsUrl = (path: string) => posix.relative(posix.dirname(id), path);
  const pageUrl = (page: string) => attr(docsUrl(page + ".html"));
  const localeUrl = (code: LocaleCode) => posix.relative(pageDir, localePrefix(code) + id + ".html");
  const editUrl = locale === defaultLocale
    ? `${repository}/edit/main/docs/source/${encodeURI(id)}.md`
    : `${repository}/edit/main/docs/locales/${locale}/${encodeURI(id)}.md`;
  const pageTitle = (page: string) => escape(page === "index" ? t.home : pages.get(page)!.title);
  const link = (page: string) => {
    const label = page.endsWith("/install") ? escape(t.installation)
      : page.endsWith("/development") ? escape(t.development)
      : pageTitle(page);
    return template`<a href="${pageUrl(page)}"${id === page ? ' aria-current="page"' : ""}>${label}</a>`;
  };
  const pager = (rel: string, page: string, label: string) => template`
    <a rel="${rel}" href="${pageUrl(page)}">
      ${chevron}<span><small>${escape(label)}</small>${pageTitle(page)}</span>
    </a>`;

  function navItem(page: string): ReturnType<typeof template> {
    const subpages = children[page];
    return subpages ? template`<li class="branch">
      ${link(page)}
      <details${pageTree(page).includes(id) ? " open" : ""}>
        <summary aria-label="${attr(t.subpagesOf.replace("{title}", pages.get(page)!.title))}">${chevron}</summary>
        <ul>${subpages.map(navItem)}</ul>
      </details>
    </li>` : template`<li>${link(page)}</li>`;
  }

  const navigation = sections.map((section) => template`
    <p class="nav-caption">${escape(t.sections[section.key])}</p>
    <ul>${section.pages.map(navItem)}</ul>`);

  const alternates = search ? "" : alternateLinks(
    (code) => "/docs/" + localePrefix(code) + (home ? "" : id + ".html"),
  );

  return createComponent(SiteDocument, {
    locale,
    title: home ? t.docsTitle : title + " · " + t.docsTitle,
    assetUrl,
    head: template`<meta property="og:title" content="${attr(title)}">
  <meta property="og:site_name" content="${attr(t.docsTitle)}">
  <meta property="og:image" content="${origin}/docs/_static/shrimply.svg">${alternates}
  <link rel="stylesheet" href="${attr(assetUrl("_ebi/playground.css"))}">
  <script defer src="${attr(assetUrl("_static/browser.js"))}"></script>`,
    children: template`<a class="skip-link" href="#main">${escape(t.skipToContent)}</a>
  <div class="site">
    ${createComponent(SiteHeader, { locale, docsUrl })}
    <aside class="sidebar" id="sidebar">
      <div class="sidebar-content">
        <nav class="site-nav" aria-label="${attr(t.documentationNav)}">${navigation}</nav>
      </div>
    </aside>
    <div class="sidebar-scrim" aria-hidden="true"></div>
    <div id="page-content">
    <div class="toolbar">
      ${createComponent(LanguagePicker, { locale, localeUrl, label: t.language })}
      ${search ? "" : template`<a class="edit-link" rel="edit" href="${attr(editUrl)}"
        aria-label="${attr(t.editPage)}" title="${attr(t.editPage)}">${pencil}</a>`}
    </div>
    ${!home && headings.length ? template`<aside class="toc">
      <details open>
        <summary>${escape(t.onThisPage)}${chevron}</summary>
        <nav aria-label="${attr(t.onThisPage)}">
          <ul>${headings.map(({ id, title, level }) => template`<li data-level="${level}"><a href="#${attr(encodeURIComponent(id))}">${escape(title)}</a></li>`)}</ul>
        </nav>
      </details>
    </aside>` : ""}
    <main id="main" tabindex="-1" data-page="${attr(id)}">
      ${search ? template`<h1>${escape(t.searchTitle)}</h1>
        <p id="search-status" role="status"
          data-one="${attr(t.searchOne)}"
          data-many="${attr(t.searchMany)}"
          data-empty="${attr(t.searchEmpty)}"
          data-unavailable="${attr(t.searchUnavailable)}"></p>
        <ol id="search-results"></ol>
        <script type="application/json" id="search-index">${searchIndex}</script>` : ssr(html!)}
      ${previous || next ? template`<nav class="related" aria-label="${attr(t.adjacentPages)}">
        ${previous ? pager("prev", previous, t.previous) : ""}
        ${next ? pager("next", next, t.next) : ""}
      </nav>` : ""}
    </main>
    </div>
  </div>`,
  });
}

const render = (component: () => ReturnType<typeof template>) =>
  "<!doctype html>\n" + renderToString(component, { noScripts: true });

export function renderPage(page: Page) {
  return render(() => createComponent(Layout, page));
}

export function renderLanding(installation: Installation & { locale: LocaleCode }) {
  return render(() => createComponent(Landing, installation));
}
