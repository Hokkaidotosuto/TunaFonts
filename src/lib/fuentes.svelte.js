// Las fuentes instaladas: se pintan al momento desde la caché de Rust y luego
// se comprueba en segundo plano si ha cambiado algo.
import { enTauri, ajustes } from "./ajustes.svelte.js";
import { avisar } from "./avisos.svelte.js";
import { t } from "./i18n.svelte.js";

export const fuentes = $state({
  lista: [],
  // true hasta tener algo que enseñar (primera vez sin caché).
  cargando: true,
  // Tarda más de 150 ms: ahora sí, esqueleto.
  esqueleto: false,
  // Ocupado activando/desactivando/instalando.
  ocupado: false,
});

let invocar = null;
async function llamar(cmd, args) {
  if (!enTauri) return demo(cmd, args);
  if (!invocar) invocar = (await import("@tauri-apps/api/core")).invoke;
  return invocar(cmd, args);
}

// Cada cara se pinta con un @font-face propio: primero local("nombre completo")
// (la fuente instalada, sin cargar nada) y, si Windows no la tiene (desactivada,
// de carpeta, recién instalada), sus bytes leídos por Rust. Así sale siempre la
// cara exacta, cosa que pedirla por familia no garantiza.
//
// Los bytes van en un `blob:` y no en una `url(asset:…)` a propósito: si el
// webview abre el archivo, lo deja ocupado y después ni la papelera lo acepta
// (da 124, «ruta no válida») ni se puede renombrar. Leyéndolo en Rust y
// cerrando el archivo en el acto, nadie más lo tiene abierto.
const caras = new Map();
let convertir = null;

/** Sube cuando llega una cara nueva de Rust, para que las filas se repinten. */
export const carasEstado = $state({ version: 0 });

const blobDe = new Map(); // ruta en minúsculas -> blob: | null (no se pudo)
const pedidas = new Set();
const reintentos = new Set();
const TOPE = 32 * 1024 * 1024;

function pedirBytes(ruta) {
  const k = ruta.toLowerCase();
  if (!enTauri || blobDe.has(k) || pedidas.has(k)) return;
  pedidas.add(k);
  let reintentando = false;
  llamar("fuente_bytes", { ruta })
    .then((datos) => {
      const buf = datos instanceof ArrayBuffer || ArrayBuffer.isView(datos) ? datos : new Uint8Array(datos ?? []);
      if (!buf.byteLength || buf.byteLength > TOPE) {
        blobDe.set(k, null);
        carasEstado.version++;
        return;
      }
      blobDe.set(k, URL.createObjectURL(new Blob([buf])));
      carasEstado.version++;
    })
    .catch(() => {
      // Un fallo suelto del IPC no debe llevarnos al `asset:` —eso vuelve a
      // dejar el archivo ocupado y la papelera lo rechaza—: se reintenta una vez.
      if (!reintentos.has(k)) {
        reintentos.add(k);
        reintentando = true;
        setTimeout(() => {
          pedidas.delete(k);
          pedirBytes(ruta);
        }, 350);
        return;
      }
      blobDe.set(k, null);
      carasEstado.version++;
    })
    .finally(() => {
      if (!reintentando) pedidas.delete(k);
    });
}

let _hoja = null;
function hoja() {
  if (!_hoja) {
    const el = document.createElement("style");
    document.head.appendChild(el);
    _hoja = el.sheet;
  }
  return _hoja;
}

const css = (n) => `"${String(n).replace(/["\\]/g, "")}"`;
const puestas = new Set();

function cara(e, local) {
  const peso = e.peso || 400;
  const estilo = e.cursiva ? "italic" : "normal";
  const k = `${e.archivo}|${e.completo}|${peso}|${estilo}|${local}`;
  let id = caras.get(k);
  if (id === undefined) {
    id = "tf" + caras.size;
    caras.set(k, id);
  }
  if (puestas.has(id)) return id;
  const src = [];
  if (local && e.completo) src.push(`local(${css(e.completo)})`);
  if (local) {
    // Instalada: `local()` acierta; el archivo queda como red de seguridad.
    if (convertir) src.push(`url("${convertir(e.archivo)}")`);
  } else {
    const bytes = blobDe.get(e.archivo.toLowerCase());
    if (bytes) src.push(`url("${bytes}")`);
    else if (bytes === null) {
      // Ya se intentó y no se pudo: al archivo, como antes.
      if (convertir) src.push(`url("${convertir(e.archivo)}")`);
    } else {
      // Todavía no han llegado: se piden y, cuando lleguen, esto se repinta.
      pedirBytes(e.archivo);
    }
  }
  if (!src.length) return id; // sin fuente todavía: cae a la familia de reserva
  // Sin `font-weight` ni `font-style`, el navegador da la cara por 400 normal y, cuando
  // el elemento pide 600-900, sintetiza la negrita encima del contorno Regular. En una
  // familia de muchos pesos (Tusker Grotesk, 30 caras) eso pinta el mismo dibujo 30 veces:
  // las que van de Semibold a Super nunca se llegan a ver. Declarar el peso real hace que
  // la petición case con la cara en vez de falsearla.
  hoja().insertRule(
    `@font-face{font-family:"${id}";src:${src.join(",")};font-weight:${peso};font-style:${estilo};font-display:block;}`,
    hoja().cssRules.length
  );
  puestas.add(id);
  return id;
}

/** font-family (y peso/estilo) para pintar la vista previa de una familia. */
export function estiloDe(f, estilo = null) {
  void carasEstado.version; // dependencia: al llegar una cara, las filas se repintan
  const e = estilo ?? f.estilos[0];
  if (!e) return { familia: `${css(f.nombre)}, var(--sans)`, peso: 400, cursiva: false };
  // Las de carpetas y las desactivadas no están en Windows: sus bytes.
  const local = f.activa && f.origen !== "car";
  return { familia: `${css(cara(e, local))}, ${css(e.familia_win)}, var(--sans)`, peso: e.peso, cursiva: e.cursiva };
}

// La lista tal como llega de Rust; encima se aplican las categorías puestas a mano.
let cruda = [];
const conCategorias = (lista) =>
  lista.map((f) => {
    const c = ajustes.categorias?.[f.nombre];
    return c && c !== f.categoria ? { ...f, categoria: c, categoriaAuto: f.categoria, subcategoria: "" } : f;
  });

/** Pone la categoría a mano (o la automática, con `cat` = null) a estas familias. */
export function ponerCategoria(nombres, cat) {
  const m = { ...(ajustes.categorias ?? {}) };
  for (const n of nombres) {
    if (cat) m[n] = cat;
    else delete m[n];
  }
  ajustes.categorias = m;
  fuentes.lista = conCategorias(cruda);
}

function poner(lista) {
  cruda = lista;
  fuentes.lista = conCategorias(lista);
  fuentes.cargando = false;
  fuentes.esqueleto = false;
}

const avisadas = new Set();
function avisarErrores(lista) {
  const nuevas = lista.filter((f) => f.error && !avisadas.has(f.archivo));
  nuevas.forEach((f) => avisadas.add(f.archivo));
  if (nuevas.length === 1) avisar("err", t("err.leer", { n: nuevas[0].nombre }), nuevas[0].error);
  else if (nuevas.length > 1) avisar("err", t("err.leerVarias", { n: nuevas.length }), t("err.leerTexto"));
}

export async function iniciarFuentes() {
  if (enTauri) convertir = (await import("@tauri-apps/api/core")).convertFileSrc;
  const tarde = setTimeout(() => fuentes.cargando && (fuentes.esqueleto = true), 150);
  try {
    const guardadas = await llamar("fuentes_guardadas");
    if (guardadas.length) poner(guardadas);
  } catch {}
  await actualizarFuentes();
  clearTimeout(tarde);
  if (enTauri) {
    const { listen } = await import("@tauri-apps/api/event");
    listen("fuentes-cambiadas", () => actualizarFuentes());
  }
}

export async function actualizarFuentes() {
  try {
    const r = await llamar("fuentes_actualizar");
    poner(r.familias);
    avisarErrores(r.familias);
  } catch (e) {
    fuentes.cargando = false;
    avisar("err", t("err.lista"), String(e));
  }
}

function resumen(r, accion) {
  const x = r.resultado;
  if (x.cancelado) {
    avisar("warn", t("aviso.sinPermisos"), t("aviso.sinPermisosTexto"));
  }
  if (x.errores.length) {
    avisar("err", x.errores.length === 1 ? t("err.una") : t("err.varias", { n: x.errores.length }), x.errores[0]);
  }
  return x;
}

/** Manda a la papelera las familias instaladas para este usuario. */
export async function desinstalar(nombres) {
  fuentes.ocupado = true;
  try {
    const r = await llamar("desinstalar", { familias: nombres });
    poner(r.familias);
    return resumen(r);
  } catch (e) {
    avisar("err", t("err.una"), String(e));
    return null;
  } finally {
    fuentes.ocupado = false;
  }
}

/** Activa o desactiva familias. Devuelve el resultado de Rust. */
/** Activa estilos sueltos con `archivos` (rutas de esos estilos); sin él, la familia entera. */
export async function alternar(nombres, activar, desbloqueadas, archivos = null) {
  fuentes.ocupado = true;
  try {
    const r = await llamar("alternar", { familias: nombres, activar, desbloqueadas, archivos });
    poner(r.familias);
    const x = resumen(r);
    if (x.reiniciar) avisar("warn", t("aviso.reiniciar"), t("aviso.reiniciarTexto"));
    return x;
  } catch (e) {
    avisar("err", t("err.una"), String(e));
    return null;
  } finally {
    fuentes.ocupado = false;
  }
}

/** Si la familia está activa solo en parte: { a: estilos encendidos, n: total }; si no, null. */
export function estilosActivos(f) {
  if (!f.activa || !f.apagados?.length) return null;
  const n = f.estilos.length;
  const a = f.estilos.filter((s) => !f.apagados.includes(s.archivo)).length;
  return a < n ? { a, n } : null;
}

/** Todo lo de una carpeta vigilada (o subcarpeta), con sus subcarpetas. */
export async function alternarCarpeta(ruta, activar) {
  fuentes.ocupado = true;
  try {
    const r = await llamar("alternar_carpeta", { ruta, activar });
    poner(r.familias);
    return resumen(r);
  } catch (e) {
    avisar("err", t("err.una"), String(e));
    return null;
  } finally {
    fuentes.ocupado = false;
  }
}

export async function instalar(rutas, paraTodos) {
  fuentes.ocupado = true;
  try {
    const r = await llamar("instalar", { rutas, paraTodos });
    poner(r.familias);
    return resumen(r);
  } catch (e) {
    avisar("err", t("err.instalar"), String(e));
    return null;
  } finally {
    fuentes.ocupado = false;
  }
}

export async function restaurarSistema() {
  fuentes.ocupado = true;
  try {
    const r = await llamar("restaurar_sistema");
    poner(r.familias);
    return resumen(r);
  } finally {
    fuentes.ocupado = false;
  }
}

/** Para quien instale por su cuenta (Descubrir). */
export const ponerLista = (r) => poner(r.familias);

export const respaldadas = () => llamar("respaldadas");
export const caracteres = (ruta) => llamar("caracteres", { ruta });
export const mostrarEnExplorador = (ruta) => llamar("mostrar_en_explorador", { ruta }).catch(() => {});
export { llamar };

// Fuera de Tauri (vite en el navegador): unos datos de muestra para ver la interfaz.
// window.__DEMO__ (solo lo pone el script de capturas del README) sustituye los datos.
function demo(cmd, args) {
  const d = window.__DEMO__;
  if (d?.[cmd]) return Promise.resolve(typeof d[cmd] === "function" ? d[cmd](args) : d[cmd]);
  const fam = (nombre, categoria, origen, activa) => ({
    nombre, categoria, origen, activa, imprescindible: ["Arial", "Segoe UI", "Consolas"].includes(nombre),
    estilos: [{ nombre: "Regular", peso: 400, cursiva: false, archivo: nombre, familia_win: nombre, completo: nombre }],
    archivo: nombre, archivos: [nombre], error: null,
  });
  const lista = d?.fuentes ?? [
    fam("Segoe UI", "sans", "sis", true), fam("Arial", "sans", "sis", true), fam("Georgia", "serif", "sis", true),
    fam("Consolas", "mono", "sis", true), fam("Comic Sans MS", "script", "sis", true), fam("Impact", "display", "sis", true),
    fam("Courier New", "mono", "sis", true), fam("Times New Roman", "serif", "sis", true), fam("Gochi Hand", "script", "usu", true),
    fam("Archivo", "sans", "bib", false),
  ];
  if (cmd === "fuentes_guardadas") return Promise.resolve(lista);
  if (cmd === "fuentes_actualizar") return Promise.resolve({ familias: lista, leidas: 0 });
  if (cmd === "carpetas" || cmd === "carpetas_excluidas") return Promise.resolve([]);
  if (cmd === "respaldadas") return Promise.resolve(0);
  if (cmd === "caracteres") return Promise.resolve([...Array(94)].map((_, i) => 33 + i));
  return Promise.reject("solo en la app");
}
