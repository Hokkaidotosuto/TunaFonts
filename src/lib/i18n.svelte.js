// t("clave", { var }) en cualquier componente. Lee ajustes.idioma, así que lo
// que lo use se repinta solo al cambiar de idioma.
import { ajustes } from "./ajustes.svelte.js";
import es from "../i18n/es.js";
import en from "../i18n/en.js";
import zh from "../i18n/zh.js";
import pt from "../i18n/pt.js";
import ja from "../i18n/ja.js";

const TEXTOS = { es, en, zh, pt, ja };

// Cualquier valor que no sea una traducción conocida cae al español, que es el
// idioma original del proyecto.
export const idioma = () => (ajustes.idioma in TEXTOS ? ajustes.idioma : "es");

// Con { n: 1 } se usa «clave.1» si el idioma la tiene («1 activada.» y no
// «1 activadas.»); si no, la normal, que ya vale para el singular.
export function t(clave, vars) {
  const textos = TEXTOS[idioma()];
  const una = vars?.n === 1 ? textos[clave + ".1"] : undefined;
  let texto = una ?? textos[clave] ?? es[clave] ?? clave;
  if (vars) for (const [k, v] of Object.entries(vars)) texto = texto.replaceAll(`{${k}}`, v);
  return texto;
}

const LOCALES = { es: "es-ES", en: "en-US", zh: "zh-CN", pt: "pt-BR", ja: "ja-JP" };

export const locale = () => LOCALES[idioma()];

$effect.root(() => {
  $effect(() => {
    document.documentElement.lang = idioma();
  });
});
