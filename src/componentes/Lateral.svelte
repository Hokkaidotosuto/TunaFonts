<script>
  import { SlidersHorizontal, Sun, Moon, Plus, ChevronRight, EyeOff, Eye } from "@lucide/svelte";
  import Segmentado from "./Segmentado.svelte";
  import Actualizacion from "./Actualizacion.svelte";
  import Apoyo from "./Apoyo.svelte";
  import { temaActual, ponerTema, version } from "../lib/ajustes.svelte.js";
  import { arrastre } from "../lib/arrastre.svelte.js";
  import { t } from "../lib/i18n.svelte.js";

  // seccion: instaladas | descubrir | favoritas | col:<id> | car:<ruta>
  let {
    seccion, cat, cuentas, catCuentas, rasgo = null, rasgoCuentas = {}, subcat = null, subCuentas = {}, colecciones, carpetas, abiertas = {}, plegados = {}, verCategorias = true, verRasgos = true, pie, renombrando = $bindable(),
    onseccion, oncat, onsubcat, onrasgo, onnueva, onrenombrar, onanadirCarpeta, onabrir, onalternarCarpeta, onplegar, onajustes, onacerca,
    excluidas = [], cambiandoCarpetas = false, onexcluir, onincluir,
  } = $props();

  const CATEGORIAS = ["sans", "serif", "script", "display", "mono", "otros"];
  const categoriasVisibles = $derived(CATEGORIAS.filter((c) => (catCuentas[c] ?? 0) > 0 || cat === c));
  const SUBCATEGORIAS = { serif: ["antigua", "transicion", "moderna", "slab"], sans: ["grotesca", "humanista", "geometrica", "redondeada"] };
  const subVisibles = $derived((SUBCATEGORIAS[cat] ?? []).filter((s) => (subCuentas[s] ?? 0) > 0 || subcat === s));
  const RASGOS = ["smcp", "onum", "tnum", "liga", "swsh", "ss", "frac"];
  const rasgosVisibles = $derived(RASGOS.filter((r) => (rasgoCuentas[r] ?? 0) > 0 || rasgo === r));

  let borrador = $state("");
  let campo = $state();

  $effect(() => {
    if (renombrando && campo) {
      borrador = colecciones.find((c) => c.id === renombrando)?.nombre ?? "";
      campo.focus();
      campo.select();
    }
  });

  function terminar(guardar) {
    if (guardar) onrenombrar(renombrando, borrador);
    renombrando = null;
  }

  // Colección nueva: campo en línea; solo se crea con Enter y un nombre.
  let creando = $state(false);
  let nombreNuevo = $state("");
  let campoNuevo = $state();
  $effect(() => {
    if (creando && campoNuevo) campoNuevo.focus();
  });
  function empezarNueva() {
    if (plegados.col) onplegar("col");
    nombreNuevo = "";
    creando = true;
  }
  function acabarNueva(crear) {
    const n = nombreNuevo.trim();
    creando = false;
    if (crear && n) onnueva(n);
  }
</script>

{#snippet item(texto, activo, ir, cuenta, extra = {})}
  <button
    type="button"
    class="item"
    class:activo
    class:diana={extra.diana}
    onclick={ir}
    ondblclick={extra.doble}
    title={extra.titulo}
    data-coleccion={extra.coleccion}
    aria-current={activo ? "page" : undefined}
  >
    <span class="punto" class:rojo={extra.rojo}></span>
    <span class="texto">{texto}</span>
    {#if cuenta != null && cuenta !== ""}<span class="cuenta num">{cuenta}</span>{/if}
  </button>
{/snippet}

<!-- Una carpeta vigilada o subcarpeta: flecha para desplegar, punto con su
     estado (pulsarlo activa o desactiva todo lo de dentro) y nombre con cuenta. -->
{#snippet carpetaNodo(c)}
  {@const abierta = !!abiertas[c.ruta]}
  {@const activo = seccion === "car:" + c.ruta}
  <div class="nodo" class:activo style:--nivel={c.nivel}>
    <button
      type="button"
      class="flecha"
      class:abierta
      class:sin={!c.hijos.length}
      tabindex={c.hijos.length ? 0 : -1}
      aria-hidden={!c.hijos.length}
      aria-expanded={c.hijos.length ? abierta : undefined}
      aria-label={abierta ? t("car.plegar") : t("car.desplegar")}
      onclick={() => c.hijos.length && onabrir(c.ruta)}
    ><ChevronRight size={12} strokeWidth={2.2} /></button>
    <button
      type="button"
      class="estado {c.estado}"
      disabled={!c.total}
      title={c.estado === "todo" ? t("car.desactivarTodo") : c.estado === "parte" ? t("car.parte", { a: c.activos, n: c.total }) + " · " + t("car.activarTodo") : t("car.activarTodo")}
      aria-label={c.estado === "todo" ? t("car.desactivarTodo") : t("car.activarTodo")}
      onclick={() => onalternarCarpeta(c)}
    ></button>
    <button type="button" class="nombre" onclick={() => onseccion("car:" + c.ruta)} title={c.ruta} aria-current={activo ? "page" : undefined}>
      <span class="texto">{c.nombre}</span>
      <span class="cuenta num">{c.cuenta}</span>
    </button>
    {#if c.puedeExcluir}
      <button type="button" class="excluir" title={t("car.excluir")} aria-label={t("car.excluir")} disabled={cambiandoCarpetas} onclick={() => onexcluir(c.ruta)}>
        <EyeOff size={14} />
      </button>
    {/if}
  </div>
  {#if abierta}
    {#each c.hijos as h (h.ruta)}
      {@render carpetaNodo(h)}
    {/each}
  {/if}
{/snippet}

<!-- Título de sección que pliega y despliega lo de debajo (se recuerda). -->
{#snippet plegable(grupo, texto)}
  <button type="button" class="plegar" class:plegado={plegados[grupo]} aria-expanded={!plegados[grupo]} title={plegados[grupo] ? t("lat.desplegar") : t("lat.plegar")} onclick={() => onplegar(grupo)}>
    <span>{texto}</span><ChevronRight size={11} strokeWidth={2.4} />
  </button>
{/snippet}

{#snippet cabecera(grupo, texto, titulo, alPulsar, deshabilitado = false)}
  <div class="titulo con-mas">
    {@render plegable(grupo, texto)}
    <button type="button" class="mas" disabled={deshabilitado} onclick={alPulsar} title={titulo} aria-label={titulo}>
      <Plus size={13} strokeWidth={2} />
    </button>
  </div>
{/snippet}

<aside>
  <div class="cabeza" data-tauri-drag-region>
    <img src="/icon.svg" width="24" height="24" alt="" draggable="false" />
    <span class="marca" data-tauri-drag-region>tuna-fonts<i>.</i></span>
  </div>

  <nav>
    <div class="grupo">
      <span class="titulo">{t("grupo.biblioteca")}</span>
      {@render item(t("sec.instaladas"), seccion === "instaladas", () => onseccion("instaladas"), cuentas.instaladas)}
      {@render item(t("sec.descubrir"), seccion === "descubrir", () => onseccion("descubrir"), cuentas.descubrir)}
      <!-- Sin favoritas no sale (salvo si estás dentro): aparece con el primer corazón. -->
      {#if cuentas.favoritas || seccion === "favoritas"}
        {@render item(t("sec.favoritas"), seccion === "favoritas", () => onseccion("favoritas"), cuentas.favoritas, { rojo: true })}
      {/if}
    </div>

    <div class="grupo">
      {@render cabecera("col", t("grupo.colecciones"), t("col.nueva"), empezarNueva)}
      {#each plegados.col ? [] : colecciones as c (c.id)}
        {#if renombrando === c.id}
          <input
            class="renombrar"
            bind:this={campo}
            bind:value={borrador}
            onkeydown={(e) => {
              if (e.key === "Enter") terminar(true);
              if (e.key === "Escape") (e.stopPropagation(), terminar(false));
            }}
            onblur={() => terminar(true)}
          />
        {:else}
          {@render item(c.nombre, seccion === "col:" + c.id, () => onseccion("col:" + c.id), c.fuentes.length, {
            doble: () => (renombrando = c.id),
            coleccion: c.id,
            diana: arrastre.activo && arrastre.sobre === c.id,
            titulo: t("col.pista"),
          })}
        {/if}
      {/each}
      {#if creando}
        <input
          class="renombrar"
          bind:this={campoNuevo}
          bind:value={nombreNuevo}
          placeholder={t("col.nuevaNombre")}
          aria-label={t("col.nueva")}
          onkeydown={(e) => {
            if (e.key === "Enter") acabarNueva(true);
            if (e.key === "Escape") (e.stopPropagation(), acabarNueva(false));
          }}
          onblur={() => acabarNueva(false)}
        />
      {/if}
    </div>

    <div class="grupo">
      {@render cabecera("car", t("grupo.carpetas"), t("car.anadir"), onanadirCarpeta, cambiandoCarpetas)}
      {#each plegados.car ? [] : carpetas as c (c.ruta)}
        {@render carpetaNodo(c)}
      {/each}
      {#if !plegados.car && excluidas.length}
        <div class="excluidas">
          <div class="titulo">{t("car.excluidas")}</div>
          {#each excluidas as c (c.ruta)}
            <div class="nodo excluida">
              <span class="texto" title={c.ruta}>{c.nombre}</span>
              <button type="button" class="incluir" title={t("car.incluir")} aria-label={t("car.incluir") + " · " + c.nombre} disabled={cambiandoCarpetas} onclick={() => onincluir(c.ruta)}>
                <Eye size={14} />
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>

    <!-- Solo las categorías con alguna fuente (y la elegida, aunque se quede vacía, para poder quitarla). -->
    {#if verCategorias && categoriasVisibles.length}
      <div class="grupo">
        <div class="titulo">{@render plegable("cat", t("grupo.categorias"))}</div>
        {#each plegados.cat ? [] : categoriasVisibles as c (c)}
          {@render item(t("cat." + c), cat === c && !subcat, () => oncat(cat === c && !subcat ? null : c), catCuentas[c] ?? 0)}
          <!-- Al elegir serif o sans, sus subcategorías debajo. -->
          {#if cat === c && subVisibles.length}
            <div class="subs">
              {#each subVisibles as s (s)}
                {@render item(t("sub." + s), subcat === s, () => onsubcat(subcat === s ? null : s), subCuentas[s] ?? 0, { titulo: t("sub." + s + "Pista") })}
              {/each}
            </div>
          {/if}
        {/each}
      </div>
    {/if}

    <!-- Funciones OpenType que traen las fuentes (no en Descubrir: el catálogo no las dice). -->
    {#if verRasgos && rasgosVisibles.length}
      <div class="grupo">
        <div class="titulo">{@render plegable("ras", t("grupo.rasgos"))}</div>
        {#each plegados.ras ? [] : rasgosVisibles as r (r)}
          {@render item(t("ras." + r), rasgo === r, () => onrasgo(rasgo === r ? null : r), rasgoCuentas[r] ?? 0, { titulo: t("ras." + r + "Pista") })}
        {/each}
      </div>
    {/if}
  </nav>

  <div class="pie">
    <Actualizacion />
    <Apoyo />
    <span class="nota num">{pie}</span>
    <div class="fila">
      <button type="button" class="ajustes" onclick={onajustes}>
        <SlidersHorizontal size={15} strokeWidth={1.9} />{t("settings")}
      </button>
      <Segmentado
        etiqueta={t("aj.tema")}
        opciones={[
          { valor: "light", icono: Sun, titulo: t("light") },
          { valor: "dark", icono: Moon, titulo: t("dark") },
        ]}
        valor={temaActual()}
        onelegir={ponerTema}
        ancho={30}
        alto={22}
      />
    </div>
    <button type="button" class="version" onclick={onacerca}>v{version} · {t("about")}</button>
  </div>
</aside>

<style>
  aside {
    background: var(--side);
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 0 10px 14px;
    transition: background-color 0.3s;
  }
  .cabeza { flex: none; height: 52px; display: flex; align-items: center; gap: 8px; padding: 0 8px; }
  .cabeza img { display: block; flex: none; }
  .cabeza .marca { display: flex; align-items: center; height: 24px; font-size: var(--fs-title); transform: translateY(1px); }
  nav { flex: 1 1 auto; min-height: 0; overflow-y: auto; margin: 0 -6px; padding: 0 6px 6px; }
  .grupo { display: flex; flex-direction: column; gap: 1px; margin-top: 14px; }
  .grupo:first-child { margin-top: 2px; }
  .titulo { padding: 0 10px 6px; font-size: var(--fs-meta); font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink3); }
  .item {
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
    transition: background-color 0.15s, color 0.15s, box-shadow 0.15s;
  }
  .item:hover { background: var(--hov); }
  .item.activo { background: var(--chip); color: var(--ink); font-weight: 600; }
  .item.diana { box-shadow: inset 0 0 0 1.5px var(--red); }
  .punto { width: 7px; height: 7px; flex: none; border-radius: 50%; box-shadow: inset 0 0 0 1.5px var(--line2); }
  .activo .punto { background: var(--ink); box-shadow: none; }
  .activo .punto.rojo { background: var(--red); }
  /* La cabecera mide lo mismo que el botón y el hueco de abajo va fuera
     (margen, no relleno), así el fondo del «+» queda centrado con el texto. */
  .con-mas { display: flex; align-items: center; justify-content: space-between; height: 20px; padding: 0 2px 0 10px; margin-bottom: 4px; }
  .mas {
    flex: none; width: 20px; height: 20px; padding: 0; display: grid; place-items: center;
    border: 0; border-radius: 5px; background: transparent; color: var(--ink3);
    transition: background-color 0.15s, color 0.15s;
  }
  .mas :global(svg) { display: block; }
  .mas:hover { background: var(--hov); color: var(--ink); }
  .mas:disabled { opacity: 0.3; cursor: default; }
  .texto { flex: 1 1 auto; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; padding-right: 1px; }
  .cuenta { margin-left: auto; font-size: var(--fs-small); color: var(--ink3); }
  /* Títulos de sección que se pliegan: la flecha solo se ve al pasar o si está plegada */
  .plegar {
    display: inline-flex; align-items: center; gap: 4px; padding: 0; border: 0; background: transparent;
    font: inherit; letter-spacing: inherit; text-transform: inherit; color: inherit; cursor: pointer;
    transition: color 0.15s;
  }
  .plegar :global(svg) { display: block; opacity: 0; transform: rotate(90deg); transition: opacity 0.15s, transform 0.2s cubic-bezier(0.3, 1.3, 0.5, 1); }
  .plegar:hover { color: var(--ink2); }
  .plegar:hover :global(svg), .plegar:focus-visible :global(svg), .plegar.plegado :global(svg) { opacity: 1; }
  .plegar.plegado :global(svg) { transform: none; }
  .grupo:has(.plegado) { gap: 0; }

  .subs { display: flex; flex-direction: column; gap: 1px; padding-left: 16px; animation: tf-up 0.2s ease-out; }

  /* Árbol de carpetas vigiladas */
  .nodo {
    display: flex;
    align-items: center;
    height: 30px;
    padding-left: calc(2px + var(--nivel, 0) * 14px);
    border-radius: 6px;
    color: var(--ink2);
    transition: background-color 0.15s, color 0.15s;
  }
  .nodo:hover { background: var(--hov); }
  .nodo.activo { background: var(--chip); color: var(--ink); }
  .nodo.activo .nombre { font-weight: 600; }
  .nodo button { border: 0; background: transparent; color: inherit; padding: 0; }
  .flecha {
    flex: none; width: 18px; height: 22px; display: grid; place-items: center; border-radius: 5px; color: var(--ink3) !important;
    transition: color 0.15s, background-color 0.15s;
  }
  .flecha :global(svg) { display: block; transition: transform 0.2s cubic-bezier(0.3, 1.3, 0.5, 1); }
  .flecha.abierta :global(svg) { transform: rotate(90deg); }
  .flecha:hover { background: var(--hov); color: var(--ink) !important; }
  .flecha.sin { visibility: hidden; }
  /* El punto: lleno = todo activo, mitad = parte, hueco = nada. */
  .estado { position: relative; flex: none; width: 20px; height: 22px; border-radius: 5px; }
  .estado::after {
    content: ""; position: absolute; left: 6px; top: 7.5px; width: 8px; height: 8px; border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px var(--line2);
    transition: background 0.2s, box-shadow 0.2s, transform 0.2s cubic-bezier(0.3, 1.5, 0.5, 1);
  }
  .estado.todo::after { background: var(--ink); box-shadow: none; }
  .estado.parte::after { background: linear-gradient(90deg, var(--ink) 50%, transparent 50%); box-shadow: inset 0 0 0 1.5px var(--ink); }
  .estado.nada::after { box-shadow: inset 0 0 0 1.5px var(--ink3); }
  .estado:not(:disabled):hover::after { transform: scale(1.3); }
  .estado:disabled { cursor: default; }
  .nombre { flex: 1 1 auto; min-width: 0; height: 30px; display: flex; align-items: center; gap: 9px; padding: 0 10px 0 2px !important; font: 500 var(--fs-body) var(--sans); text-align: left; }
  .nodo .excluir, .nodo .incluir {
    flex: none; width: 24px; height: 24px; margin-right: 2px; display: grid; place-items: center;
    border-radius: 5px; color: var(--ink2);
  }
  .excluir { opacity: 0.35; transition: opacity 0.15s; }
  .nodo:hover .excluir, .excluir:focus-visible { opacity: 1; }
  .nodo .excluir:hover, .nodo .incluir:hover { background: var(--hov); color: var(--ink); }
  .excluir:disabled, .incluir:disabled { opacity: 0.3; }
  .excluidas { margin-top: 6px; }
  .excluida { height: 26px; padding-left: 10px; font-size: var(--fs-small); }

  .renombrar {
    height: 30px;
    padding: 0 10px;
    border: 0;
    border-radius: 6px;
    background: var(--field);
    box-shadow: 0 0 0 1.5px var(--red);
    font: 600 var(--fs-body) var(--sans);
    color: var(--ink);
    outline: 0;
    width: 100%;
  }
  .renombrar::placeholder { color: var(--ink3); font-weight: 500; }
  .pie { flex: none; display: flex; flex-direction: column; gap: 10px; padding: 10px 4px 0; }
  .nota { font-size: var(--fs-small); color: var(--ink3); padding: 0 6px; }
  .fila { display: flex; align-items: center; gap: 6px; }
  .ajustes {
    flex: 1;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--ink2);
    font: 600 var(--fs-small) var(--sans);
    transition: background-color 0.15s, color 0.15s;
  }
  .ajustes:hover { background: var(--hov); color: var(--ink); }
  .version { align-self: flex-start; padding: 0 6px; border: 0; background: transparent; color: var(--ink3); font: 500 var(--fs-meta) var(--mono); transition: color 0.15s; }
  .version:hover { color: var(--ink); }
</style>
