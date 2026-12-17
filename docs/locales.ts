import ui from "./locales/ui.toml";

export const defaultLocale = "en" as const;

export type LocaleCode =
  | "en" | "es" | "fr" | "de" | "ja" | "zh-CN" | "zh-TW"
  | "ko" | "pt" | "ru" | "tr" | "it" | "id" | "pl" | "ar" | "vi" | "hi" | "he";

export type Locale = {
  code: LocaleCode;
  name: string;
  dir: "ltr" | "rtl";
};

export type SectionKey = "editor" | "ebi" | "servers" | "computeServer" | "projectServer" | "project";

export type UiMessages = {
  docsTitle: string;
  skipToContent: string;
  navToggle: string;
  mainNav: string;
  docs: string;
  searchDocs: string;
  searchPlaceholder: string;
  documentationNav: string;
  home: string;
  installation: string;
  development: string;
  subpagesOf: string;
  language: string;
  editPage: string;
  onThisPage: string;
  adjacentPages: string;
  previous: string;
  next: string;
  searchTitle: string;
  searchOne: string;
  searchMany: string;
  searchEmpty: string;
  searchUnavailable: string;
  sections: Record<SectionKey, string>;
  landing: {
    description: string;
    tagline: string;
    install: string;
    documentation: string;
    screenshotAlt: string;
    installHeading: string;
    preAlpha: string;
    installPlatform: string;
    androidInstall: string;
    androidAdd: string;
    iosContribute: string;
    contributing: string;
    platformGuide: string;
    projectLinks: string;
    viewSource: string;
    discussion: string;
    footerNav: string;
    overview: string;
    community: string;
    project: string;
    licenses: string;
    openTitle: string;
    openBody: string;
    ebiTitle: string;
    ebiBody: string;
    ebiLink: string;
    integrationsTitle: string;
    integrationsBody: string;
    integrationsLink: string;
    importTitle: string;
    importBody: string;
    importLink: string;
    collabTitle: string;
    collabBody: string;
    aiTitle: string;
    aiBody: string;
    aiCamera: string;
    aiStt: string;
    aiTts: string;
    aiOcr: string;
    aiVideo: string;
    aiAudio: string;
    aiAutocomplete: string;
    aiCli: string;
    localAi: string;
    rawTitle: string;
    rawBody: string;
    rawLink: string;
    moreTitle: string;
    moreBody: string;
    moreModifiers: string;
    moreCaptions: string;
    moreEffects: string;
    moreRecording: string;
  };
};

const requiredTopKeys = [
  "docsTitle", "skipToContent", "navToggle", "mainNav", "docs", "searchDocs",
  "searchPlaceholder", "documentationNav", "home", "installation", "development",
  "subpagesOf", "language", "editPage", "onThisPage", "adjacentPages", "previous",
  "next", "searchTitle", "searchOne", "searchMany", "searchEmpty", "searchUnavailable",
] as const;

const requiredSectionKeys = [
  "editor", "ebi", "servers", "computeServer", "projectServer", "project",
] as const;

const requiredLandingKeys = [
  "description", "tagline", "install", "documentation", "screenshotAlt",
  "installHeading", "preAlpha", "installPlatform", "androidInstall", "androidAdd",
  "iosContribute", "contributing", "platformGuide", "projectLinks", "viewSource", "discussion",
  "footerNav", "overview", "community", "project", "licenses",
  "openTitle", "openBody", "ebiTitle", "ebiBody", "ebiLink",
  "integrationsTitle", "integrationsBody", "integrationsLink",
  "importTitle", "importBody", "importLink",
  "collabTitle", "collabBody",
  "aiTitle", "aiBody", "aiCamera", "aiStt", "aiTts", "aiOcr", "aiVideo", "aiAudio", "aiAutocomplete", "aiCli", "localAi",
  "rawTitle", "rawBody", "rawLink", "moreTitle", "moreBody", "moreModifiers", "moreCaptions", "moreEffects", "moreRecording",
] as const;

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function placeholders(text: string): string {
  return [...text.matchAll(/\{[^}]+\}/g)].map((m) => m[0]).sort().join(",");
}

function assertStringRecord(
  value: unknown,
  keys: readonly string[],
  path: string,
  reference?: Record<string, string>,
): Record<string, string> {
  if (!isRecord(value)) throw new Error(`${path} must be a table`);
  const result: Record<string, string> = {};
  const allowed = new Set(keys);
  for (const key of keys) {
    const entry = value[key];
    if (typeof entry !== "string" || !entry.trim()) {
      throw new Error(`${path}.${key} must be a non-empty string`);
    }
    if (reference && placeholders(entry) !== placeholders(reference[key])) {
      throw new Error(`${path}.${key} placeholders do not match ${defaultLocale}`);
    }
    result[key] = entry;
  }
  for (const key of Object.keys(value)) {
    if (!allowed.has(key)) throw new Error(`${path}.${key} is unexpected`);
  }
  return result;
}

function validateUi(raw: unknown): { locales: readonly Locale[]; messages: Record<LocaleCode, UiMessages> } {
  if (!isRecord(raw)) throw new Error("docs/locales/ui.toml must be a table");
  const { locales: rawLocales, messages: rawMessages } = raw;
  if (!Array.isArray(rawLocales) || !rawLocales.length) {
    throw new Error("docs/locales/ui.toml must define [[locales]]");
  }
  const seen = new Set<string>();
  for (const [index, entry] of rawLocales.entries()) {
    if (!isRecord(entry)) throw new Error(`locales[${index}] must be a table`);
    const { code, name, dir } = entry;
    if (typeof code !== "string" || !/^[A-Za-z0-9-]+$/.test(code)) {
      throw new Error(`locales[${index}].code must be a path-safe locale tag`);
    }
    if (typeof name !== "string" || !name.trim()) throw new Error(`locales[${index}].name must be a non-empty string`);
    if (dir !== "ltr" && dir !== "rtl") throw new Error(`locales[${index}].dir must be "ltr" or "rtl"`);
    if (seen.has(code)) throw new Error(`Duplicate locale ${code}`);
    seen.add(code);
  }
  if (!seen.has(defaultLocale)) throw new Error(`Missing default locale ${defaultLocale}`);
  if (!isRecord(rawMessages)) throw new Error("docs/locales/ui.toml must define [messages]");

  const base = rawMessages[defaultLocale];
  if (!isRecord(base)) throw new Error(`Missing [messages.${defaultLocale}]`);
  const { sections: baseSectionsRaw, landing: baseLandingRaw, ...baseTopRaw } = base;
  const baseTop = assertStringRecord(baseTopRaw, requiredTopKeys, `messages.${defaultLocale}`);
  const baseSections = assertStringRecord(baseSectionsRaw, requiredSectionKeys, `messages.${defaultLocale}.sections`);
  const baseLanding = assertStringRecord(baseLandingRaw, requiredLandingKeys, `messages.${defaultLocale}.landing`);

  for (const code of seen) {
    if (code === defaultLocale) continue;
    const entry = rawMessages[code];
    if (!isRecord(entry)) throw new Error(`Missing [messages.${code}]`);
    const { sections, landing, ...top } = entry;
    assertStringRecord(top, requiredTopKeys, `messages.${code}`, baseTop);
    assertStringRecord(sections, requiredSectionKeys, `messages.${code}.sections`, baseSections);
    assertStringRecord(landing, requiredLandingKeys, `messages.${code}.landing`, baseLanding);
  }
  for (const code of Object.keys(rawMessages)) {
    if (!seen.has(code)) throw new Error(`Unexpected [messages.${code}]`);
  }
  return {
    locales: rawLocales as readonly Locale[],
    messages: rawMessages as Record<LocaleCode, UiMessages>,
  };
}

const validated = validateUi(ui);
export const locales = validated.locales;
export const messages = validated.messages;

export function localePrefix(locale: LocaleCode): string {
  return locale === defaultLocale ? "" : locale + "/";
}

export function localeInfo(locale: LocaleCode): Locale {
  return locales.find((item) => item.code === locale)!;
}
