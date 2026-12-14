import ui from "./locales/ui.toml";

export const defaultLocale = "en" as const;

export type LocaleCode =
  | "en" | "es" | "fr" | "de" | "ja" | "zh-CN" | "zh-TW"
  | "ko" | "pt" | "ru" | "tr" | "it" | "id" | "pl" | "ar";

export type Locale = {
  code: LocaleCode;
  name: string;
  dir: "ltr" | "rtl";
};

export type SectionKey = "editor" | "ebi" | "computeServer" | "projectServer" | "project";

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
    comingSoon: string;
    platformGuide: string;
    projectLinks: string;
    viewSource: string;
    discussion: string;
    footerNav: string;
    overview: string;
    community: string;
    project: string;
    licenses: string;
  };
};

function placeholders(text: string): string {
  return [...text.matchAll(/\{[a-z]+\}/g)].map((m) => m[0]).sort().join(",");
}

function assertStringRecord(
  value: unknown,
  reference: Record<string, string>,
  path: string,
) {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new Error(`${path} must be a table`);
  }
  const record = value as Record<string, unknown>;
  const expected = Object.keys(reference);
  for (const key of expected) {
    const entry = record[key];
    if (typeof entry !== "string" || !entry.trim()) {
      throw new Error(`${path}.${key} must be a non-empty string`);
    }
    if (placeholders(entry) !== placeholders(reference[key])) {
      throw new Error(`${path}.${key} placeholders do not match ${defaultLocale}`);
    }
  }
  for (const key of Object.keys(record)) {
    if (!(key in reference)) throw new Error(`${path}.${key} is unexpected`);
  }
}

function validateUi(raw: unknown): { locales: readonly Locale[]; messages: Record<LocaleCode, UiMessages> } {
  if (!raw || typeof raw !== "object") throw new Error("docs/locales/ui.toml must be a table");
  const { locales: rawLocales, messages: rawMessages } = raw as Record<string, unknown>;
  if (!Array.isArray(rawLocales) || !rawLocales.length) {
    throw new Error("docs/locales/ui.toml must define [[locales]]");
  }
  const seen = new Set<string>();
  for (const [index, entry] of rawLocales.entries()) {
    if (!entry || typeof entry !== "object") throw new Error(`locales[${index}] must be a table`);
    const { code, name, dir } = entry as Record<string, unknown>;
    if (typeof code !== "string" || !code.trim()) throw new Error(`locales[${index}].code must be a non-empty string`);
    if (typeof name !== "string" || !name.trim()) throw new Error(`locales[${index}].name must be a non-empty string`);
    if (dir !== "ltr" && dir !== "rtl") throw new Error(`locales[${index}].dir must be "ltr" or "rtl"`);
    if (seen.has(code)) throw new Error(`Duplicate locale ${code}`);
    seen.add(code);
  }
  if (!seen.has(defaultLocale)) throw new Error(`Missing default locale ${defaultLocale}`);
  if (!rawMessages || typeof rawMessages !== "object" || Array.isArray(rawMessages)) {
    throw new Error("docs/locales/ui.toml must define [messages]");
  }
  const msgs = rawMessages as Record<string, unknown>;
  const base = msgs[defaultLocale] as Record<string, unknown> | undefined;
  if (!base || typeof base !== "object") throw new Error(`Missing [messages.${defaultLocale}]`);
  const baseTop: Record<string, string> = {};
  for (const [k, v] of Object.entries(base)) {
    if (k !== "sections" && k !== "landing") {
      if (typeof v !== "string" || !v.trim()) throw new Error(`messages.${defaultLocale}.${k} must be a non-empty string`);
      baseTop[k] = v;
    }
  }
  const baseSections = base.sections as Record<string, string>;
  const baseLanding = base.landing as Record<string, string>;
  assertStringRecord(baseSections, baseSections, `messages.${defaultLocale}.sections`);
  assertStringRecord(baseLanding, baseLanding, `messages.${defaultLocale}.landing`);

  for (const code of seen) {
    const entry = msgs[code];
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) {
      throw new Error(`Missing [messages.${code}]`);
    }
    const { sections, landing, ...top } = entry as Record<string, unknown>;
    assertStringRecord(top, baseTop, `messages.${code}`);
    assertStringRecord(sections, baseSections, `messages.${code}.sections`);
    assertStringRecord(landing, baseLanding, `messages.${code}.landing`);
  }
  for (const code of Object.keys(msgs)) {
    if (!seen.has(code)) throw new Error(`Unexpected [messages.${code}]`);
  }
  return {
    locales: rawLocales as readonly Locale[],
    messages: msgs as Record<LocaleCode, UiMessages>,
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
