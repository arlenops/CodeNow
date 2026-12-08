// CodeNow UI strings, kept in their own i18next namespace ("codenow") so the
// upstream locale files (src/i18n/locales/*.json) stay untouched and merge cleanly.
import i18n, { ensureLocaleLoaded } from "@/i18n";
import { LANGUAGES, type Language } from "@/i18n/languages";
import { settingsApi } from "@/lib/api/settings";
import { en, zh } from "./locales";

export const NS = "codenow";

/** Languages the CodeNow UI offers; every other upstream language shows English. */
export const CODENOW_LANGUAGES = [
  { id: "zh", label: "简体中文" },
  { id: "en", label: "English" },
] as const;

for (const { id } of LANGUAGES) {
  const dict = id === "zh" || id === "zh-TW" ? zh : en;
  i18n.addResourceBundle(id, NS, dict, true, true);
}

/** Labels for payment methods the site config lists; unknown ids are shown as-is. */
export function methodLabel(t: (key: string) => string, method: string) {
  const key = `account.methods.${method}`;
  const label = t(key);
  return label === key ? method : label;
}

/**
 * Switch the UI language and remember it. Startup re-applies the language saved in
 * the backend settings (src/main.tsx → syncLanguageFromSettings), so save it there too.
 */
export async function changeLanguage(language: Language): Promise<void> {
  await ensureLocaleLoaded(language);
  await i18n.changeLanguage(language);
  try {
    window.localStorage.setItem("language", language);
    const settings = await settingsApi.get();
    await settingsApi.save({ ...settings, language });
  } catch (error) {
    console.warn("[codenow] could not persist language", error);
  }
}
