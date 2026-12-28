const localeStorageKey = "shrimply-docs-locale";

function normalizeLocale(tag: string) {
  const parts = tag.replaceAll("_", "-").toLowerCase().split(/[-@]/);
  const language = parts[0];
  if (language === "zh") {
    if (parts.includes("hans")) return "zh-CN";
    return parts.some((part) => part === "hant" || part === "tw" || part === "hk" || part === "mo")
      ? "zh-TW" : "zh-CN";
  }
  if (language === "iw") return "he";
  return language;
}

function readStoredLocale() {
  try {
    return localStorage.getItem(localeStorageKey);
  } catch {
    return null;
  }
}

function writeStoredLocale(locale: string) {
  try {
    localStorage.setItem(localeStorageKey, locale);
  } catch {
    // Storage may be unavailable in restricted contexts.
  }
}

function localeDestination(link: HTMLAnchorElement) {
  const destination = new URL(link.href);
  if (location.search && !destination.search) destination.search = location.search;
  if (location.hash && !destination.hash) destination.hash = location.hash;
  return destination;
}

function browserLanguage(links: Map<string, HTMLAnchorElement>, fallback: string) {
  const preferred = navigator.languages?.length ? navigator.languages : [navigator.language];
  for (const tag of preferred) {
    const link = links.get(normalizeLocale(tag));
    if (link) return link;
  }
  return links.get(fallback)!;
}

export function initLanguagePicker(root: ParentNode = document) {
  const picker = root.querySelector<HTMLElement>(".language-picker")!;
  const button = picker.querySelector<HTMLButtonElement>("[data-system-language]")!;
  const system = button.dataset.systemLanguage!;
  const fallback = button.dataset.defaultLanguage!;
  const links = new Map(Array.from(picker.querySelectorAll<HTMLAnchorElement>("a[hreflang]"), link => [link.hreflang, link] as const));
  const preferred = () => browserLanguage(links, fallback);
  button.hidden = false;
  button.onclick = () => {
    writeStoredLocale(system);
    location.assign(localeDestination(preferred()).href);
  };

  const saved = readStoredLocale();
  const automatic = !saved || saved === system;
  const target = automatic ? preferred() : links.get(saved);
  if (automatic && target?.hreflang === document.documentElement.lang) {
    target.removeAttribute("aria-current");
    button.setAttribute("aria-current", "true");
  }
  if (root !== document || !target || target.hreflang === document.documentElement.lang) return;
  if (!["http:", "https:"].includes(location.protocol)) return;
  if (document.documentElement.dataset.locale && saved !== system) return;
  const navigation = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined;
  if (navigation?.type === "back_forward") return;
  if (!saved) {
    // An automatic redirect must leave the reader able to switch back to English.
    try {
      localStorage.setItem(localeStorageKey, "");
      localStorage.removeItem(localeStorageKey);
    } catch {
      return;
    }
  }
  location.replace(localeDestination(target).href);
}

initLanguagePicker();

document.addEventListener("click", (event) => {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  const link = (event.target as Element | null)?.closest<HTMLAnchorElement>(".language-picker a");
  if (!link) return;
  const chosen = link.getAttribute("hreflang");
  if (chosen) writeStoredLocale(chosen);
  if (!location.search && !location.hash) return;
  const destination = localeDestination(link);
  if (destination.href !== link.href) {
    event.preventDefault();
    location.assign(destination.href);
  }
});
