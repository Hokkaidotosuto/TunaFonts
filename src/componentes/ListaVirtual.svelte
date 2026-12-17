<script>
  import { untrack } from "svelte";

  // Lista (o cuadrícula) virtualizada: solo existen en la página las filas que
  // se ven, más unas pocas de margen. Con 500 familias o 1.900 de Google Fonts
  // va igual de fluida.
  //
  // alto: px de cada fila. minAncho: si se da, cuadrícula con columnas de al menos ese ancho.
  let {
    items,
    alto,
    clave,
    fila,
    minAncho = 0,
    gap = 0,
    padX = 0,
    padTop = 0,
    padBottom = 90,
    alVer = null,
    posicion = null,
    alPosicion = null,
  } = $props();

  let caja = $state(null);
  let ancho = $state(0);
  let altoVista = $state(0);
  let scroll = $state(0);

  // Instantánea inicial a restaurar una sola vez al montar.
  const inicial = untrack(() => (posicion ? { ...posicion } : null));
  let pendiente = $state(inicial !== null);
  let restaurando = false;
  let rafRestaurar = 0;

  const cols = $derived(minAncho ? Math.max(1, Math.floor((ancho - padX * 2 + gap) / (minAncho + gap))) : 1);
  const paso = $derived(alto + gap);
  const filas = $derived(Math.ceil(items.length / cols));
  const altoTotal = $derived(padTop + Math.max(0, filas * paso - gap) + padBottom);
  const maxScroll = $derived(Math.max(0, altoTotal - altoVista));
  const desde = $derived(Math.max(0, Math.floor((scroll - padTop) / paso) - 3));
  const hasta = $derived(Math.min(filas, Math.ceil((scroll + altoVista - padTop) / paso) + 3));
  const visibles = $derived(items.slice(desde * cols, hasta * cols));

  function capturar(top) {
    const scrollTop = Math.max(0, Number.isFinite(top) ? top : 0);
    const p = paso;
    if (!items.length || p <= 0 || cols <= 0) {
      return { top: scrollTop, clave: null, offset: 0, paso: p };
    }
    const rel = scrollTop - padTop;
    const filaRaw = rel <= 0 ? 0 : Math.floor(rel / p);
    if (filaRaw >= filas) {
      return { top: scrollTop, clave: null, offset: 0, paso: p };
    }
    const item = items[filaRaw * cols];
    const c = item !== undefined ? clave(item) : null;
    return {
      top: scrollTop,
      clave: c != null ? String(c) : null,
      offset: rel <= 0 ? 0 : rel - filaRaw * p,
      paso: p,
    };
  }

  function calcularObjetivo(snap) {
    const claveObj = snap.clave != null ? String(snap.clave) : null;
    let objetivo = null;

    if (claveObj !== null && paso > 0 && cols > 0) {
      const idx = items.findIndex((it) => {
        const c = clave(it);
        return c != null && String(c) === claveObj;
      });
      if (idx >= 0) {
        const filaIdx = Math.floor(idx / cols);
        let off = Number.isFinite(snap.offset) ? Math.max(0, snap.offset) : 0;
        if (Number.isFinite(snap.paso) && snap.paso > 0 && snap.paso !== paso) {
          off = (off / snap.paso) * paso;
        }
        if (off >= paso) off = Math.max(0, paso - 1);

        if (filaIdx === 0 && off === 0 && Number.isFinite(snap.top) && snap.top >= 0 && snap.top < padTop) {
          objetivo = snap.top;
        } else {
          objetivo = padTop + filaIdx * paso + off;
        }
      }
    }

    if (objetivo === null) {
      objetivo = Number.isFinite(snap.top) ? snap.top : 0;
    }

    return Math.min(maxScroll, Math.max(0, objetivo));
  }

  // Restaura la posición guardada una sola vez cuando el contenedor y los datos están listos.
  $effect(() => {
    if (!pendiente) return;
    const el = caja;
    const w = ancho;
    const h = altoVista;
    const n = items.length;
    const c = cols;
    const p = paso;
    if (!el) return;
    if (w <= 0 || h <= 0) {
      if (w <= 0 && el.clientWidth > 0) ancho = el.clientWidth;
      if (h <= 0 && el.clientHeight > 0) altoVista = el.clientHeight;
      return;
    }
    if (n === 0 || c <= 0 || p <= 0) return;

    untrack(() => {
      const objetivo = calcularObjetivo(inicial);
      restaurando = true;
      el.scrollTop = objetivo;
      const finalTop = el.scrollTop;
      scroll = finalTop;
      pendiente = false;
      if (rafRestaurar) cancelAnimationFrame(rafRestaurar);
      rafRestaurar = requestAnimationFrame(() => {
        restaurando = false;
        rafRestaurar = 0;
      });
      if (alPosicion) alPosicion(capturar(finalTop));
    });
  });

  $effect(() => () => {
    if (rafRestaurar) cancelAnimationFrame(rafRestaurar);
  });

  function alScroll(e) {
    if (pendiente) return;
    const top = e.currentTarget.scrollTop;
    if (restaurando) {
      if (Math.abs(top - scroll) <= 1) {
        restaurando = false;
        return;
      }
      restaurando = false;
    }
    scroll = top;
    if (alPosicion) alPosicion(capturar(top));
  }

  // Para quien quiera saber qué se ve (Descubrir pide las vistas previas así).
  $effect(() => {
    if (pendiente) return;
    alVer?.(items.slice(Math.max(0, desde + 3) * cols, Math.max(0, hasta - 3) * cols));
  });
</script>

<div class="caja" bind:this={caja} bind:clientWidth={ancho} bind:clientHeight={altoVista} onscroll={alScroll}>
  <div class="todo" style:height="{altoTotal}px">
    <div
      class="vista"
      style:top="{padTop + desde * paso}px"
      style:left="{padX}px"
      style:right="{padX}px"
      style:grid-template-columns="repeat({cols}, minmax(0, 1fr))"
      style:grid-auto-rows="{alto}px"
      style:gap="{gap}px"
    >
      {#each visibles as it (clave(it))}
        {@render fila(it)}
      {/each}
    </div>
  </div>
</div>

<style>
  .caja { flex: 1 1 auto; min-height: 0; overflow-y: auto; overflow-x: hidden; }
  .todo { position: relative; }
  .vista { position: absolute; display: grid; }
</style>
