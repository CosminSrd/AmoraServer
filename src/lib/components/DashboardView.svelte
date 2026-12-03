<script lang="ts">
  import type {
    PlayitStatus,
    ServerCrashReport,
    ServerEngine,
    ServerProfile,
    ServerRuntimeStatus,
    SystemHostInfo,
  } from "../types";

  interface Props {
    servers: ServerProfile[];
    activeServer: ServerProfile;
    runtime: ServerRuntimeStatus;
    playit: PlayitStatus;
    hostInfo: SystemHostInfo | null;
    crashReport: ServerCrashReport | null;
    onSelectServer: (id: string) => void;
    onSaveServer: (profile: ServerProfile, setActive: boolean) => void;
    onStartServer: () => void;
    onStopServer: () => void;
    onTogglePlayit: () => void;
    onOpenFolder: () => void;
    onDismissCrash: () => void;
  }

  let {
    servers,
    activeServer,
    runtime,
    playit,
    hostInfo,
    crashReport,
    onSelectServer,
    onSaveServer,
    onStartServer,
    onStopServer,
    onTogglePlayit,
    onOpenFolder,
    onDismissCrash,
  }: Props = $props();

  let showCreate = $state(false);
  let draftName = $state("");
  let draftVersion = $state("1.21.4");
  let draftEngine = $state<ServerEngine>("paper");
  let draftRam = $state(4096);
  let copiedIp = $state(false);

  const mcVersions = ["1.21.4", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.18.2", "1.16.5", "1.12.2", "1.8.9"];

  function formatUptime(secs: number): string {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = secs % 60;
    return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }

  async function copyAddress(addr: string) {
    await navigator.clipboard.writeText(addr);
    copiedIp = true;
    setTimeout(() => (copiedIp = false), 1800);
  }

  function toggleAutoRestart() {
    onSaveServer({ ...activeServer, autoRestart: !activeServer.autoRestart }, true);
  }

  function handleCreate(e: SubmitEvent) {
    e.preventDefault();
    const id = `srv-${Date.now().toString(36)}`;
    onSaveServer(
      {
        id,
        name: draftName.trim() || `${draftEngine.toUpperCase()} ${draftVersion}`,
        mcVersion: draftVersion,
        engine: draftEngine,
        ramMb: draftRam,
        jvmPreset: draftEngine === "fabric" ? "zgc" : "aikar_g1gc",
        port: 25565,
        autoStartPlayit: true,
        autoRestart: true,
        autoBackupMinutes: 0,
        maxBackups: 5,
        installedAddons: [],
      },
      true,
    );
    draftName = "";
    showCreate = false;
  }
</script>

<section class="dash">
  <header class="top-bar surface-card">
    <div>
      <div class="badges-row">
        <span class="badge badge-amber">{activeServer.engine.toUpperCase()}</span>
        <span class="badge mono">MC {activeServer.mcVersion}</span>
        <span class="badge mono">{(activeServer.ramMb / 1024).toFixed(1)} GB RAM</span>
        <button
          type="button"
          class="badge auto-badge"
          class:on={activeServer.autoRestart}
          onclick={toggleAutoRestart}
          title="Reiniciar automáticamente hasta 3 veces si el servidor crashea"
        >
          Auto-Restart: {activeServer.autoRestart ? "ON" : "OFF"}
        </button>
      </div>
      <h1>{activeServer.name}</h1>
    </div>

    <div class="actions">
      <button type="button" class="btn-secondary" onclick={onOpenFolder}>
        Abrir carpeta
      </button>
      {#if runtime.running}
        <button type="button" class="btn-danger" onclick={onStopServer}>
          ■ Detener Servidor
        </button>
      {:else}
        <button type="button" class="btn-primary" onclick={onStartServer}>
          ▶ Iniciar Servidor
        </button>
      {/if}
    </div>
  </header>

  {#if crashReport}
    <article class="crash-card surface-card">
      <div class="crash-top">
        <strong>🩺 {crashReport.title}</strong>
        <button type="button" class="btn-secondary" onclick={onDismissCrash}>Cerrar</button>
      </div>
      <p class="m-sub">{crashReport.summary}</p>
      <p class="crash-fix"><strong>Solución:</strong> {crashReport.suggestion}</p>
      {#if crashReport.suspectLine}
        <code class="crash-line mono">{crashReport.suspectLine}</code>
      {/if}
    </article>
  {/if}

  <!-- Live Metrics -->
  <div class="metrics-grid">
    <article class="metric surface-card">
      <span class="m-label">Estado</span>
      <strong class="m-value" class:emerald={runtime.phase === "online"}>
        {runtime.phase === "online"
          ? "ONLINE"
          : runtime.phase === "downloading"
            ? "DESCARGANDO"
            : runtime.phase === "starting"
              ? "ARRANCANDO"
              : runtime.phase === "stopping"
                ? "GUARDANDO..."
                : "DETENIDO"}
      </strong>
      <span class="m-sub mono">Uptime: {formatUptime(runtime.uptimeSecs)}</span>
    </article>

    <article class="metric surface-card">
      <span class="m-label">RAM del Servidor</span>
      <strong class="m-value mono">{runtime.ramUsedMb} MB</strong>
      <span class="m-sub mono">Límite: {activeServer.ramMb} MB (PC: {hostInfo ? (hostInfo.totalRamMb / 1024).toFixed(0) : 16} GB)</span>
    </article>

    <article class="metric surface-card">
      <span class="m-label">Uso de CPU</span>
      <strong class="m-value mono">{runtime.cpuPercent.toFixed(1)}%</strong>
      <span class="m-sub mono">{hostInfo?.cpuCores ?? 8} núcleos · {activeServer.jvmPreset}</span>
    </article>

    <article class="metric surface-card">
      <span class="m-label">Jugadores Conectados</span>
      <strong class="m-value mono">{runtime.onlinePlayers.length}</strong>
      <span class="m-sub">Puerto local :{activeServer.port}</span>
    </article>
  </div>

  <!-- playit.gg Tunnel Card -->
  <article class="playit-card surface-card">
    <div class="playit-head">
      <div>
        <div class="badges-row">
          <span class="badge badge-amber">playit.gg Integrado</span>
          <span class="badge">{playit.running ? "Túnel encendido" : "Sin abrir puertos del router"}</span>
        </div>
        <h2>Acceso Público para Amigos</h2>
        <p class="hint">{playit.statusMessage}</p>
      </div>
      <button
        type="button"
        class={playit.running ? "btn-danger" : "btn-amber"}
        onclick={onTogglePlayit}
      >
        {playit.running ? "Apagar playit.gg" : "Encender túnel playit.gg"}
      </button>
    </div>

    {#if playit.claimUrl}
      <div class="claim-box">
        <span>Vincula este equipo gratis en playit.gg (solo la primera vez):</span>
        <a href={playit.claimUrl} target="_blank" rel="noreferrer" class="claim-link mono">
          {playit.claimUrl}
        </a>
      </div>
    {/if}

    {#if playit.tunnelAddress}
      <div class="ip-box">
        <div>
          <span class="m-label">IP Pública lista para compartir en Minecraft:</span>
          <strong class="ip-text mono">{playit.tunnelAddress}</strong>
        </div>
        <button
          type="button"
          class="btn-primary"
          onclick={() => playit.tunnelAddress && copyAddress(playit.tunnelAddress)}
        >
          {copiedIp ? "✓ IP Copiada" : "Copiar IP"}
        </button>
      </div>
    {/if}
  </article>

  <!-- Servers List & Creator -->
  <div class="servers-block">
    <div class="sec-head">
      <h2>Tus Servidores</h2>
      <button type="button" class="btn-secondary" onclick={() => (showCreate = !showCreate)}>
        {showCreate ? "Cancelar" : "+ Nuevo Servidor"}
      </button>
    </div>

    {#if showCreate}
      <form class="creator surface-card" onsubmit={handleCreate}>
        <div class="creator-grid">
          <input class="input-field" placeholder="Nombre del servidor" bind:value={draftName} />
          <select class="select-field mono" bind:value={draftVersion}>
            {#each mcVersions as v (v)}
              <option value={v}>{v}</option>
            {/each}
          </select>
          <select class="select-field" bind:value={draftEngine}>
            <option value="paper">Paper (Plugins · Máximo rendimiento)</option>
            <option value="purpur">Purpur (Plugins + Extras)</option>
            <option value="fabric">Fabric (Mods ligeros)</option>
            <option value="neoforge">NeoForge (Modpacks modernos)</option>
            <option value="forge">Forge (Modpacks clásicos)</option>
            <option value="vanilla">Vanilla Oficial</option>
          </select>
          <select class="select-field mono" bind:value={draftRam}>
            <option value={2048}>2 GB RAM</option>
            <option value={4096}>4 GB RAM (Recomendado)</option>
            <option value={6144}>6 GB RAM</option>
            <option value={8192}>8 GB RAM</option>
          </select>
        </div>
        <button type="submit" class="btn-primary">Crear Servidor</button>
      </form>
    {/if}

    <div class="server-grid">
      {#each servers as srv (srv.id)}
        <button
          type="button"
          class="srv-card surface-card"
          class:active={srv.id === activeServer.id}
          onclick={() => onSelectServer(srv.id)}
        >
          <div class="srv-top">
            <span class="mono srv-ver">{srv.mcVersion}</span>
            <span class="badge">{srv.engine}</span>
          </div>
          <strong>{srv.name}</strong>
          <span class="m-sub mono">{(srv.ramMb / 1024).toFixed(1)} GB · :{srv.port}</span>
        </button>
      {/each}
    </div>
  </div>
</section>

<style>
  .dash {
    height: 100%;
    overflow-y: auto;
    padding: 22px 26px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .auto-badge {
    cursor: pointer;
    border: 1px solid var(--border-subtle);
  }

  .auto-badge.on {
    background: var(--accent-emerald-soft);
    color: hsl(152, 68%, 64%);
    border-color: hsla(152, 68%, 45%, 0.35);
  }

  .crash-card {
    padding: 16px 18px;
    border-left: 3px solid #ef4444;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .crash-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }

  .crash-fix {
    font-size: 0.84rem;
    color: var(--text-primary);
  }

  .crash-line {
    font-size: 0.76rem;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--bg-canvas);
    color: #fca5a5;
    word-break: break-all;
  }

  .top-bar {
    padding: 18px 22px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }

  .badges-row {
    display: flex;
    gap: 8px;
    margin-bottom: 6px;
    flex-wrap: wrap;
  }

  h1 {
    font-size: 1.4rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  h2 {
    font-size: 1rem;
    font-weight: 700;
  }

  .actions {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  .metrics-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
  }

  .metric {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .m-label {
    font-size: 0.74rem;
    color: var(--text-muted);
    font-weight: 600;
  }

  .m-value {
    font-size: 1.25rem;
    font-weight: 700;
  }

  .m-value.emerald {
    color: hsl(152, 65%, 60%);
  }

  .m-sub {
    font-size: 0.74rem;
    color: var(--text-secondary);
  }

  .playit-card {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    border-color: hsla(36, 92%, 56%, 0.25);
  }

  .playit-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }

  .hint {
    font-size: 0.83rem;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .claim-box,
  .ip-box {
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-strong);
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .claim-link {
    color: var(--accent-amber);
    font-size: 0.82rem;
    word-break: break-all;
  }

  .ip-text {
    display: block;
    font-size: 1.05rem;
    color: hsl(152, 65%, 64%);
  }

  .servers-block {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sec-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .creator {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    align-items: flex-end;
  }

  .creator-grid {
    width: 100%;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .server-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .srv-card {
    padding: 14px 16px;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .srv-card.active {
    background: var(--bg-elevated);
    border-color: hsla(152, 58%, 46%, 0.5);
  }

  .srv-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .srv-ver {
    font-size: 0.82rem;
    color: var(--accent-amber);
    font-weight: 600;
  }
</style>
