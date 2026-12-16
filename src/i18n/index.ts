import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./en.json";
import zh from "./zh.json";

void i18n.use(initReactI18next).init({
  resources: {
    "zh-CN": { translation: zh },
    "en-US": { translation: en },
  },
  lng: "zh-CN",
  fallbackLng: "en-US",
  interpolation: {
    escapeValue: false,
  },
});

/** #49 a11y：界面语言变化时同步 `<html lang>`。 */
function syncHtmlLang(language: string): void {
  if (typeof document !== "undefined") {
    document.documentElement.lang = language;
  }
}

i18n.on("languageChanged", syncHtmlLang);
syncHtmlLang(i18n.language || "zh-CN");

export default i18n;
