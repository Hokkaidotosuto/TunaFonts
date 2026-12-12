<script>
  // Una sola vez, cuando ya llevas dos semanas usando la app: si te está siendo
  // útil, un café ayuda. No vuelve a salir, lo cierres o no (está también en
  // «acerca de»). Abajo en la barra lateral, como el aviso de versión nueva.
  // El botón es el de Ko-fi (oscuro y con su taza), igual que en «acerca de».
  import tazaKofi from "../assets/kofi.svg?inline";
  import { ajustes } from "../lib/ajustes.svelte.js";
  import { nueva } from "../lib/actualizador.svelte.js";
  import { t } from "../lib/i18n.svelte.js";

  const ESPERA = 14 * 24 * 60 * 60 * 1000;
  const enTauri = "__TAURI_INTERNALS__" in window;

  if (!ajustes.primerUso) ajustes.primerUso = Date.now();
  // Se decide al abrir: si toca, se enseña esta vez y queda apuntado.
  let toca = $state(!ajustes.apoyoVisto && Date.now() - ajustes.primerUso > ESPERA);
  if (toca) ajustes.apoyoVisto = true;
  // Si hay versión nueva, primero ese aviso; dos a la vez sobra.
  const ver = $derived(toca && !(nueva.estado === "available" && !nueva.cerrado));

  function cafe() {
    if (enTauri) import("@tauri-apps/api/core").then(({ invoke }) => invoke("abrir_web", { cual: "kofi" }).catch(() => {}));
    toca = false;
  }
  // Para quien no puede pagar un café: una estrella en GitHub también ayuda a que lo encuentre más gente.
  function estrella() {
    if (enTauri) import("@tauri-apps/api/core").then(({ invoke }) => invoke("abrir_web", { cual: "repo" }).catch(() => {}));
    toca = false;
  }
</script>

{#if ver}
  <div class="apoyo" role="status">
    <div class="txt">
      <b>{t("apoyo.titulo")}</b>
      <span>{t("apoyo.texto")}</span>
      <button type="button" class="estrella" onclick={estrella}>{t("apoyo.estrella")}</button>
    </div>
    <div class="botones">
      <button type="button" class="no" onclick={() => (toca = false)}>{t("act.ahoraNo")}</button>
      <button type="button" class="kofi" onclick={cafe}>
        <img src={tazaKofi} width="17" height="14" alt="" draggable="false" />
        {t("apoyo.boton")}
      </button>
    </div>
  </div>
{/if}

<style>
  .apoyo {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    padding: 10px;
    border-radius: 10px;
    background: var(--win);
    box-shadow: 0 0 0 1px var(--line2);
    animation: tf-up 0.25s ease-out;
  }
  .txt { display: flex; flex-direction: column; gap: 2px; font-size: var(--fs-small); line-height: 1.35; }
  .txt b { font-weight: 600; }
  .txt span { color: var(--ink2); }
  .estrella { align-self: flex-start; height: auto; padding: 2px 0 0; background: none; color: var(--ink2); font-weight: 500; text-decoration: underline; text-underline-offset: 2px; text-decoration-color: var(--line2); white-space: normal; text-align: left; }
  .estrella:hover { color: var(--ink); text-decoration-color: currentColor; }
  .botones { grid-column: 1 / -1; display: flex; justify-content: flex-end; gap: 4px; }
  button { white-space: nowrap; height: 26px; padding: 0 10px; border-radius: 999px; border: 0; font: 600 var(--fs-small) var(--sans); transition: background-color 0.15s, color 0.15s, opacity 0.15s; }
  .no { background: transparent; color: var(--ink2); }
  .no:hover { background: var(--hov); color: var(--ink); }
  /* El botón de Ko-fi: oscuro con su taza (claro en el tema oscuro), como en «acerca de». */
  .kofi { display: flex; align-items: center; gap: 6px; padding: 0 12px 0 8px; background: #202020; color: #fff; }
  .kofi img { display: block; }
  .kofi:hover { opacity: 0.88; }
  :global([data-theme="dark"]) .kofi { background: #f2eee6; color: #202020; }
</style>
