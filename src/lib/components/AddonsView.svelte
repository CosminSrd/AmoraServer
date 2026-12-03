<script lang="ts">
  import { installAddon, openServerFolder, searchAddons } from "../ipc";
  import type { ModrinthAddon, ServerProfile } from "../types";

  interface Props {
    server: ServerProfile;
  }

  let { server }: Props = $props();
  let query = $state("");
  let addons = $state<ModrinthAddon[]>([]);
  let loading = $state(false);
  let installing = $state<string | null>(null);
  let statusMsg = $state("");

  async function doSearch() {
    loading = true;
    try {
      addons = await searchAddons(query, server.mcVersion, server.engine);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void server.mcVersion;
    void server.engine;
    doSearch();
  });

  async function handleInstall(addon: ModrinthAddon) {
    installing = addon.slug;
    statusMsg = "";
    try {
      const file = await installAddon(server.id, addon.slug);
      statusMsg = `Instalado ${file} correctamente. Reinicia el servidor para aplicarlo.`;
    } catch (err) {
      statusMsg = err instanceof Error ? err.message : String(err);
    } finally {
      installing = null;
    }
  }
</script>

<section class="addons-view">
  <header class="head">
    <div>
      <h1>{server.engine === "fabric" ? "Mods del Servidor" : "Plugins del Servidor"}</h1>
      <p class="sub">
        Modrinth API v2 filtrado para <strong>{server.engine.toUpperCase()} {server.mcVersion}</strong>.
      </p>
    </div>
    <button
      type="button"
      class="btn-secondary"
      onclick={() => openServerFolder(server.id, server.engine === "fabric" ? "mods" : "plugins")}
    >
      Abrir carpeta {server.engine === "fabric" ? "mods/" : "plugins/"}
    </button>
  </header>

  {#if statusMsg}
    <div class="toast surface-card">{statusMsg}</div>
  {/if}

  <form
    class="search"
    onsubmit={(e) => {
      e.preventDefault();
      doSearch();
    }}
  >
    <input
      class="input-field"
      placeholder={server.engine === "fabric"
        ? "Buscar mods de servidor (ej. Lithium, FerriteCore, Simple Voice Chat)..."
        : "Buscar plugins (ej. EssentialsX, LuckPerms, Chunky, ViaVersion)..."}
      bind:value={query}
    />
    <button type="submit" class="btn-secondary" disabled={loading}>
      {loading ? "Buscando..." : "Buscar"}
    </button>
  </form>

  <div class="list">
    {#each addons as item (item.projectId)}
      <article class="row surface-card">
        <div class="meta">
          <strong>{item.title}</strong>
          <span class="author">por {item.author}</span>
          <p class="desc">{item.description}</p>
        </div>
        <button
          type="button"
          class="btn-primary btn-inst"
          disabled={installing === item.slug || server.engine === "vanilla"}
          onclick={() => handleInstall(item)}
        >
          {installing === item.slug ? "Bajando..." : "Instalar"}
        </button>
      </article>
    {/each}
  </div>
</section>

<style>
  .addons-view {
    height: 100%;
    overflow-y: auto;
    padding: 22px 26px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  h1 {
    font-size: 1.35rem;
    font-weight: 700;
  }

  .sub {
    font-size: 0.84rem;
    color: var(--text-secondary);
  }

  .toast {
    padding: 10px 14px;
    background: var(--accent-emerald-soft);
    border-color: hsla(152, 58%, 46%, 0.35);
    color: hsl(152, 65%, 66%);
    font-size: 0.83rem;
  }

  .search {
    display: flex;
    gap: 10px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 16px;
  }

  .row {
    padding: 13px 16px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 14px;
  }

  .meta {
    min-width: 0;
  }

  .author {
    font-size: 0.76rem;
    color: var(--text-muted);
    margin-left: 6px;
  }

  .desc {
    font-size: 0.82rem;
    color: var(--text-secondary);
    margin-top: 3px;
  }

  .btn-inst {
    height: 34px;
    padding: 0 14px;
    font-size: 0.82rem;
    flex-shrink: 0;
  }
</style>
