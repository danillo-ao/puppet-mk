import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en.json";
import ptBR from "./locales/pt-BR.json";

export const languages = ["en", "pt-BR"] as const;
/** "system" follows the OS language. */
export type LanguageChoice = "system" | (typeof languages)[number];

const KEY = "language";
const system = () => (navigator.language.startsWith("pt") ? "pt-BR" : "en");

/** Per machine, not synced: each computer's user picks their own (spec 8). */
export function languageChoice(): LanguageChoice {
  try {
    const v = localStorage.getItem(KEY);
    if (v && (languages as readonly string[]).includes(v)) return v as LanguageChoice;
  } catch {
    // Storage unavailable: follow the OS.
  }
  return "system";
}

export async function chooseLanguage(choice: LanguageChoice) {
  try {
    if (choice === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, choice);
  } catch {
    // Applies for this session only.
  }
  await i18n.changeLanguage(choice === "system" ? system() : choice);
  document.documentElement.lang = i18n.language;
}

const initial = languageChoice();

i18n.use(initReactI18next).init({
  resources: { en: { translation: en }, "pt-BR": { translation: ptBR } },
  lng: initial === "system" ? system() : initial,
  supportedLngs: [...languages],
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});

document.documentElement.lang = i18n.language;

export default i18n;
