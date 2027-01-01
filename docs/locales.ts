import languages from "../core/crates/i18n/languages.toml";
import labels from "../core/crates/i18n/locales/shared.toml";
import ebi from "./locales/ebi.toml";
import ui from "./locales/ui.toml";

export const defaultLocale: string = languages.default;
export const systemCode: string = languages.system.code;
export const systemLabels: Record<string, string> = labels[languages.system.name];
export type LocaleCode = string;

export type Locale = {
  code: LocaleCode;
  name: string;
  dir: "ltr" | "rtl";
};

export type SectionKey = (typeof requiredSectionKeys)[number];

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
    webApps: string;
    webEditor: string;
    community: string;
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
  "editor", "ebi", "servers", "projectServer", "project",
] as const;

const requiredLandingKeys = [
  "description", "tagline", "install", "documentation", "screenshotAlt",
  "installHeading", "preAlpha", "installPlatform", "androidInstall", "androidAdd",
  "iosContribute", "contributing", "platformGuide", "projectLinks", "viewSource", "discussion",
  "footerNav", "overview", "webApps", "webEditor", "community", "licenses",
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

function validateUi(): { locales: readonly Locale[]; messages: Record<LocaleCode, UiMessages> } {
  const rawLocales = languages.locales;
  const rawMessages: unknown = structuredClone(ui.messages);
  if (!Array.isArray(rawLocales) || !rawLocales.length) {
    throw new Error("languages.toml must define locales");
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
    if (code === systemCode || !systemLabels[code]) throw new Error(`Invalid language choice ${code}`);
    seen.add(code);
  }
  if (!seen.has(defaultLocale)) throw new Error(`Missing default locale ${defaultLocale}`);
  if (!isRecord(rawMessages)) throw new Error("docs/locales/ui.toml must define [messages]");

  const { sections, landing, ...top } = ui.shared;
  for (const code of seen) {
    const entry = rawMessages[code];
    if (!isRecord(entry)) throw new Error(`Missing [messages.${code}]`);
    for (const [target, fields] of [[entry, top], [entry.sections, sections], [entry.landing, landing]] as const) {
      if (!isRecord(target)) throw new Error(`Missing translation group for ${code}`);
      for (const [field, key] of Object.entries(fields)) {
        if (field in target) throw new Error(`${field} is already provided by the editor catalog`);
        target[field] = labels[key][code];
      }
    }
  }

  const base = rawMessages[defaultLocale] as Record<string, unknown>;
  const { sections: baseSectionsRaw, landing: baseLandingRaw, ...baseTopRaw } = base;
  const baseTop = assertStringRecord(baseTopRaw, requiredTopKeys, `messages.${defaultLocale}`);
  const baseSections = assertStringRecord(baseSectionsRaw, requiredSectionKeys, `messages.${defaultLocale}.sections`);
  const baseLanding = assertStringRecord(baseLandingRaw, requiredLandingKeys, `messages.${defaultLocale}.landing`);

  for (const code of seen) {
    if (code === defaultLocale) continue;
    const entry = rawMessages[code];
    const { sections, landing, ...top } = entry as Record<string, unknown>;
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

const validated = validateUi();
export const locales = validated.locales;
export const messages = validated.messages;

const { shared, ...ebiLabels } = ebi;
for (const key of shared) {
  if (key in ebiLabels) throw new Error(`Duplicate Ebi label: ${key}`);
  ebiLabels[key] = labels[key];
}
const codes = locales.map(({ code }) => code);
export const ebiMessages: Record<LocaleCode, Record<string, string>> = Object.fromEntries(codes.map(code => [code, {}]));
for (const [key, translations] of Object.entries(ebiLabels)) {
  const values = assertStringRecord(translations, codes, `ebi.${key}`);
  for (const code of codes) {
    if (placeholders(key) !== placeholders(values[code])) throw new Error(`Invalid placeholders for ${key} in ${code}`);
    ebiMessages[code][key] = values[code];
  }
}

export function localePrefix(locale: LocaleCode): string {
  return locale === defaultLocale ? "" : locale + "/";
}

export function localeInfo(locale: LocaleCode): Locale {
  return locales.find((item) => item.code === locale)!;
}
