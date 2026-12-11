// Ajustes de la app. Se guardan con tauri-plugin-store en ajustes.json; Rust
// lee ese mismo archivo al arrancar y lo inyecta en window.__TUNA__ (ver
// src-tauri/src/lib.rs), así que el primer fotograma ya sale con el tema y el
// idioma buenos, sin esperar a nada.
import { LazyStore } from "@tauri-apps/plugin-store";
import { version as versionPaquete } from "../../package.json";

// Fuera de Tauri (vista previa en el navegador) la versión sale de package.json.
const inicio = window.__TUNA__ ?? { ajustes: {}, version: versionPaquete };

export const enTauri = "__TAURI_INTERNALS__" in window;
export const version = inicio.version;

export const ATAJOS = { buscar: "Ctrl+F", todas: "Ctrl+A", alternar: "Space" };

const POR_DEFECTO = {
  // null = el de Windows la primera vez; luego, el que elijas.
  tema: null,
  // El de Windows la primera vez (es si está en español, en para lo demás); luego, el que elijas.
  idioma: inicio.idiomaSistema ?? "en",
  // true en cuanto se elige el idioma a mano en ajustes (desde la 0.2.1).
  idiomaElegido: false,
  // usuario | todos (pide permisos)
  instalarPara: "usuario",
  // instaladas | favoritas
  alAbrir: "instaladas",
  // bandeja | salir: qué hace la X (en la bandeja, las carpetas vigiladas siguen disponibles)
  alCerrar: "bandeja",
  // Fuentes del sistema desbloqueadas (las imprescindibles, nunca).
  desbloqueadas: false,
  // Ver en la lista las del sistema que llevan candado (por defecto, ocultas).
  verBloqueadas: false,
  // Una consulta a GitHub al abrir para ver si hay versión nueva (desactivable).
  buscarActualizaciones: true,
  carpetasApagadas: false,
  // Carpetas vigiladas desplegadas en la barra lateral (ruta -> true).
  carpetasAbiertas: {},
  // Cuándo se abrió por primera vez (ms) y si ya salió el aviso de Ko-fi (ver Apoyo.svelte).
  primerUso: 0,
  apoyoVisto: false,
  // Secciones de la barra lateral plegadas (col, car, cat, ras -> true).
  gruposPlegados: {},
  // Secciones de la barra lateral que se pueden quitar del todo.
  verCategorias: true,
  verRasgos: true,
  // Zoom de toda la interfaz (1 = 100 %).
  escala: 1,
  // familia -> categoría elegida a mano (gana a la automática).
  categorias: {},
  // Texto de prueba por defecto ("" = el de siempre del idioma).
  textoPrueba: "",
  // Color de acento: tuna (el rojo de siempre), uno de la lista o "windows".
  acento: "tuna",
  atajos: { ...ATAJOS },
  vista: "lista",
  tamano: 30,
};

export const ajustes = $state({ ...POR_DEFECTO, ...inicio.ajustes });
ajustes.atajos = { ...ATAJOS, ...(ajustes.atajos || {}) };

// La 0.1.0 tenía el español fijo y lo guardaba en ajustes.json aunque nadie lo
// eligiera, así que quien venía de ella con Windows en otro idioma la seguía
// viendo en español. Si el idioma nunca se ha elegido a mano y es ese «es»
// heredado, se vuelve al de Windows (una vez: desde aquí ya cuenta como elegido).
if (!("idiomaElegido" in (inicio.ajustes ?? {}))) {
  if (ajustes.idioma === "es" && inicio.idiomaSistema && inicio.idiomaSistema !== "es") ajustes.idioma = inicio.idiomaSistema;
}

export function ponerIdioma(idioma) {
  ajustes.idioma = idioma;
  ajustes.idiomaElegido = true;
}

// Colores de acento: [tema claro, tema oscuro]. El oscuro es más luminoso para
// que se lea igual sobre el fondo negro. «windows» lo pasa Rust al arrancar.
export const ACENTOS = {
  tuna: ["#c8102e", "#e5384a"],
  azul: ["#1f5fd6", "#6b9cff"],
  violeta: ["#7a3fd1", "#a98bff"],
  verde: ["#0f7b74", "#3cc0b4"],
  naranja: ["#c2410c", "#ff8a4c"],
  windows: inicio.acentoWindows ?? ["#0067c0", "#4cc2ff"],
};
const rgba = (hex, a) => `rgba(${parseInt(hex.slice(1, 3), 16)}, ${parseInt(hex.slice(3, 5), 16)}, ${parseInt(hex.slice(5, 7), 16)}, ${a})`;

// Tema que se ve ahora mismo (resuelve el null con el de Windows).
const oscuroSistema = matchMedia("(prefers-color-scheme: dark)");
export const temaActual = () => ajustes.tema ?? (oscuroSistema.matches ? "dark" : "light");

const store = enTauri ? new LazyStore("ajustes.json", { autoSave: 150 }) : null;

$effect.root(() => {
  // Al cambiar de tema, sin transiciones durante un par de fotogramas: con
  // miles de casillas en el mapa de caracteres del espécimen, animar el color
  // de todas a la vez atascaba el cambio (y se veía a medias).
  let primera = true;
  $effect(() => {
    const tema = temaActual();
    const html = document.documentElement;
    if (primera || html.dataset.theme === tema) {
      html.dataset.theme = tema;
      primera = false;
      return;
    }
    // Fundido de toda la ventana (View Transitions): la foto del tema viejo se
    // desvanece sobre el nuevo. Dentro, los elementos cambian de color de golpe
    // (cambiando-tema), así no hay mezclas raras ni miles de transiciones a la vez.
    html.classList.add("cambiando-tema");
    const quitar = () => requestAnimationFrame(() => requestAnimationFrame(() => html.classList.remove("cambiando-tema")));
    if (document.startViewTransition && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      document.startViewTransition(() => {
        html.dataset.theme = tema;
      }).finished.finally(quitar);
    } else {
      html.dataset.theme = tema;
      quitar();
    }
  });
  // Acento: pisa --red (y su versión suave para la selección) en toda la app.
  $effect(() => {
    const oscuro = temaActual() === "dark";
    const par = ACENTOS[ajustes.acento] ?? ACENTOS.tuna;
    const c = par[oscuro ? 1 : 0];
    const st = document.documentElement.style;
    if (ajustes.acento === "tuna" || !ACENTOS[ajustes.acento]) {
      st.removeProperty("--red");
      st.removeProperty("--sel");
    } else {
      st.setProperty("--red", c);
      st.setProperty("--sel", rgba(c, oscuro ? 0.1 : 0.06));
    }
  });
  // Escala de la interfaz: el zoom de la ventana, como Ctrl + en un navegador.
  $effect(() => {
    const z = ajustes.escala || 1;
    if (!enTauri) return;
    import("@tauri-apps/api/webview").then(({ getCurrentWebview }) => getCurrentWebview().setZoom(z)).catch(() => {});
  });
  // Cada ajuste que cambia se guarda; el plugin agrupa las escrituras seguidas.
  for (const clave of Object.keys(POR_DEFECTO)) {
    $effect(() => {
      const valor = $state.snapshot(ajustes[clave]);
      store?.set(clave, valor);
    });
  }
});

export function ponerTema(tema) {
  ajustes.tema = tema;
  if (!enTauri) return;
  // El fondo nativo de la ventana también, para que al redimensionar no asome el otro color.
  import("@tauri-apps/api/window").then(({ getCurrentWindow }) =>
    getCurrentWindow().setBackgroundColor(tema === "dark" ? [0x19, 0x18, 0x16, 255] : [0xf7, 0xf6, 0xf3, 255]),
  );
}
