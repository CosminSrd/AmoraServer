<script lang="ts">
  import type { NavTab, PlayitStatus, ServerRuntimeStatus, SystemHostInfo } from "../types";

  interface Props {
    activeTab: NavTab;
    runtime: ServerRuntimeStatus;
    playit: PlayitStatus;
    hostInfo: SystemHostInfo | null;
    onSelectTab: (tab: NavTab) => void;
  }

  let { activeTab, runtime, playit, hostInfo, onSelectTab }: Props = $props();

  const items: Array<{ id: NavTab; label: string }> = [
    { id: "dashboard", label: "Panel" },
    { id: "console", label: "Consola" },
    { id: "addons", label: "Plugins / Mods" },
    { id: "properties", label: "server.properties" },
    { id: "backups", label: "Backups y Jugadores" },
  ];
</script>

<aside class="rail">
  <div class="brand">
    <img src="/assets/amora-server-logo.webp" alt="AmoraServer" class="logo" />
    <div>
      <div class="brand-title">AmoraServer</div>
      <div class="brand-sub mono">v0.1.0 · Rust</div>
    </div>
  </div>

  <nav class="nav">
    {#each items as item (item.id)}
      <button
        type="button"
        class="nav-btn"
        class:active={activeTab === item.id}
        onclick={() => onSelectTab(item.id)}
      >
        <span>{item.label}</span>
        {#if item.id === "backups" && runtime.onlinePlayers.length > 0}
          <span class="pill mono">{runtime.onlinePlayers.length}</span>
        {/if}
      </button>
    {/each}
  </nav>

  <div class="footer">
    <div class="status-box">
      <div class="st-row">
        <span class="dot" class:online={runtime.phase === "online"} class:starting={runtime.running && runtime.phase !== "online"}></span>
        <span>
          {runtime.phase === "online"
            ? "Servidor Online"
            : runtime.running
              ? "Iniciando..."
              : "Servidor Apagado"}
        </span>
      </div>
      <div class="st-row">
        <span class="dot" class:amber={playit.running}></span>
        <span>{playit.running ? "playit.gg Activo" : "playit.gg Inactivo"}</span>
      </div>
      {#if hostInfo}
        <div class="st-meta mono">Panel: {hostInfo.appRamMb} MB RAM</div>
      {/if}
    </div>
  </div>
</aside>

<style>
  .rail {
    width: 232px;
    flex-shrink: 0;
    height: 100%;
    background: var(--bg-rail);
    border-right: 1px solid var(--border-subtle);
    padding: 18px 14px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 2px 6px;
  }

  .logo {
    width: 38px;
    height: 38px;
    border-radius: 9px;
    border: 1px solid var(--border-strong);
  }

  .brand-title {
    font-weight: 700;
    font-size: 1rem;
    letter-spacing: -0.02em;
  }

  .brand-sub {
    font-size: 0.72rem;
    color: var(--text-muted);
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .nav-btn {
    height: 40px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--text-secondary);
    font-weight: 500;
    font-size: 0.88rem;
  }

  .nav-btn:hover {
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .nav-btn.active {
    background: var(--bg-elevated);
    color: var(--text-primary);
    font-weight: 600;
    border: 1px solid var(--border-subtle);
  }

  .pill {
    font-size: 0.72rem;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--accent-emerald-soft);
    color: hsl(152, 65%, 64%);
  }

  .footer {
    margin-top: auto;
  }

  .status-box {
    padding: 12px;
    border-radius: var(--radius-md);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 7px;
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .st-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-muted);
  }

  .dot.online {
    background: var(--accent-emerald);
  }

  .dot.starting,
  .dot.amber {
    background: var(--accent-amber);
  }

  .st-meta {
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
    font-size: 0.72rem;
    color: var(--text-muted);
  }
</style>
