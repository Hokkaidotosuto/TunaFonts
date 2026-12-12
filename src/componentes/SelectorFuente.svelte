<script>
  // Desplegable de fuentes con el estilo de la app (no el <select> de Windows):
  // cada fuente se ve escrita con su propia tipografía, con buscador arriba y
  // flechas, Intro y Esc. Se cierra al pulsar fuera.
  import { ChevronDown, Check, Search } from "@lucide/svelte";
  import { t } from "../lib/i18n.svelte.js";

  /** opciones: [{ nombre, detalle }] */
  let { opciones, valor = $bindable(), onelegir = () => {} } = $props();

  let abierto = $state(false);
  let q = $state("");
  let marcada = $state(0);
  let raiz;
  let lista;
  let buscador = $state();
  // Hacia arriba si debajo no cabe (dentro de ajustes la fila está casi al final).
  let arriba = $state(false);
  let alto = $state(248);

  const elegida = $derived(opciones.find((o) => o.nombre === valor));
  const visibles = $derived(q.trim() ? opciones.filter((o) => o.nombre.toLowerCase().includes(q.trim().toLowerCase())) : opciones);

  function abrir() {
    const r = raiz.getBoundingClientRect();
    const caja = raiz.closest(".scroll")?.getBoundingClientRect() ?? { top: 0, bottom: innerHeight };
    const abajo = caja.bottom - r.bottom, encima = r.top - caja.top;
    arriba = abajo < 320 && encima > abajo;
    // La lista, como mucho lo que quepa en ese lado (menos el buscador y los márgenes).
    alto = Math.max(120, Math.min(248, (arriba ? encima : abajo) - 62));
    abierto = true;
    q = "";
    marcada = Math.max(0, opciones.findIndex((o) => o.nombre === valor));
    // Al abrir, la elegida a la vista y el foco en el buscador.
    requestAnimationFrame(() => {
      buscador?.focus();
      lista?.children[marcada]?.scrollIntoView({ block: "center" });
    });
  }
  function elegir(o) {
    valor = o.nombre;
    abierto = false;
    onelegir(o.nombre);
  }
  function tecla(e) {
    if (e.key === "Escape") return (e.preventDefault(), e.stopPropagation(), (abierto = false));
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      marcada = Math.min(visibles.length - 1, Math.max(0, marcada + (e.key === "ArrowDown" ? 1 : -1)));
      lista?.children[marcada]?.scrollIntoView({ block: "nearest" });
    }
    if (e.key === "Enter" && visibles[marcada]) elegir(visibles[marcada]);
  }
  $effect(() => {
    q;
    marcada = 0;
  });
  $effect(() => {
    if (!abierto) return;
    const fuera = (e) => !raiz.contains(e.target) && (abierto = false);
    document.addEventListener("pointerdown", fuera, true);
    return () => document.removeEventListener("pointerdown", fuera, true);
  });
</script>

<div class="selector" bind:this={raiz}>
  <button type="button" class="disparador" class:abierto aria-haspopup="listbox" aria-expanded={abierto} onclick={() => (abierto ? (abierto = false) : abrir())}>
    <span class="txt">
      <span class="nombre" style:font-family={`"${valor}"`}>{valor}</span>
      {#if elegida?.detalle}<span class="detalle">{elegida.detalle}</span>{/if}
    </span>
    <span class="flecha"><ChevronDown size={15} strokeWidth={2} /></span>
  </button>

  {#if abierto}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="panel" class:arriba onkeydown={tecla}>
      <label class="buscar">
        <Search size={13} strokeWidth={2} />
        <input bind:this={buscador} bind:value={q} placeholder={t("search")} spellcheck="false" />
      </label>
      <div class="lista" role="listbox" bind:this={lista} style:max-height="{alto}px">
        {#each visibles as o, i (o.nombre)}
          <button type="button" role="option" aria-selected={o.nombre === valor} class="op" class:marcada={i === marcada} onpointermove={() => (marcada = i)} onclick={() => elegir(o)}>
            <span class="op-nombre" style:font-family={`"${o.nombre}"`}>{o.nombre}</span>
            <span class="op-detalle">{o.detalle}</span>
            <span class="op-check">{#if o.nombre === valor}<Check size={14} strokeWidth={2.4} />{/if}</span>
          </button>
        {:else}
          <span class="nada">{t("vacio.lista")}</span>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .selector { position: relative; flex: 1; min-width: 0; }
  .disparador {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 46px;
    padding: 6px 10px 6px 14px;
    border: 0;
    border-radius: 12px;
    background: var(--field);
    color: var(--ink);
    box-shadow: inset 0 0 0 1px var(--line2);
    text-align: left;
    transition: box-shadow 0.15s;
  }
  .disparador:hover, .disparador.abierto { box-shadow: inset 0 0 0 1px var(--ink3); }
  .txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .nombre { font-size: 17px; line-height: 1.2; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .detalle { font: 500 var(--fs-meta) var(--sans); color: var(--ink3); }
  .flecha { flex: none; display: grid; place-items: center; width: 26px; height: 26px; border-radius: 8px; color: var(--ink2); transition: transform 0.2s cubic-bezier(0.3, 1.4, 0.5, 1), background-color 0.15s; }
  .abierto .flecha { transform: rotate(180deg); background: var(--chip); }

  .panel {
    position: absolute;
    z-index: 5;
    left: 0;
    right: 0;
    top: calc(100% + 6px);
    padding: 6px;
    border-radius: 14px;
    background: var(--win);
    box-shadow: var(--flotante);
    animation: tf-up 0.18s ease-out;
  }
  .panel.arriba { top: auto; bottom: calc(100% + 6px); }
  .buscar { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; margin-bottom: 4px; border-radius: 9px; background: var(--chip); color: var(--ink3); }
  .buscar input { flex: 1; min-width: 0; border: 0; outline: 0; background: none; color: var(--ink); font: var(--fs-body) var(--sans); }
  .lista { max-height: 248px; overflow-y: auto; display: flex; flex-direction: column; gap: 1px; scrollbar-gutter: stable; }
  .op {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 18px;
    align-items: center;
    gap: 10px;
    min-height: 38px;
    padding: 4px 8px 4px 10px;
    border: 0;
    border-radius: 9px;
    background: transparent;
    color: var(--ink);
    text-align: left;
  }
  .op.marcada { background: var(--hov); }
  .op[aria-selected="true"] { background: var(--chip); }
  .op-nombre { font-size: 16px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .op-detalle { font: 500 var(--fs-meta) var(--sans); color: var(--ink3); white-space: nowrap; }
  .op-check { display: grid; place-items: center; color: var(--ink); }
  .nada { padding: 12px; font-size: var(--fs-small); color: var(--ink3); }
</style>
