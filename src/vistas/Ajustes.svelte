<script>
  // Modal de ajustes con tres pestañas: ajustes · atajos · acerca de.
  import { SlidersHorizontal, Keyboard, Info, X, ArrowUpRight } from "@lucide/svelte";
  import Segmentado from "../componentes/Segmentado.svelte";
  import SelectorFuente from "../componentes/SelectorFuente.svelte";
  // La taza oficial de Ko-fi va dentro del código (Vite la incrusta como data:), sin pedir nada a nadie.
  import tazaKofi from "../assets/kofi.svg?inline";
  import { ajustes, temaActual, ponerTema, ponerIdioma, version, ATAJOS } from "../lib/ajustes.svelte.js";
  import { t } from "../lib/i18n.svelte.js";
  import { avisar } from "../lib/avisos.svelte.js";
  import { respaldadas, restaurarSistema, fuentes, llamar, ponerLista } from "../lib/fuentes.svelte.js";
  import { copiaBiblioteca, mezclarCopia } from "../lib/biblioteca.svelte.js";
  import { comboDe } from "../lib/atajos.js";
  import { nueva, buscarApp } from "../lib/actualizador.svelte.js";
  import { enTauri } from "../lib/ajustes.svelte.js";

  const abrirWeb = async (cual) => {
    if (!enTauri) return;
    const { invoke } = await import("@tauri-apps/api/core");
    invoke("abrir_web", { cual }).catch(() => {});
  };
  const estadoAct = $derived(
    nueva.estado === "buscando"
      ? t("act.buscando")
      : nueva.estado === "nada"
        ? t("act.alDia")
        : nueva.estado === "available" || nueva.estado === "downloading" || nueva.estado === "installing"
          ? t("act.hay", { v: nueva.version })
          : nueva.estado === "error"
            ? t("act.sinRespuesta")
            : t("aj.actHint"),
  );

  let { pestana = $bindable(), oncerrar, cuentas } = $props();

  const PESTANAS = [
    { id: "ajustes", texto: () => t("settings"), icono: SlidersHorizontal },
    { id: "atajos", texto: () => t("shortcuts"), icono: Keyboard },
    { id: "acerca", texto: () => t("about"), icono: Info },
  ];

  // Abrir al iniciar Windows: lo que diga el registro, no un ajuste guardado
  // (se puede apagar desde el Administrador de tareas).
  let inicioWin = $state(false);
  if (enTauri) {
    import("@tauri-apps/api/core").then(({ invoke }) => invoke("inicio_windows").then((v) => (inicioWin = v)).catch(() => {}));
  }
  async function ponerInicio(v) {
    if (!enTauri) return;
    const { invoke } = await import("@tauri-apps/api/core");
    try {
      inicioWin = await invoke("poner_inicio_windows", { activar: v });
      if (inicioWin !== v) avisar("err", t("err.inicio"), "");
    } catch (e) {
      avisar("err", t("err.inicio"), String(e));
    }
  }

  // ---- Fuente de la interfaz de Windows (experimental) ----
  // Solo fuentes que sirven para leer menús: instaladas (no de carpetas vigiladas,
  // que se descargan al cerrar la app), activas, sans o serif, y con normal y negrita.
  let fuenteWin = $state(null);
  let fuenteElegida = $state("");
  let fuenteSeguro = $state(false);
  let fuenteHecho = $state(false);
  let fuenteOcupado = $state(false);
  if (enTauri) llamar("fuente_sistema").then((f) => (fuenteWin = f)).catch(() => {});
  const aptas = $derived(
    fuentes.lista
      .filter((f) => f.origen !== "car" && f.activa && !f.error && ["sans", "serif"].includes(f.categoria) && f.nombre !== "Segoe UI")
      .filter((f) => f.estilos.some((s) => s.peso === 400 && !s.cursiva) && f.estilos.some((s) => s.peso >= 600 && !s.cursiva))
      .map((f) => f.nombre)
      .sort((a, b) => a.localeCompare(b)),
  );
  // Para el desplegable: cada fuente con su categoría y cuántos estilos tiene.
  const opcionesFw = $derived(
    aptas.map((n) => {
      const f = fuentes.lista.find((x) => x.nombre === n);
      return { nombre: n, detalle: `${t("cat." + f.categoria)} · ${f.estilos.length} ${f.estilos.length === 1 ? t("estilo") : t("estilos")}` };
    }),
  );
  const BUENAS = ["Inter", "Roboto", "Open Sans", "Noto Sans", "Lato", "Source Sans 3", "IBM Plex Sans", "Nunito Sans", "Work Sans", "Calibri", "Verdana", "Tahoma"];
  $effect(() => {
    if (!fuenteElegida && aptas.length) fuenteElegida = BUENAS.find((b) => aptas.includes(b)) ?? aptas[0];
  });
  async function aplicarFuente(familia) {
    if (familia && !fuenteSeguro) return (fuenteSeguro = true);
    fuenteSeguro = false;
    fuenteOcupado = true;
    try {
      await llamar("poner_fuente_sistema", { familia });
      fuenteWin = familia;
      fuenteHecho = true;
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    } finally {
      fuenteOcupado = false;
    }
  }

  let nRespaldo = $state(0);
  respaldadas().then((n) => (nRespaldo = n)).catch(() => {});

  function desbloquear(v) {
    ajustes.desbloqueadas = v;
    if (v) avisar("warn", t("aviso.desbloqueadas"), t("aviso.desbloqueadasTexto"));
    else avisar("ok", t("ok.bloqueadas"), t("ok.bloqueadasTexto"));
  }

  async function restaurar() {
    const r = await restaurarSistema();
    nRespaldo = await respaldadas().catch(() => 0);
    if (r && r.cambiadas) avisar("ok", t("ok.restauradas"), r.reiniciar ? t("aviso.reiniciarTexto") : "");
  }

  const filas = $derived([
    { etiqueta: t("aj.tema"), pista: t("aj.temaHint"), valor: temaActual(), elegir: ponerTema, opciones: [["light", t("aj.claro")], ["dark", t("aj.oscuro")]] },
    { etiqueta: t("aj.instalar"), pista: t("aj.instalarHint"), valor: ajustes.instalarPara, elegir: (v) => (ajustes.instalarPara = v), opciones: [["usuario", t("aj.soloYo")], ["todos", t("aj.todos")]] },
    { etiqueta: t("aj.abrir"), pista: t("aj.abrirHint"), valor: ajustes.alAbrir, elegir: (v) => (ajustes.alAbrir = v), opciones: [["instaladas", t("sec.instaladas")], ["favoritas", t("sec.favoritas")]] },
    { etiqueta: t("aj.cerrar"), pista: t("aj.cerrarHint"), valor: ajustes.alCerrar, elegir: (v) => (ajustes.alCerrar = v), opciones: [["bandeja", t("aj.bandeja")], ["salir", t("aj.salir")]] },
    { etiqueta: t("aj.inicio"), pista: t("aj.inicioHint"), valor: inicioWin, elegir: ponerInicio, opciones: [[true, t("aj.si")], [false, t("aj.no")]] },
    { etiqueta: t("aj.sistema"), pista: t("aj.sistemaHint"), valor: ajustes.desbloqueadas, elegir: desbloquear, opciones: [[false, t("aj.bloqueadas")], [true, t("aj.desbloquear")]] },
    { etiqueta: t("aj.ver"), pista: t("aj.verHint"), valor: ajustes.verBloqueadas, elegir: (v) => (ajustes.verBloqueadas = v), opciones: [[false, t("aj.ocultas")], [true, t("aj.visibles")]] },
    { etiqueta: t("aj.carpetas"), pista: t("aj.carpetasHint"), valor: ajustes.carpetasApagadas, elegir: (v) => { ajustes.carpetasApagadas = v; llamar("poner_carpetas_apagadas", { valor: v }).then(ponerLista).catch(() => {}); }, opciones: [[false, t("aj.activadas")], [true, t("aj.desactivadas")]] },
    { etiqueta: t("aj.verCategorias"), pista: t("aj.verCategoriasHint"), valor: ajustes.verCategorias, elegir: (v) => (ajustes.verCategorias = v), opciones: [[true, t("aj.mostrar")], [false, t("aj.ocultar")]] },
    { etiqueta: t("aj.verRasgos"), pista: t("aj.verRasgosHint"), valor: ajustes.verRasgos, elegir: (v) => (ajustes.verRasgos = v), opciones: [[true, t("aj.mostrar")], [false, t("aj.ocultar")]] },
    { etiqueta: t("aj.buscarAct"), pista: t("aj.buscarActHint"), valor: ajustes.buscarActualizaciones, elegir: (v) => (ajustes.buscarActualizaciones = v), opciones: [[true, t("aj.si")], [false, t("aj.no")]] },
    { etiqueta: t("aj.escala"), pista: t("aj.escalaHint"), valor: ajustes.escala, elegir: (v) => (ajustes.escala = v), opciones: [[0.9, "90%"], [1, "100%"], [1.1, "110%"], [1.25, "125%"]] },
    { etiqueta: t("aj.idioma"), pista: "", valor: ajustes.idioma, elegir: ponerIdioma, opciones: [["es", "español"], ["en", "english"], ["zh", "中文"], ["pt", "português"], ["ja", "日本語"]] },
  ]);

  // ---- copia de la biblioteca ----
  async function exportar() {
    try {
      if (await llamar("exportar_biblioteca", { contenido: copiaBiblioteca() })) avisar("ok", t("ok.exportada"), t("ok.exportadaTexto"));
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    }
  }
  async function importar() {
    try {
      const texto = await llamar("importar_biblioteca");
      if (texto == null) return;
      const r = mezclarCopia(texto);
      if (!r) return avisar("err", t("err.importar"), "");
      avisar("ok", t("ok.importada", { c: r.colecciones, f: r.favoritas }), t("ok.importadaTexto"));
    } catch (e) {
      avisar("err", t("err.una"), String(e));
    }
  }

  // ---- atajos ----
  let grabando = $state(null);
  const bonita = (k) => (k === "Space" ? t("atajos.espacio") : k);
  const atajos = $derived([
    { id: "buscar", que: t("atajos.buscar") },
    { id: "todas", que: t("atajos.todas") },
    { id: "alternar", que: t("atajos.alternar") },
    { fijo: t("atajos.dobleClic"), que: t("atajos.doble") },
    { fijo: "Esc", que: t("atajos.esc") },
  ]);
  const cambiados = $derived(JSON.stringify(ajustes.atajos) !== JSON.stringify(ATAJOS));

  function tecla(e) {
    if (grabando) {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return (grabando = null);
      const c = comboDe(e);
      if (!c) return;
      const choca = Object.keys(ajustes.atajos).find((k) => k !== grabando && ajustes.atajos[k] === c);
      const antes = ajustes.atajos[grabando];
      ajustes.atajos = { ...ajustes.atajos, [grabando]: c, ...(choca ? { [choca]: antes } : {}) };
      grabando = null;
      avisar("ok", t("ok.atajo", { c: c.split("+").map(bonita).join("+") }), choca ? t("ok.atajoCambio") : "");
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      oncerrar();
    }
  }

  function resetear() {
    ajustes.atajos = { ...ATAJOS };
    grabando = null;
    avisar("ok", t("ok.atajosRestaurados"), "");
  }

  const novedades = $derived([t("nov.41"), t("nov.42"), t("nov.43"), t("nov.44")]);
</script>

<svelte:window onkeydowncapture={tecla} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="velo" onclick={oncerrar}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="modal" role="dialog" aria-modal="true" aria-label={t("settings")} tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <div class="lado">
      <span class="marca">tuna-fonts<i>.</i></span>
      {#each PESTANAS as p (p.id)}
        <button type="button" class="tab" class:activa={pestana === p.id} onclick={() => ((pestana = p.id), (grabando = null))}>
          <p.icono size={14} strokeWidth={1.9} />{p.texto()}
        </button>
      {/each}
    </div>

    <div class="cuerpo">
      <!-- Título y cerrar quedan fijos; solo se desplaza lo de debajo. -->
      <div class="cab">
        <h2>{pestana === "ajustes" ? t("settings") : pestana === "atajos" ? t("shortcuts") : ""}</h2>
        <button type="button" class="cerrar" title={t("close")} aria-label={t("close")} onclick={oncerrar}>
          <X size={13} strokeWidth={2} />
        </button>
      </div>

      <div class="scroll" class:sinbarra={pestana === "acerca"}>
      {#if pestana === "ajustes"}
        {#each filas as f (f.etiqueta)}
          <!-- Con muchas opciones (los idiomas), los botones van debajo, a todo el ancho. -->
          <div class="fila" class:apilada={f.opciones.length > 4}>
            <span class="txt">
              <span class="eti">{f.etiqueta}</span>
              {#if f.pista}<span class="pista">{f.pista}</span>{/if}
            </span>
            <Segmentado etiqueta={f.etiqueta} opciones={f.opciones.map(([valor, etiqueta]) => ({ valor, etiqueta }))} valor={f.valor} onelegir={f.elegir} />
          </div>
        {/each}
        <div class="fila">
          <span class="txt">
            <span class="eti">{t("aj.act")}</span>
            <span class="pista">{estadoAct}</span>
          </span>
          {#if nueva.estado === "available" && !nueva.cerrado}
            <button type="button" class="boton" onclick={oncerrar}>{t("act.verAviso")}</button>
          {:else}
            <button type="button" class="boton" disabled={nueva.estado === "buscando" || !enTauri} onclick={() => buscarApp(true)}>{t("act.buscarAhora")}</button>
          {/if}
        </div>
        <div class="fila">
          <span class="txt">
            <span class="eti">{t("bib.titulo")}</span>
            <span class="pista">{t("bib.pista")}</span>
          </span>
          <span class="botones">
            <button type="button" class="boton" disabled={!enTauri} onclick={exportar}>{t("bib.exportar")}</button>
            <button type="button" class="boton" disabled={!enTauri} onclick={importar}>{t("bib.importar")}</button>
          </span>
        </div>
        {#if nRespaldo > 0}
          <div class="fila">
            <span class="txt">
              <span class="eti">{t("aj.restaurar")}</span>
              <span class="pista">{t("aj.restaurarHint", { n: nRespaldo })}</span>
            </span>
            <button type="button" class="boton" disabled={fuentes.ocupado} onclick={restaurar}>{t("aj.restaurar")}</button>
          </div>
        {/if}
        <div class="fila fuentewin">
          <span class="txt">
            <span class="eti">{t("fw.titulo")} <span class="exp">{t("fw.experimental")}</span></span>
            <span class="pista">{fuenteWin ? t("fw.ahora", { f: fuenteWin }) : t("fw.pista")}</span>
          </span>
          <span class="botones">
            {#if fuenteWin}
              <button type="button" class="boton" disabled={fuenteOcupado || !enTauri} onclick={() => aplicarFuente(null)}>{t("fw.volver")}</button>
            {/if}
          </span>
          {#if !aptas.length}
            <span class="pista aviso-fw" style="color: var(--ink2)">{t("fw.ninguna")}</span>
          {:else}
          <div class="fw-elegir">
            <SelectorFuente opciones={opcionesFw} bind:valor={fuenteElegida} onelegir={() => (fuenteSeguro = false)} />
            <button type="button" class="boton aplicar" class:peligro={fuenteSeguro} disabled={fuenteOcupado || !fuenteElegida || !enTauri} onclick={() => aplicarFuente(fuenteElegida)}>
              {fuenteSeguro ? t("fw.seguro") : t("fw.aplicar")}
            </button>
          </div>
          {/if}
          {#if fuenteElegida && aptas.length}
            <!-- Así se verían los menús y las ventanas de Windows -->
            <!-- Una ventana de Windows en miniatura, toda con la fuente elegida -->
            <div class="fw-previa" style:font-family={`"${fuenteElegida}", "Segoe UI"`}>
              <div class="fw-titulo">
                <span class="fw-icono"></span><span>{t("fw.ventana")}</span>
                <span class="fw-ctl"><i></i><i></i><i></i></span>
              </div>
              <div class="fw-barra"><span>{t("fw.archivo")}</span><span>{t("fw.edicion")}</span><span>{t("fw.ver")}</span></div>
              <div class="fw-cuerpo">
                <div class="fw-lado">
                  <span class="on">{t("fw.ventana")}</span><span>{t("fw.descargas")}</span><span>{t("fw.imagenes")}</span>
                </div>
                <div class="fw-archivos">
                  <b>{t("fw.ventana")}</b>
                  <span>{t("fw.texto")}</span>
                  <span class="fw-arch"><i></i>presupuesto 2027.docx</span>
                  <span class="fw-arch"><i></i>logo final (de verdad).png</span>
                </div>
              </div>
            </div>
          {/if}
          {#if fuenteSeguro}<span class="pista aviso-fw">{t("fw.aviso")}</span>{/if}
          {#if fuenteHecho}
            <div class="fw-hecho">
              <span class="pista">{t("fw.cerrarSesion")}</span>
              <button type="button" class="boton" onclick={() => llamar("cerrar_sesion").catch(() => {})}>{t("fw.cerrarAhora")}</button>
            </div>
          {/if}
        </div>
        <div class="prueba">
          <span class="eti">{t("defSample")}</span>
          <input bind:value={ajustes.textoPrueba} placeholder={t("defaultSample")} spellcheck="false" />
        </div>
      {:else if pestana === "atajos"}
        <span class="pista menos">{t("atajos.hint")}</span>
        <div class="atajos">
          {#each atajos as a (a.que)}
            {#if a.id}
              <button type="button" class="teclas" class:grabando={grabando === a.id} title={t("atajos.cambiar")} onclick={() => (grabando = grabando === a.id ? null : a.id)}>
                {#if grabando === a.id}
                  <kbd>{t("atajos.pulsa")}</kbd>
                {:else}
                  {#each ajustes.atajos[a.id].split("+") as k (k)}<kbd>{bonita(k)}</kbd>{/each}
                {/if}
              </button>
            {:else}
              <span class="teclas fijo" title={t("atajos.fijo")}><kbd>{a.fijo}</kbd></span>
            {/if}
            <span class="que">{a.que}</span>
          {/each}
        </div>
        {#if cambiados}
          <button type="button" class="boton suelto" onclick={resetear}>{t("atajos.reset")}</button>
        {/if}
      {:else}
        <div class="acerca">
          <img src="/icon.svg" width="64" height="64" alt="" draggable="false" />
          <div class="nombre">
            <span class="marca grande">tuna-fonts<i>.</i></span>
            <span class="ver">{t("version", { v: version })}</span>
          </div>
        </div>
        <p class="tagline">{t("tagline")}</p>
        <div class="numeros">
          {#each [[cuentas.instaladas, t("acerca.instaladas")], [cuentas.activas, t("acerca.activas")], [cuentas.favoritas, t("acerca.favoritas")]] as [n, l] (l)}
            <div class="dato"><span class="n num">{n}</span><span class="l">{l}</span></div>
          {/each}
        </div>
        <div class="nov">
          <span class="etiqueta">{t("whatsNew", { v: version })}</span>
          {#each novedades as n (n)}
            <div class="linea"><span class="punto"></span><span>{n}</span></div>
          {/each}
        </div>
        <!-- Apoyo con Ko-fi: una tarjeta tranquila, sin avisos ni ventanas que interrumpan.
             El botón es el oficial de Ko-fi (su taza y su letra), dibujado aquí: la app no carga nada de fuera. -->
        <div class="apoyo">
          <span class="apoyo-txt">
            <b>{t("acerca.apoyar")}</b>
            <span>{t("acerca.apoyarTexto")}</span>
          </span>
          <button type="button" class="kofi" onclick={() => abrirWeb("kofi")}>
            <img class="taza" src={tazaKofi} width="27" height="22" alt="" draggable="false" />
            {t("acerca.kofi")}
          </button>
        </div>
        <div class="enlaces">
          <div class="enlace">
            <span class="l">{t("acerca.masTuna")}</span>
            <button type="button" class="link" onclick={() => abrirWeb("tuna-dlp")}>tuna-dlp<ArrowUpRight size={12} strokeWidth={2} /></button>
          </div>
          <div class="enlace">
            <span class="l">{t("acerca.fallo")}</span>
            <button type="button" class="link" onclick={() => abrirWeb("fallo")}>{t("acerca.abrirFallo")}<ArrowUpRight size={12} strokeWidth={2} /></button>
          </div>
        </div>
        <div class="firma">
          <span class="marca cueva">{t("madeIn")}</span>
          <span class="copy">© 2026 atunfrito · MIT</span>
        </div>
      {/if}
      </div>
    </div>
  </div>
</div>

<style>

  .velo { position: absolute; inset: 0; z-index: 15; background: var(--velo); display: flex; align-items: center; justify-content: center; animation: tf-fade 0.15s ease-out; }
  .modal {
    width: 680px;
    height: 600px;
    max-height: calc(100% - 40px);
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr);
    border-radius: 14px;
    overflow: hidden;
    background: var(--win);
    box-shadow: 0 30px 70px rgba(0, 0, 0, 0.3), 0 0 0 1px var(--line2);
    animation: tf-up 0.22s ease-out;
    outline: none;
  }
  .lado { background: var(--side); border-right: 1px solid var(--line); padding: 16px 10px; display: flex; flex-direction: column; gap: 2px; }
  .lado .marca { padding: 0 10px 10px; font-size: 20px; }
  .tab {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 30px;
    padding: 0 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink2);
    font: 500 var(--fs-body) var(--sans);
    text-align: left;
    transition: background-color 0.15s, color 0.15s;
  }
  .tab :global(svg) { opacity: 0.7; }
  .tab:hover { background: var(--hov); }
  .tab.activa { background: var(--chip); color: var(--ink); font-weight: 600; }
  .tab.activa :global(svg) { opacity: 1; }
  .cuerpo { min-height: 0; display: flex; flex-direction: column; }
  .cab { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 14px 14px 10px 26px; }
  /* La barra de desplazamiento va separada del borde redondeado y siempre en
     su sitio (gutter estable), para que se vea y no mueva el contenido. */
  /* En «acerca de» cabe casi entero: se puede seguir bajando con la rueda, sin barra. */
  .scroll.sinbarra { scrollbar-width: none; }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
    margin: 0 6px 10px 0;
    padding: 4px 14px 12px 26px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .scroll { scrollbar-color: var(--off) transparent; }
  /* Hijos directos de una columna con scroll: sin esto, los de alto fijo se aplastan. */
  .scroll > :global(*) { flex-shrink: 0; }
  .cerrar {
    flex: none;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 50%;
    background: var(--chip);
    color: var(--ink2);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cerrar:hover { background: var(--line2); color: var(--ink); }
  h2 { margin: 0; font-size: var(--fs-title); font-weight: 700; letter-spacing: -0.02em; }
  .fila.apilada { flex-direction: column; align-items: stretch; gap: 10px; }
  .fila.apilada :global(.seg) { width: 100%; }
  .fila.apilada :global(.seg > *) { flex: 1; }
  .fila { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding-bottom: 14px; border-bottom: 1px solid var(--line); }
  .txt { display: flex; flex-direction: column; gap: 3px; }
  .eti { font-size: var(--fs-body); font-weight: 600; }
  .pista { font-size: var(--fs-small); color: var(--ink2); }
  .pista.menos { font-size: var(--fs-small); }
  .botones { display: flex; gap: 6px; flex: none; }
  .prueba { display: flex; flex-direction: column; gap: 8px; }
  .prueba input { height: 32px; padding: 0 10px; border-radius: 8px; border: 0; box-shadow: 0 0 0 1px var(--line2); background: var(--field); font: 500 var(--fs-body) var(--sans); color: var(--ink); outline: 0; }
  .boton { flex: none; height: 28px; padding: 0 12px; border: 0; border-radius: 999px; background: var(--chip); color: var(--ink); font: 600 var(--fs-small) var(--sans); }
  .boton:hover:not(:disabled) { background: var(--ink); color: var(--win); }
  .boton.suelto { align-self: flex-start; }
  .boton.peligro { background: var(--red); color: #fff; }
  .fuentewin { flex-wrap: wrap; row-gap: 10px; }
  .exp { margin-left: 4px; padding: 1px 6px; border-radius: 999px; background: var(--chip); color: var(--ink2); font-size: var(--fs-meta); font-weight: 600; }
  .fw-elegir { flex-basis: 100%; display: flex; gap: 8px; align-items: center; }
  .boton.aplicar { height: 46px; padding: 0 18px; border-radius: 12px; }
  .fw-previa { flex-basis: 100%; border-radius: 12px; overflow: hidden; background: var(--field); box-shadow: 0 10px 30px -12px rgba(0, 0, 0, 0.25), 0 0 0 1px var(--line2); font-size: 12.5px; color: var(--ink); }
  .fw-titulo { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 0 0 12px; background: var(--side); font-size: 12px; }
  .fw-icono { width: 14px; height: 11px; border-radius: 2px; background: #f1c24d; }
  .fw-ctl { margin-left: auto; display: flex; height: 100%; }
  .fw-ctl i { width: 40px; display: grid; place-items: center; }
  .fw-ctl i::before { content: ""; width: 9px; height: 9px; border: 1px solid var(--ink2); border-radius: 1px; }
  .fw-ctl i:first-child::before { height: 0; border-width: 1px 0 0; }
  /* la X: dos rayas cruzadas */
  .fw-ctl i:last-child { position: relative; }
  .fw-ctl i:last-child::before, .fw-ctl i:last-child::after { content: ""; position: absolute; left: 50%; top: 50%; width: 11px; height: 1px; border: 0; background: var(--ink2); }
  .fw-ctl i:last-child::before { transform: translate(-50%, -50%) rotate(45deg); }
  .fw-ctl i:last-child::after { transform: translate(-50%, -50%) rotate(-45deg); }
  .fw-barra { display: flex; gap: 18px; padding: 7px 12px; border-bottom: 1px solid var(--line); background: var(--side); color: var(--ink2); }
  .fw-cuerpo { display: grid; grid-template-columns: 120px minmax(0, 1fr); }
  .fw-lado { display: flex; flex-direction: column; gap: 2px; padding: 8px; border-right: 1px solid var(--line); }
  .fw-lado span { padding: 4px 8px; border-radius: 6px; color: var(--ink2); }
  .fw-lado span.on { background: var(--chip); color: var(--ink); font-weight: 600; }
  .fw-archivos { display: flex; flex-direction: column; gap: 4px; padding: 10px 14px 12px; }
  .fw-archivos b { font-size: 16px; font-weight: 700; }
  .fw-archivos > span:not(.fw-arch) { color: var(--ink2); margin-bottom: 4px; }
  .fw-arch { display: flex; align-items: center; gap: 8px; }
  .fw-arch i { width: 12px; height: 14px; border-radius: 2px; background: var(--line2); }
  .aviso-fw { flex-basis: 100%; color: var(--red); }
  .fw-hecho { flex-basis: 100%; display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .atajos { display: grid; grid-template-columns: auto 1fr; gap: 10px 14px; font-size: var(--fs-body); color: var(--ink2); }
  .teclas { justify-self: start; display: flex; gap: 3px; padding: 4px; margin: -4px; border: 0; border-radius: 8px; background: transparent; transition: background-color 0.15s, box-shadow 0.15s; }
  button.teclas:hover { background: var(--hov); }
  .teclas.grabando { box-shadow: 0 0 0 2px var(--ink); }
  .teclas.fijo { cursor: default; }
  .que { align-self: center; }
  kbd {
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    border-radius: 5px;
    background: var(--chip);
    box-shadow: inset 0 -1px 0 var(--line2);
    font: 600 var(--fs-meta) var(--sans);
    color: var(--ink);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .acerca { display: flex; align-items: center; gap: 16px; }
  .acerca img { display: block; }
  .nombre { display: flex; flex-direction: column; gap: 4px; }
  .grande { font-size: 32px; }
  .ver { font: 500 var(--fs-small) var(--mono); color: var(--ink2); }
  .tagline { margin: 0; font-size: var(--fs-body); line-height: 1.5; color: var(--ink2); }
  .numeros { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .dato { display: flex; flex-direction: column; gap: 2px; padding: 8px 12px; border-radius: 10px; background: var(--chip); }
  .dato .n { font-size: 20px; font-weight: 700; letter-spacing: -0.03em; line-height: 1.1; }
  .dato .l { font-size: var(--fs-small); color: var(--ink2); }
  .nov { display: flex; flex-direction: column; gap: 6px; }
  .linea { display: flex; gap: 9px; align-items: baseline; font-size: var(--fs-small); line-height: 1.5; }
  .punto { flex: none; width: 5px; height: 5px; border-radius: 50%; background: var(--red); transform: translateY(-2px); }
  .apoyo {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 16px;
    padding: 14px 14px 14px 16px;
    border-radius: 12px;
    background: var(--chip);
  }
  .apoyo-txt { display: flex; flex-direction: column; gap: 2px; font-size: var(--fs-small); line-height: 1.4; color: var(--ink2); }
  .apoyo-txt b { font-size: var(--fs-body); font-weight: 600; color: var(--ink); }
  /* El botón oficial de Ko-fi (oscuro; en el tema oscuro, el beige), dibujado
     aquí con su taza y su letra: la app no carga nada de Ko-fi. */
  .taza { display: block; flex: none; }
  .kofi {
    height: 40px;
    padding: 0 18px 0 11px;
    border: 1.5px solid #202020;
    border-radius: 11px;
    background: #202020;
    color: #fff;
    font: 600 var(--fs-body) "Poppins", var(--sans);
    display: flex;
    align-items: center;
    gap: 9px;
    white-space: nowrap;
    transition: transform 0.15s, opacity 0.15s;
  }
  .kofi:hover { opacity: 0.88; }
  .kofi:active { transform: translateY(1px); }
  :global([data-theme="dark"]) .kofi { background: #f2eee6; color: #202020; }
  .enlaces { display: flex; flex-direction: column; gap: 6px; padding-top: 12px; border-top: 1px solid var(--line); }
  .enlace { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: var(--fs-small); color: var(--ink2); }
  .link { display: inline-flex; align-items: center; gap: 3px; padding: 0; border: 0; background: transparent; color: var(--ink); font: 600 var(--fs-small) var(--sans); text-decoration: underline; text-decoration-color: var(--line2); text-underline-offset: 3px; }
  .link:hover { text-decoration-color: var(--ink); }
  .firma { flex: none; margin-top: auto; display: flex; align-items: flex-end; justify-content: space-between; }
  .cueva { font-size: var(--fs-title); color: var(--red); }
  .copy { font: 400 var(--fs-meta) var(--mono); color: var(--ink3); }
</style>
