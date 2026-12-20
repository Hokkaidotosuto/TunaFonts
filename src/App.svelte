<script>
  import { onMount } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { Search, List, LayoutGrid, Folder, FolderOpen, Trash2, X, Heart, WifiOff, Layers, Type, LoaderCircle, CircleCheck, Circle, Tag, ChevronRight, Download } from "@lucide/svelte";

  import Lateral from "./componentes/Lateral.svelte";
  import Controles from "./componentes/Controles.svelte";
  import Avisos from "./componentes/Avisos.svelte";
  import Segmentado from "./componentes/Segmentado.svelte";
  import ListaVirtual from "./componentes/ListaVirtual.svelte";
  import Fila from "./componentes/Fila.svelte";
  import Tarjeta from "./componentes/Tarjeta.svelte";
  import { iniciarActualizador } from "./lib/actualizador.svelte.js";
  import TarjetaGoogle from "./componentes/TarjetaGoogle.svelte";
  import FilaGoogle from "./componentes/FilaGoogle.svelte";
  import MenuContextual from "./componentes/MenuContextual.svelte";
  import VistaGoogle from "./componentes/VistaGoogle.svelte";
  import Vacio from "./componentes/Vacio.svelte";
  import Esqueleto from "./componentes/Esqueleto.svelte";
  import BarraSeleccion from "./componentes/BarraSeleccion.svelte";
  import Ajustes from "./vistas/Ajustes.svelte";
  import Especimen from "./vistas/Especimen.svelte";
  import Comparar from "./vistas/Comparar.svelte";

  import { ajustes, enTauri, temaActual } from "./lib/ajustes.svelte.js";
  import { t, locale } from "./lib/i18n.svelte.js";
  import { avisar } from "./lib/avisos.svelte.js";
  import { fuentes, iniciarFuentes, actualizarFuentes, alternar, alternarCarpeta, desinstalar, ponerCategoria, mostrarEnExplorador, instalar, estiloDe, ponerLista, llamar } from "./lib/fuentes.svelte.js";
  import { biblioteca, iniciarBiblioteca, alternarFavorita, aFavoritas, nuevaColeccion, renombrar, eliminarColeccion, aColeccion, copiaColeccion } from "./lib/biblioteca.svelte.js";
  import { descubrir, cargarCatalogo, pedirVistasPorTexto, precargar, instalarGoogle } from "./lib/descubrir.svelte.js";
  import { arrastre, empezarArrastre } from "./lib/arrastre.svelte.js";
  import { comboDe } from "./lib/atajos.js";
  import { limpiarRuta, claveCarpeta, enSubarbol, enCarpeta as fuenteEnCarpeta, construirArbolCarpetas } from "./lib/carpetas.js";

  // ---- estado de la vista ----
  // instaladas | descubrir | favoritas | col:<id> | car:<ruta>
  let seccion = $state(ajustes.alAbrir === "favoritas" ? "favoritas" : "instaladas");
  let cat = $state(null);
  // Filtro por función OpenType (versalitas, números antiguos…), combinable con la categoría.
  let rasgo = $state(null);
  // Subcategoría dentro de la categoría elegida (serif antigua, sans humanista…).
  let subcat = $state(null);
  const RASGOS = { smcp: ["smcp", "c2sc"], onum: ["onum"], tnum: ["tnum"], liga: ["liga", "dlig"], swsh: ["swsh"], ss: ["ss", "salt"], frac: ["frac"] };
  const tieneRasgo = (f, r) => RASGOS[r].some((x) => f.rasgos?.includes(x));
  let q = $state("");
  let muestraPropia = $state("");
  let filtro = $state("todas");
  let orden = $state("popularidad");
  const sel = new SvelteSet();
  // Menú del clic derecho: { x, y, f }.
  let menu = $state(null);
  function abrirMenu(e, f) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, f };
  }
  function hacerCategoria(n, c) {
    ponerCategoria(n, c);
    avisar("ok", c ? t("ok.categoria", { n: n.length === 1 ? n[0] : n.length, c: t("cat." + c) }) : (n.length === 1 ? t("ok.categoriaAutoUna", { n: n[0] }) : t("ok.categoriaAuto", { n: n.length })), "");
  }
  async function hacerDesinstalar(n) {
    const r = await desinstalar(n);
    if (!r) return;
    if (r.cambiadas) avisar("ok", t("ok.desinstaladas", { n: r.cambiadas }), t("ok.desinstaladasTexto", { n: r.cambiadas }));
    if (r.bloqueadas) avisar("warn", t("aviso.noDesinstalables", { n: r.bloqueadas }), t("aviso.noDesinstalablesTexto"));
    if (r.apartadas) avisar("warn", t("aviso.apartadas", { n: r.apartadas }), t("aviso.apartadasTexto", { n: r.apartadas, c: r.carpeta_apartadas ?? "" }));
  }
  const CATS = ["sans", "serif", "script", "display", "mono", "otros"];
  const opcionesMenu = $derived.by(() => {
    if (!menu) return [];
    const f = menu.f;
    // Si la fuente está en una selección de varias, el menú actúa sobre toda la selección.
    const n = sel.has(f.nombre) && sel.size > 1 ? [...sel] : [f.nombre];
    const varias = n.length > 1;
    const todasFav = n.every((x) => favs.has(x));
    const fin = () => varias && sel.clear();
    return [
      !varias && { texto: t("specimen"), icono: ChevronRight, accion: () => ((detalle = f.nombre), sel.clear()) },
      { texto: t("activate"), icono: CircleCheck, accion: () => (alternarVarias(n, true), fin()) },
      { texto: t("deactivate"), icono: Circle, accion: () => (alternarVarias(n, false), fin()) },
      { texto: todasFav ? t("fav.quitar") : t("fav.poner"), icono: Heart, separador: true, accion: () => (todasFav ? n.forEach((x) => alternarFavorita(x)) : aFavoritas(n), fin()) },
      { texto: t("categoria"), icono: Tag, sub: [...CATS.map((c) => ({ texto: t("cat." + c), accion: () => (hacerCategoria(n, c), fin()) })), { texto: t("categoria.auto"), accion: () => (hacerCategoria(n, null), fin()) }] },
      !varias && !f.error && { texto: t("ruta.mostrar"), icono: FolderOpen, separador: true, accion: () => mostrarEnExplorador(f.archivo) },
      { texto: t("desinstalar"), icono: Trash2, peligro: true, confirmar: true, separador: varias, accion: () => (hacerDesinstalar(n), fin()) },
    ].filter(Boolean);
  });

  // Familia de Google abierta en grande (doble clic en Descubrir).
  let vistaG = $state(null);
  let detalle = $state(null);
  let comparar = $state([]);
  let ajustesEn = $state(null);
  let colAbierta = $state(false);
  let renombrando = $state(null);
  let borrando = $state(null);
  let soltando = $state(false);
  let carpetas = $state([]);
  let excluidas = $state([]);
  let cambiandoCarpetas = $state(false);
  let leyendo = $state(null);
  let buscador = $state();

  const sinMovimiento = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let splash = $state(!sinMovimiento);
  if (!sinMovimiento) setTimeout(() => (splash = false), 800);

  // La muestra de cada fila: lo que escriba el usuario, si no lo de Ajustes y,
  // si no, la de la propia fuente. El backend manda la frase de su escritura
  // (japonesas con texto japonés, coreanas con coreano, tradicionales con
  // tradicional) y vacía en las latinas, que enseñan el texto de la interfaz:
  // con la frase de otro idioma media fila saldría con la fuente de reserva.
  const muestraLatin = $derived(t("defaultSampleLatin"));
  const muestraFija = $derived(muestraPropia || ajustes.textoPrueba.trim());
  const muestraDe = (f) => muestraFija || f.muestra || muestraLatin;
  const tamano = $derived(ajustes.tamano);
  const pasoTamano = (d) => (ajustes.tamano = Math.min(96, Math.max(10, Math.round(ajustes.tamano) + d)));

  const enDescubrir = $derived(seccion === "descubrir");
  const coleccion = $derived(seccion.startsWith("col:") ? biblioteca.colecciones.find((c) => "col:" + c.id === seccion) : null);
  const carpeta = $derived(seccion.startsWith("car:") ? seccion.slice(4) : null);
  const detalleF = $derived(detalle ? fuentes.lista.find((f) => f.nombre === detalle) : null);
  const comparadas = $derived(comparar.map((n) => fuentes.lista.find((f) => f.nombre === n)).filter(Boolean));

  const bloqueada = (f) => f.origen === "sis" && (!ajustes.desbloqueadas || f.imprescindible);
  const motivo = (f) => (f.imprescindible ? t("candado.imprescindible") : t("candado.sistema"));
  // Las del sistema con candado no se enseñan salvo que se pida en ajustes
  // (en favoritas y colecciones sí: ahí las has puesto tú).
  const visible = (f) => ajustes.verBloqueadas || !bloqueada(f);
  // Por archivo, no por origen: si la familia también está instalada, cuenta como instalada.
  const enCarpeta = (f, ruta) => fuenteEnCarpeta(f, ruta, excluidas);
  const favs = $derived(new Set(biblioteca.favoritas));

  // ---- listas ----
  const contextoLista = $derived(JSON.stringify([
    seccion, cat, subcat, rasgo, q, filtro, orden, ajustes.vista,
    ajustes.verBloqueadas, ajustes.desbloqueadas,
  ]));

  // La lista lee la posición al montarse; guardar el scroll no requiere reactividad.
  let posicionLista = null;

  function guardarPosicionLista(posicion) {
    posicionLista = { contexto: contextoLista, posicion };
  }

  function leerPosicionLista(contexto) {
    return posicionLista?.contexto === contexto ? posicionLista.posicion : null;
  }

  $effect(() => {
    const contexto = contextoLista;
    if (posicionLista && posicionLista.contexto !== contexto) posicionLista = null;
  });

  const base = $derived.by(() => {
    const l = fuentes.lista;
    if (seccion === "favoritas") return l.filter((f) => favs.has(f.nombre));
    if (coleccion) return l.filter((f) => coleccion.fuentes.includes(f.nombre));
    if (carpeta) return l.filter((f) => enCarpeta(f, carpeta));
    return l.filter((f) => f.origen !== "car" && visible(f));
  });
  const ql = $derived(q.trim().toLowerCase());
  const lista = $derived(
    base.filter(
      (f) =>
        (!cat || f.categoria === cat) &&
        (!subcat || f.subcategoria === subcat) &&
        (!rasgo || tieneRasgo(f, rasgo)) &&
        (!ql || f.nombre.toLowerCase().includes(ql)) &&
        (filtro === "todas" || (filtro === "activas") === (f.activa || bloqueada(f))),
    ),
  );
  const instaladasNombres = $derived(new Set(fuentes.lista.map((f) => f.nombre.toLowerCase())));
  // Favoritas de Google Fonts sin instalar (marcarlas no instala nada: es una lista de deseos).
  const favGoogle = $derived(
    seccion === "favoritas"
      ? descubrir.lista.filter(
          (g) =>
            favs.has(g.nombre) &&
            !instaladasNombres.has(g.nombre.toLowerCase()) &&
            (!cat || g.categoria === cat) &&
            !rasgo &&
            (!ql || g.nombre.toLowerCase().includes(ql)) &&
            filtro !== "activas",
        )
      : [],
  );
  // Lo que se pinta: en favoritas, las instaladas y las de Google por orden alfabético.
  const listaVista = $derived(
    favGoogle.length
      ? [...lista, ...favGoogle.map((g) => ({ google: g, nombre: g.nombre }))].sort((a, b) => a.nombre.localeCompare(b.nombre))
      : lista,
  );
  // El catálogo solo hace falta si hay favoritas que no están instaladas.
  $effect(() => {
    if (seccion === "favoritas" && biblioteca.favoritas.some((n) => !instaladasNombres.has(n.toLowerCase()))) cargarCatalogo();
  });
  const listaGoogle = $derived.by(() => {
    const l = descubrir.lista.filter((g) => (!cat || g.categoria === cat) && (!ql || g.nombre.toLowerCase().includes(ql)));
    if (orden === "popularidad") return [...l].sort((a, b) => a.popularidad - b.popularidad);
    if (orden === "recientes") return [...l].sort((a, b) => (b.fecha > a.fecha ? 1 : b.fecha < a.fecha ? -1 : 0));
    return [...l].sort((a, b) => a.nombre.localeCompare(b.nombre));
  });

  const rasgoCuentas = $derived.by(() => {
    const c = {};
    if (enDescubrir) return c;
    for (const f of base) for (const r in RASGOS) if (tieneRasgo(f, r)) c[r] = (c[r] ?? 0) + 1;
    return c;
  });
  // Cuántas hay de cada subcategoría en la categoría elegida (no en Descubrir:
  // el catálogo de Google no lo dice).
  const subCuentas = $derived.by(() => {
    const c = {};
    if (!cat || enDescubrir) return c;
    for (const f of base) if (f.categoria === cat && f.subcategoria) c[f.subcategoria] = (c[f.subcategoria] ?? 0) + 1;
    return c;
  });
  const catCuentas = $derived.by(() => {
    const c = {};
    for (const f of enDescubrir ? descubrir.lista : base) c[f.categoria] = (c[f.categoria] ?? 0) + 1;
    return c;
  });
  const instaladas = $derived(fuentes.lista.filter((f) => f.origen !== "car" && visible(f)));
  const activasN = $derived(instaladas.filter((f) => f.activa || bloqueada(f)).length);
  const cuentaGoogle = $derived(
    descubrir.lista.length ? (descubrir.lista.length >= 1000 ? (Math.floor(descubrir.lista.length / 100) / 10).toLocaleString(locale()) + "k" : descubrir.lista.length) : "",
  );
  const cuentas = $derived({ instaladas: instaladas.length, descubrir: cuentaGoogle, favoritas: biblioteca.favoritas.length });
  // Árbol de cada carpeta vigilada con sus subcarpetas: cuántas familias hay en
  // cada rama y si sus archivos están todos activos, algunos o ninguno.
  const arbolCarpetas = $derived(construirArbolCarpetas(carpetas, fuentes.lista, excluidas));
  const carpetaRaiz = $derived(carpeta ? carpetas.find((c) => claveCarpeta(c.ruta) === claveCarpeta(carpeta)) : null);
  function abrirCarpeta(ruta) {
    const a = { ...ajustes.carpetasAbiertas };
    if (a[ruta]) delete a[ruta];
    else a[ruta] = true;
    ajustes.carpetasAbiertas = a;
  }
  // Si se quita de la barra lateral una sección con un filtro puesto, el filtro
  // se quita también: si no, la lista seguiría filtrada sin que se viera por qué.
  $effect(() => {
    if (!ajustes.verCategorias && cat) cat = null;
    if (!cat && subcat) subcat = null;
    if (!ajustes.verRasgos && rasgo) rasgo = null;
  });
  // El punto de cada carpeta: si está todo activo lo desactiva; si no, lo activa todo.
  async function alternarRama(n) {
    if (fuentes.ocupado || !n.total) return;
    await alternarCarpeta(n.ruta, n.estado !== "todo");
  }

  const cabecera = $derived(
    comparadas.length
      ? t("comparar")
      : detalleF
        ? t("especimen")
        : cat
          ? t("cat." + cat) + (subcat ? " · " + t("sub." + subcat) : "")
          : enDescubrir
            ? t("google")
            : seccion === "favoritas"
              ? t("sec.favoritas")
              : coleccion
                ? coleccion.nombre
                : carpeta
                  ? (carpetaRaiz?.nombre ?? limpiarRuta(carpeta).split("\\").pop())
                  : t("sec.instaladas"),
  );
  const vistaNormal = $derived(!detalleF && !comparadas.length);

  // Vistas previas de Descubrir: solo lo que se ve, y agrupadas por la muestra
  // que le toca a cada familia (una latina con el texto de la interfaz, una
  // japonesa con el japonés…). Si no, se le piden ideogramas que no tiene y la
  // fila sale con la fuente de reserva.
  let vistasGoogle = [];
  function pedirVistasGoogle(items) {
    if (!items.length) return;
    pedirVistasPorTexto(items, muestraDe);
  }
  function alVerGoogle(items) {
    vistasGoogle = items;
    pedirVistasGoogle(items);
  }
  function alVerFav(items) {
    vistasGoogle = items.filter((it) => it.google).map((it) => it.google);
    pedirVistasGoogle(vistasGoogle);
  }
  $effect(() => {
    // Si cambia el texto de prueba, se pide solo lo que falte de lo que se ve.
    // (`muestraFija` se lee aquí a propósito: es la dependencia que dispara el efecto.)
    const m = muestraFija;
    if (enDescubrir || seccion === "favoritas") pedirVistasGoogle(vistasGoogle);
  });

  // ---- acciones ----
  function irA(s) {
    seccion = s;
    detalle = null;
    comparar = [];
    sel.clear();
    cat = null;
    rasgo = null;
    colAbierta = false;
    if (s === "descubrir") cargarCatalogo();
  }

  async function alternarUna(f) {
    const activar = !f.activa;
    const r = await alternar([f.nombre], activar, ajustes.desbloqueadas);
    if (r?.cambiadas) avisar("ok", t(activar ? "ok.activada" : "ok.desactivada", { n: f.nombre }), activar ? t("ok.yaSale") : "");
  }

  // Un estilo suelto desde el espécimen (los de un mismo .ttc van juntos: comparten archivo).
  async function alternarEstilo(f, s) {
    const activar = (f.apagados ?? []).includes(s.archivo);
    const r = await alternar([f.nombre], activar, ajustes.desbloqueadas, [s.archivo]);
    const n = `${f.nombre} ${s.nombre}`;
    if (r?.cambiadas) avisar("ok", t(activar ? "ok.activada" : "ok.desactivada", { n }), activar ? t("ok.yaSale") : "");
  }

  async function alternarVarias(nombres, activar, limpiar = true) {
    const fs = nombres.map((n) => fuentes.lista.find((f) => f.nombre === n)).filter(Boolean);
    const bloq = fs.filter(bloqueada).length;
    const tocar = fs.filter((f) => !bloqueada(f) && f.activa !== activar).map((f) => f.nombre);
    if (limpiar) sel.clear();
    colAbierta = false;
    if (tocar.length) await alternar(tocar, activar, ajustes.desbloqueadas);
    const n = fs.length - bloq;
    if (bloq && !activar) avisar("warn", t("ok.desactivadas", { n }), bloq === 1 ? t("aviso.sistemaUna") : t("aviso.sistema", { n: bloq }));
    else avisar("ok", t(activar ? "ok.activadas" : "ok.desactivadas", { n }), "");
  }

  function aCol(id, nombres) {
    let c = biblioteca.colecciones.find((x) => x.id === id);
    if (!c) {
      id = nuevaColeccion(t("col.nombre", { n: biblioteca.colecciones.length + 1 }));
      c = biblioteca.colecciones.find((x) => x.id === id);
    }
    aColeccion(id, nombres);
    avisar("ok", t("ok.aColeccion", { n: nombres.length === 1 ? nombres[0] : t("fuentesN", { n: nombres.length }), c: c.nombre }), "");
  }

  function crearColeccion(nombre) {
    const id = nuevaColeccion(nombre);
    irA("col:" + id);
  }

  let temporizadorBorrar;
  function borrarColeccion() {
    if (!coleccion) return;
    if (borrando !== coleccion.id) {
      borrando = coleccion.id;
      clearTimeout(temporizadorBorrar);
      temporizadorBorrar = setTimeout(() => (borrando = null), 3000);
      return;
    }
    eliminarColeccion(coleccion.id);
    borrando = null;
    irA("instaladas");
    avisar("ok", t("ok.colEliminada"), t("ok.siguenInstaladas"));
  }

  async function exportarColeccion() {
    if (!coleccion) return;
    try {
      if (await llamar("exportar_biblioteca", { contenido: copiaColeccion(coleccion.id), nombre: coleccion.nombre }))
        avisar("ok", t("ok.colExportada", { c: coleccion.nombre }), t("ok.colExportadaTexto"));
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    }
  }

  async function activarColeccion(activar) {
    if (!coleccion) return;
    const n = coleccion.fuentes;
    const fs = n.map((x) => fuentes.lista.find((f) => f.nombre === x)).filter((f) => f && !bloqueada(f) && f.activa !== activar);
    if (fs.length) await alternar(fs.map((f) => f.nombre), activar, ajustes.desbloqueadas);
    if (activar) avisar("ok", t("ok.colActivada"), t("ok.colListas", { n: n.length }));
    else avisar("ok", t("ok.colDesactivada"), "");
  }

  async function anadirCarpeta() {
    if (!enTauri || cambiandoCarpetas) return;
    cambiandoCarpetas = true;
    try {
      const l = await llamar("anadir_carpeta");
      if (!l) return;
      const nueva = l.find((c) => !carpetas.some((x) => claveCarpeta(x.ruta) === claveCarpeta(c.ruta)));
      carpetas = l;
      excluidas = await llamar("carpetas_excluidas");
      if (nueva) irA("car:" + nueva.ruta);
      // Una carpeta con miles de fuentes tarda en leerse: mientras, se dice.
      leyendo = nueva?.ruta ?? null;
      try {
        await actualizarFuentes();
      } finally {
        leyendo = null;
      }
      avisar("ok", t("ok.carpeta"), t("ok.carpetaTexto"));
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    } finally {
      cambiandoCarpetas = false;
    }
  }

  async function quitarCarpeta() {
    if (!carpeta || cambiandoCarpetas) return;
    cambiandoCarpetas = true;
    try {
      carpetas = await llamar("quitar_carpeta", { ruta: carpetaRaiz?.ruta ?? carpeta });
      excluidas = await llamar("carpetas_excluidas");
      await actualizarFuentes();
      irA("instaladas");
      avisar("ok", t("ok.carpetaQuitada"), t("ok.carpetaQuitadaTexto"));
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    } finally {
      cambiandoCarpetas = false;
    }
  }

  async function cambiarExclusion(ruta, excluir) {
    if (cambiandoCarpetas) return;
    cambiandoCarpetas = true;
    try {
      excluidas = await llamar(excluir ? "excluir_carpeta" : "incluir_carpeta", { ruta });
      await actualizarFuentes();
      if (excluir && carpeta && enSubarbol(carpeta, [ruta])) {
        irA("instaladas");
      }
      avisar("ok", t(excluir ? "ok.excluida" : "ok.incluida"), t(excluir ? "ok.excluidaTexto" : "ok.incluidaTexto"));
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    } finally {
      cambiandoCarpetas = false;
    }
  }

  const excluirCarpeta = (ruta) => cambiarExclusion(ruta, true);
  const incluirCarpeta = (ruta) => cambiarExclusion(ruta, false);

  // Mayús+clic marca todo el tramo entre la última fila tocada y esta.
  let ultimaSel = null;
  function seleccionar(f, e) {
    const nombres = listaVista.filter((x) => !x.google).map((x) => x.nombre);
    const a = e?.shiftKey && ultimaSel ? nombres.indexOf(ultimaSel) : -1;
    const b = nombres.indexOf(f.nombre);
    if (a >= 0 && b >= 0) {
      for (const n of nombres.slice(Math.min(a, b), Math.max(a, b) + 1)) sel.add(n);
      getSelection()?.removeAllRanges();
    } else if (sel.has(f.nombre)) sel.delete(f.nombre);
    else sel.add(f.nombre);
    ultimaSel = f.nombre;
    colAbierta = false;
  }

  function arrastrar(e, f) {
    empezarArrastre(
      e,
      () => (sel.has(f.nombre) ? [...sel] : [f.nombre]),
      (id, nombres) => {
        aCol(id, nombres);
        sel.clear();
      },
    );
  }

  // ---- Ctrl + rueda: tamaño de las muestras, no zoom de la ventana ----
  // Con addEventListener porque hace falta passive: false para poder cancelar el zoom.
  $effect(() => {
    const rueda = (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      const paso = e.deltaY < 0 ? 2 : -2;
      ajustes.tamano = Math.min(96, Math.max(10, Math.round(ajustes.tamano) + paso));
    };
    window.addEventListener("wheel", rueda, { passive: false });
    return () => window.removeEventListener("wheel", rueda);
  });

  // ---- teclado ----
  function tecla(e) {
    if (ajustesEn || splash) return;
    const combo = comboDe(e) ?? "";
    const tag = e.target?.tagName ?? "";
    const escribiendo = tag === "INPUT" || tag === "TEXTAREA";
    if (combo === ajustes.atajos.buscar) {
      e.preventDefault();
      buscador?.focus();
      buscador?.select();
      return;
    }
    if (e.key === "Escape" && vistaG) {
      vistaG = null;
      return;
    }
    if (e.key === "Escape") {
      if (escribiendo) return e.target.blur();
      if (colAbierta) colAbierta = false;
      else if (comparar.length) comparar = [];
      else if (detalle) detalle = null;
      else sel.clear();
      return;
    }
    if (escribiendo || !vistaNormal || enDescubrir) return;
    if (combo === ajustes.atajos.todas) {
      e.preventDefault();
      for (const f of lista) sel.add(f.nombre);
      return;
    }
    if (combo === ajustes.atajos.alternar && sel.size) {
      e.preventDefault();
      const n = [...sel];
      const algunaApagada = fuentes.lista.some((f) => sel.has(f.nombre) && !bloqueada(f) && !f.activa);
      alternarVarias(n, algunaApagada, false);
    }
  }

  // ---- bandeja ----
  // El menú de la bandeja enseña cómo están las fuentes, con el tema y el idioma de la app.
  $effect(() => {
    if (!enTauri) return;
    const n = carpetas.length;
    const estado = n === 1 ? t("menu.carpeta") : n ? t("menu.carpetas", { n }) : t("menu.activas", { a: activasN, n: instaladas.length });
    const datos = { estado, carpetas: n, tema: temaActual(), idioma: ajustes.idioma };
    const id = setTimeout(() => llamar("poner_bandeja", datos).catch(() => {}), 300);
    return () => clearTimeout(id);
  });

  // ---- arranque ----
  onMount(() => {
    iniciarBiblioteca();
    iniciarActualizador();
    iniciarFuentes();
    precargar(muestraDe);
    llamar("carpetas").then((l) => (carpetas = l));
    llamar("carpetas_excluidas").then((l) => (excluidas = l));
    if (!enTauri) return;
    // Lo que se pide desde el menú de la bandeja (la ventana ya está a la vista).
    let quitarBandeja;
    import("@tauri-apps/api/event").then(async ({ listen }) => {
      quitarBandeja = await listen("bandeja", ({ payload }) => {
        if (payload === "buscar") {
          ajustesEn = null;
          if (seccion !== "instaladas") irA("instaladas");
          setTimeout(() => buscador?.focus(), 50);
        } else if (payload === "descubrir") {
          ajustesEn = null;
          irA("descubrir");
        } else if (payload === "ajustes") ajustesEn = "ajustes";
      });
    });
    // Si se instala o se quita una fuente con otro programa, al volver a la
    // ventana se nota (como mucho una vez cada 5 s; si no ha cambiado nada, no
    // relee ningún archivo).
    let ultimaVuelta = Date.now();
    const alVolver = () => {
      if (fuentes.ocupado || Date.now() - ultimaVuelta < 5000) return;
      ultimaVuelta = Date.now();
      actualizarFuentes();
    };
    window.addEventListener("focus", alVolver);
    let quitar;
    import("@tauri-apps/api/webview").then(async ({ getCurrentWebview }) => {
      // Archivos arrastrados desde fuera (el explorador). Lo de dentro de la
      // app no usa el arrastre del navegador, así que aquí nunca llega.
      quitar = await getCurrentWebview().onDragDropEvent(async ({ payload: p }) => {
        if (p.type === "enter") soltando = (p.paths ?? []).length > 0;
        else if (p.type === "leave") soltando = false;
        else if (p.type === "drop") {
          soltando = false;
          const rutas = (p.paths ?? []).filter((r) => /\.(ttf|otf|ttc|otc|zip|7z|rar)$/i.test(r));
          if (!rutas.length) return avisar("err", t("err.noFuente"), t("err.noFuenteTexto"));
          const todos = ajustes.instalarPara === "todos";
          const r = await instalar(rutas, todos);
          if (!r || !r.instaladas.length) return;
          const titulo = r.instaladas.length === 1 ? t("ok.instalada", { n: r.instaladas[0] }) : t("ok.instaladas", { n: r.instaladas.length });
          avisar("ok", titulo, todos ? t("ok.paraTodos") : t("ok.soloTu"));
        }
      });
    });
    return () => {
      window.removeEventListener("focus", alVolver);
      quitar?.();
      quitarBandeja?.();
    };
  });
</script>

<svelte:window onkeydown={tecla} />

{#snippet fila(f)}
  <Fila
    {f}
    estilo={estiloDe(f)}
    muestra={muestraDe(f)}
    {tamano}
    sel={sel.has(f.nombre)}
    fav={favs.has(f.nombre)}
    bloqueada={bloqueada(f)}
    motivo={motivo(f)}
    onsel={(e) => seleccionar(f, e)}
    onabrir={() => ((detalle = f.nombre), sel.clear())}
    onalternar={() => alternarUna(f)}
    onfav={() => alternarFavorita(f.nombre)}
    onarrastre={(e) => arrastrar(e, f)}
    oncontexto={(e) => abrirMenu(e, f)}
  />
{/snippet}

{#snippet tarjeta(f)}
  <Tarjeta
    {f}
    estilo={estiloDe(f)}
    sel={sel.has(f.nombre)}
    fav={favs.has(f.nombre)}
    bloqueada={bloqueada(f)}
    motivo={motivo(f)}
    onsel={(e) => seleccionar(f, e)}
    onabrir={() => ((detalle = f.nombre), sel.clear())}
    onalternar={() => alternarUna(f)}
    onfav={() => alternarFavorita(f.nombre)}
    onarrastre={(e) => arrastrar(e, f)}
    oncontexto={(e) => abrirMenu(e, f)}
  />
{/snippet}

{#snippet filaGoogle(g)}
  <FilaGoogle
    {g}
    muestra={muestraDe(g)}
    {tamano}
    instalada={instaladasNombres.has(g.nombre.toLowerCase())}
    pct={descubrir.descargas[g.nombre]}
    fav={favs.has(g.nombre)}
    onfav={() => alternarFavorita(g.nombre)}
    oninstalar={() => instalarGoogle(g.nombre, ponerLista)}
    onabrir={() => (vistaG = g)}
  />
{/snippet}

{#snippet filaFav(it)}
  {#if it.google}
    <FilaGoogle
      g={it.google}
      muestra={muestraDe(it.google)}
      {tamano}
      sinInstalar
      instalada={false}
      pct={descubrir.descargas[it.nombre]}
      fav={favs.has(it.nombre)}
      onfav={() => alternarFavorita(it.nombre)}
      oninstalar={() => instalarGoogle(it.nombre, ponerLista)}
      onabrir={() => (vistaG = it.google)}
    />
  {:else}
    {@render fila(it)}
  {/if}
{/snippet}

{#snippet tarjetaFav(it)}
  {#if it.google}
    <TarjetaGoogle
      g={it.google}
      pct={descubrir.descargas[it.nombre]}
      fav={favs.has(it.nombre)}
      onfav={() => alternarFavorita(it.nombre)}
      oninstalar={() => instalarGoogle(it.nombre, ponerLista)}
      onabrir={() => (vistaG = it.google)}
    />
  {:else}
    {@render tarjeta(it)}
  {/if}
{/snippet}

<div class="ventana">
  <Lateral
    {seccion}
    {cat}
    {cuentas}
    {catCuentas}
    {rasgo}
    {rasgoCuentas}
    onrasgo={(r) => ((rasgo = r), (detalle = null), (comparar = []))}
    colecciones={biblioteca.colecciones}
    carpetas={arbolCarpetas}
    {excluidas}
    {cambiandoCarpetas}
    onexcluir={excluirCarpeta}
    onincluir={incluirCarpeta}
    abiertas={ajustes.carpetasAbiertas}
    plegados={ajustes.gruposPlegados}
    verCategorias={ajustes.verCategorias}
    verRasgos={ajustes.verRasgos}
    onplegar={(g) => {
      const p = { ...ajustes.gruposPlegados };
      if (p[g]) delete p[g];
      else p[g] = true;
      ajustes.gruposPlegados = p;
    }}
    onabrir={abrirCarpeta}
    onalternarCarpeta={alternarRama}
    pie={t("activas", { n: activasN, total: instaladas.length })}
    bind:renombrando
    onseccion={irA}
    oncat={(c) => ((cat = c), (subcat = null), (detalle = null), (comparar = []))}
    {subcat}
    {subCuentas}
    onsubcat={(s) => ((subcat = s), (detalle = null), (comparar = []))}
    onnueva={crearColeccion}
    onrenombrar={renombrar}
    onanadirCarpeta={anadirCarpeta}
    onajustes={() => (ajustesEn = "ajustes")}
    onacerca={() => (ajustesEn = "acerca")}
  />

  <main>
    <header data-tauri-drag-region>
      {#if vistaNormal}
        <label class="campo buscar">
          <Search size={13} strokeWidth={2} />
          <input bind:this={buscador} bind:value={q} placeholder={enDescubrir ? t("searchGoogle") : t("search")} spellcheck="false" />
        </label>
        <label class="campo prueba">
          <span class="a">A</span>
          <input bind:value={muestraPropia} placeholder={t("typeSomething")} spellcheck="false" />
          {#if muestraPropia}
            <button type="button" class="reset" title={t("resetText")} aria-label={t("resetText")} onclick={() => (muestraPropia = "")}><X size={9} strokeWidth={3} /></button>
          {/if}
        </label>
        <!-- Tamaño de las muestras, como el deslizador de tamaño del Finder: sin caja,
             una pista fina y un tirador blanco. Las «A» bajan y suben de 2 en 2, el
             número sale al tocarlo y doble clic en la pista vuelve a 30. -->
        <div class="tamano">
          <button type="button" class="a pq" title={t("tamano.menos")} aria-label={t("tamano.menos")} onclick={() => pasoTamano(-2)}>A</button>
          <input class="rango" type="range" min="10" max="96" bind:value={ajustes.tamano} aria-label={t("tamano")} title="{tamano} · {t('tamano.volver')}" ondblclick={() => (ajustes.tamano = 30)} style:--pct="{((tamano - 10) / 86) * 100}%" />
          <button type="button" class="a gr" title={t("tamano.mas")} aria-label={t("tamano.mas")} onclick={() => pasoTamano(2)}>A</button>
          <span class="num n">{tamano}</span>
        </div>
      {/if}
      <div class="hueco" data-tauri-drag-region></div>
      {#if vistaNormal && !enDescubrir}
        <div class="vista">
          <Segmentado
            etiqueta={t("list")}
            opciones={[
              { valor: "lista", icono: List, titulo: t("list") },
              { valor: "cuadricula", icono: LayoutGrid, titulo: t("grid") },
            ]}
            valor={ajustes.vista}
            onelegir={(v) => (ajustes.vista = v)}
            ancho={34}
            alto={24}
          />
        </div>
      {/if}
      <Controles />
    </header>

    <div class="titulo">
      <span class="etiqueta">{cabecera}</span>
      {#if vistaNormal}<span class="cuenta num">{enDescubrir ? listaGoogle.length : listaVista.length}</span>{/if}
      <div class="derecha">
        {#if vistaNormal && !enDescubrir}
          <Segmentado
            etiqueta={t("vista.todas")}
            opciones={["todas", "activas", "inactivas"].map((v) => ({ valor: v, etiqueta: t("vista." + v) }))}
            valor={filtro}
            onelegir={(v) => (filtro = v)}
            ancho={74}
            alto={22}
            fuente="600 12px"
          />
        {:else if vistaNormal}
          <Segmentado
            etiqueta={t("orden.popularidad")}
            opciones={["popularidad", "recientes", "alfabetico"].map((v) => ({ valor: v, etiqueta: t("orden." + v) }))}
            valor={orden}
            onelegir={(v) => (orden = v)}
            ancho={84}
            alto={22}
            fuente="600 12px"
          />
        {/if}
        {#if coleccion && vistaNormal}
          <span class="sep"></span>
          <button type="button" class="pild tinta" onclick={() => activarColeccion(true)}>{t("activateAll")}</button>
          <button type="button" class="pild" onclick={() => activarColeccion(false)}>{t("deactivate")}</button>
          <button type="button" class="pild" title={t("col.exportarPista")} onclick={exportarColeccion}><Download size={12} strokeWidth={2} />{t("bib.exportar")}</button>
          <button type="button" class="pild borrar" class:seguro={borrando === coleccion.id} title={t("col.eliminarPista")} onclick={borrarColeccion}>
            <Trash2 size={12} strokeWidth={2} />{borrando === coleccion.id ? t("col.seguro") : t("col.eliminar")}
          </button>
        {/if}
      </div>
    </div>

    {#if carpeta && vistaNormal}
      <div class="aviso-carpeta">
        <Folder size={16} strokeWidth={1.9} />
        <span>{t("folderInfo")}</span>
        <button type="button" class="pild blanca" disabled={cambiandoCarpetas} onclick={anadirCarpeta}>{t("addAnother")}</button>
        {#if carpetaRaiz}<button type="button" class="pild clara" disabled={cambiandoCarpetas} onclick={quitarCarpeta}>{t("stopWatching")}</button>{/if}
      </div>
    {/if}

    {#if vistaG}
      <VistaGoogle
        g={vistaG}
        muestra={muestraDe(vistaG)}
        volver={enDescubrir ? t("sec.descubrir") : t("favorites")}
        instalada={instaladasNombres.has(vistaG.nombre.toLowerCase())}
        pct={descubrir.descargas[vistaG.nombre]}
        fav={favs.has(vistaG.nombre)}
        onfav={() => alternarFavorita(vistaG.nombre)}
        oninstalar={() => instalarGoogle(vistaG.nombre, ponerLista)}
        onvolver={() => (vistaG = null)}
      />
    {:else if detalleF}
      <Especimen
        f={detalleF}
        muestra={muestraDe(detalleF)}
        fav={favs.has(detalleF.nombre)}
        bloqueada={bloqueada(detalleF)}
        volver={seccion === "favoritas" ? t("favorites") : coleccion ? coleccion.nombre : t("sec.instaladas")}
        onvolver={() => (detalle = null)}
        onalternar={() => alternarUna(detalleF)}
        onestilo={(s) => alternarEstilo(detalleF, s)}
        onfav={() => alternarFavorita(detalleF.nombre)}
      />
    {:else if comparadas.length}
      <Comparar
        familias={comparadas}
        muestraDe={muestraDe}
        {tamano}
        onvolver={() => (comparar = [])}
        onquitar={(n) => (comparar = comparar.length <= 2 ? [] : comparar.filter((x) => x !== n))}
      />
    {:else if enDescubrir}
      {#if descubrir.lista.length && listaGoogle.length}
        {#key contextoLista}
          <ListaVirtual
            items={listaGoogle}
            alto={Math.ceil(37 + tamano * 1.58)}
            clave={(g) => g.nombre}
            fila={filaGoogle}
            alVer={alVerGoogle}
            padBottom={60}
            posicion={leerPosicionLista(contextoLista)}
            alPosicion={guardarPosicionLista}
          />
        {/key}
      {:else if descubrir.lista.length}
        <Vacio titulo={t("vacio.nada", { q: q.trim() })} texto={t("vacio.nadaGoogle")} boton={t("vacio.borrar")} onboton={() => (q = "")} />
      {:else if descubrir.error}
        <Vacio icono={WifiOff} titulo={t("g.sinRed")} texto={descubrir.error} boton={t("g.reintentar")} onboton={() => cargarCatalogo(true)} />
      {:else}
        <Esqueleto />
      {/if}
    {:else if fuentes.cargando}
      {#if fuentes.esqueleto}<Esqueleto />{/if}
    {:else if !listaVista.length}
      {#if seccion === "favoritas" && !ql && !base.length && !biblioteca.favoritas.some((n) => descubrir.lista.some((g) => g.nombre === n))}
        <Vacio icono={Heart} titulo={t("vacio.favTitulo")} texto={t("vacio.favTexto")} boton={t("vacio.favBoton")} onboton={() => irA("instaladas")} />
      {:else if ql}
        <Vacio
          titulo={t("vacio.nada", { q: q.trim() })}
          texto={t("vacio.nadaTexto")}
          boton={t("vacio.buscarGoogle")}
          onboton={() => {
            const b = q;
            irA("descubrir");
            q = b;
          }}
        />
      {:else if carpeta && leyendo === carpeta}
        <Vacio icono={LoaderCircle} girando titulo={t("vacio.leyendo")} texto={t("vacio.leyendoTexto")} />
      {:else}
        <Vacio icono={coleccion ? Layers : carpeta ? FolderOpen : Type} titulo={t("vacio.lista")} texto={coleccion ? t("vacio.colTexto") : carpeta ? t("vacio.carTexto") : ""} />
      {/if}
    {:else if ajustes.vista === "cuadricula"}
      {#key contextoLista}
        <ListaVirtual
          items={listaVista}
          alto={146}
          minAncho={176}
          gap={10}
          padX={24}
          padTop={4}
          clave={(f) => (f.google ? "g:" : "") + f.nombre}
          fila={tarjetaFav}
          alVer={alVerFav}
          posicion={leerPosicionLista(contextoLista)}
          alPosicion={guardarPosicionLista}
        />
      {/key}
    {:else}
      {#key contextoLista}
        <ListaVirtual
          items={listaVista}
          alto={Math.ceil(35 + tamano * 1.58)}
          clave={(f) => (f.google ? "g:" : "") + f.nombre}
          fila={filaFav}
          alVer={alVerFav}
          padBottom={80}
          posicion={leerPosicionLista(contextoLista)}
          alPosicion={guardarPosicionLista}
        />
      {/key}
    {/if}

    {#if sel.size && vistaNormal && !enDescubrir}
      <BarraSeleccion
        n={sel.size}
        colecciones={biblioteca.colecciones}
        bind:abierta={colAbierta}
        oncategoria={(c) => {
          hacerCategoria([...sel], c);
          sel.clear();
        }}
        ondesinstalar={() => {
          hacerDesinstalar([...sel]);
          sel.clear();
        }}
        onactivar={() => alternarVarias([...sel], true)}
        ondesactivar={() => alternarVarias([...sel], false)}
        onfavoritas={() => {
          const n = [...sel];
          aFavoritas(n);
          sel.clear();
          avisar("ok", t("ok.aFavoritas", { n: n.length }), "");
        }}
        oncoleccion={(id) => {
          aCol(id, [...sel]);
          sel.clear();
          colAbierta = false;
        }}
        oncomparar={() => {
          if (sel.size < 2 || sel.size > 4) return;
          comparar = [...sel];
          sel.clear();
        }}
        onlimpiar={() => sel.clear()}
      />
    {/if}

    {#if menu}
      <MenuContextual x={menu.x} y={menu.y} titulo={sel.has(menu.f.nombre) && sel.size > 1 ? t("seleccionadasN", { n: sel.size }) : menu.f.nombre} opciones={opcionesMenu} oncerrar={() => (menu = null)} />
    {/if}

    {#if soltando}
      <div class="soltar">
        <div class="marco">
          <img src="/icon.svg" width="92" height="92" alt="" draggable="false" />
          <span class="st">{t("dropTitle")}</span>
          <span class="sx">{ajustes.instalarPara === "todos" ? t("dropTextTodos") : t("dropText")}</span>
        </div>
      </div>
    {/if}
  </main>

  {#if arrastre.activo}
    <div class="fantasma" style:left="{arrastre.x + 12}px" style:top="{arrastre.y + 10}px">
      {arrastre.nombres.length === 1 ? arrastre.nombres[0] : t("fuentesN", { n: arrastre.nombres.length })}
    </div>
  {/if}

  {#if ajustesEn}
    <Ajustes bind:pestana={ajustesEn} oncerrar={() => (ajustesEn = null)} cuentas={{ instaladas: instaladas.length, activas: activasN, favoritas: biblioteca.favoritas.length }} />
  {/if}

  <Avisos />

  {#if splash}
    <div class="splash">
      <img src="/icon.svg" width="140" height="140" alt="" draggable="false" />
      <span class="marca">tuna-fonts<i>.</i></span>
    </div>
  {/if}
</div>

<style>
  .ventana { position: relative; height: 100vh; overflow: hidden; display: grid; grid-template-columns: 216px minmax(0, 1fr); }
  main { position: relative; display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  header { flex: none; height: 52px; display: flex; align-items: center; gap: 10px; padding-left: 24px; }
  .hueco { flex: 1; align-self: stretch; }
  .campo {
    height: 28px;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 9px;
    border-radius: 6px;
    background: var(--field);
    box-shadow: 0 0 0 1px var(--line);
    color: var(--ink3);
  }
  .buscar { flex: 0 0 190px; }
  .prueba { flex: 1 1 auto; min-width: 0; max-width: 360px; }
  .campo input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; font: 500 var(--fs-small) var(--sans); color: var(--ink); }
  .a { font: 700 var(--fs-small) var(--sans); color: var(--ink3); }
  .reset { width: 16px; height: 16px; border: 0; border-radius: 50%; background: var(--line2); color: var(--win); padding: 0; display: flex; align-items: center; justify-content: center; flex: none; }
  /* Como el deslizador de tamaño del Finder: sin caja, pista fina, tirador blanco con sombra. */
  .tamano { flex: none; display: flex; align-items: center; gap: 6px; height: 30px; margin-left: 10px; }
  .tamano button { padding: 0 2px; border: 0; background: none; color: var(--ink3); line-height: 1; transition: color 0.15s; }
  .tamano button:hover { color: var(--ink); }
  .tamano .pq { font: 600 var(--fs-meta) var(--sans); }
  .tamano .gr { font: 600 var(--fs-lead) var(--sans); }
  /* El número solo se ve mientras se toca el deslizador. */
  .tamano .n { width: 20px; font-size: var(--fs-small); color: var(--ink3); opacity: 0; transition: opacity 0.2s; }
  .tamano:hover .n, .tamano:focus-within .n { opacity: 1; }
  .rango { -webkit-appearance: none; appearance: none; width: 104px; height: 3px; margin: 0 2px; border-radius: 999px; outline: none; cursor: pointer;
    background: linear-gradient(to right, var(--ink3) var(--pct), var(--line2) var(--pct)); }
  .rango::-webkit-slider-thumb { -webkit-appearance: none; width: 16px; height: 16px; border-radius: 50%; background: #fff; border: 0;
    box-shadow: 0 0 0 0.5px rgba(0, 0, 0, 0.14), 0 1px 3px rgba(0, 0, 0, 0.22); transition: transform 0.15s; }
  .rango:active::-webkit-slider-thumb { transform: scale(1.08); }
  .rango:focus-visible::-webkit-slider-thumb { box-shadow: 0 0 0 0.5px rgba(0, 0, 0, 0.14), 0 0 0 4px var(--hov); }
  .vista { margin-right: 12px; display: flex; }

  .titulo { flex: none; display: flex; align-items: center; gap: 8px; padding: 10px 24px 8px; min-height: 46px; }
  .cuenta { font-size: var(--fs-meta); color: var(--ink3); }
  .derecha { margin-left: auto; display: flex; align-items: center; gap: 2px; }
  .sep { width: 1px; height: 16px; background: var(--line2); margin: 0 6px; }
  .pild {
    height: 24px;
    padding: 0 10px;
    border: 0;
    border-radius: 999px;
    background: var(--chip);
    color: var(--ink);
    font: 600 var(--fs-small) var(--sans);
    display: flex;
    align-items: center;
    gap: 5px;
    flex: none;
    transition: background-color 0.15s, color 0.15s;
  }
  .pild.tinta { background: var(--ink); color: var(--win); }
  .pild.borrar { background: transparent; color: var(--ink2); padding: 0 10px 0 8px; }
  .pild.borrar:hover { background: var(--hov); }
  .pild.borrar.seguro { background: var(--red); color: #fff; }
  .pild.blanca { height: 26px; padding: 0 12px; background: var(--win); box-shadow: 0 0 0 1px var(--line2); font-size: var(--fs-small); }
  .pild.clara { height: 26px; padding: 0 12px; background: transparent; color: var(--ink2); font-size: var(--fs-small); }
  .pild.clara:hover { background: var(--hov); color: var(--ink); }
  .aviso-carpeta {
    flex: none;
    margin: 0 24px 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--chip);
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: var(--fs-small);
    line-height: 1.45;
    color: var(--ink2);
  }
  .aviso-carpeta span { flex: 1; }

  .soltar { position: absolute; inset: 0; z-index: 9; padding: 14px; background: var(--win); animation: tf-fade 0.15s ease-out; }
  .marco { height: 100%; border: 1.5px dashed var(--line2); border-radius: 12px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; }
  .marco img { display: block; }
  .st { font-size: var(--fs-title); font-weight: 700; }
  .sx { font-size: var(--fs-body); color: var(--ink2); }

  .fantasma {
    position: fixed;
    z-index: 50;
    pointer-events: none;
    padding: 6px 10px;
    border-radius: 999px;
    background: var(--ink);
    color: var(--win);
    font: 600 var(--fs-small) var(--sans);
    white-space: nowrap;
  }

  .splash { position: absolute; inset: 0; z-index: 40; background: var(--win); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 22px; }
  .splash img { display: block; animation: tf-key 0.55s cubic-bezier(0.3, 1.2, 0.5, 1) both; filter: drop-shadow(0 18px 30px rgba(0, 0, 0, 0.25)); }
  .splash .marca { font-size: 34px; animation: tf-fade 0.3s ease-out 0.45s both; }
</style>
