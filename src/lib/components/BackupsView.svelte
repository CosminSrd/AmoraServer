<script lang="ts">
  import { backupServerWorld, listBackups, openServerFolder } from "../ipc";
  import type { BackupEntry, ServerProfile, ServerRuntimeStatus } from "../types";

  interface Props {
    server: ServerProfile;
    runtime: ServerRuntimeStatus;
    onSendCommand: (cmd: string) => void;
  }

  let { server, runtime, onSendCommand }: Props = $props();
  let backups = $state<BackupEntry[]>([]);
  let creating = $state(false);
  let msg = $state("");

  async function loadBackups() {
    backups = await listBackups(server.id);
  }

  $effect(() => {
    void server.id;
    loadBackups();
  });

  async function handleBackup() {
    creating = true;
    msg = "";
    try {
      const res = await backupServerWorld(server.id);
      msg = `Backup creado: ${res.fileName} (${res.sizeMb} MB)`;
      await loadBackups();
    } catch (err) {
      msg = err instanceof Error ? err.message : String(err);
    } finally {
      creating = false;
    }
  }
</script>

<section class="bp-view">
  <header class="head">
    <div>
      <h1>Jugadores y Backups del Mundo</h1>
      <p class="sub">Administra conectados en vivo y guarda copias de seguridad en `.zip`.</p>
    </div>
    <div class="head-btns">
      <button type="button" class="btn-secondary" onclick={() => openServerFolder(server.id, "backups")}>
        Abrir carpeta backups/
      </button>
      <button type="button" class="btn-primary" disabled={creating} onclick={handleBackup}>
        {creating ? "Comprimiendo..." : "+ Crear Backup .zip"}
      </button>
    </div>
  </header>

  {#if msg}
    <div class="toast surface-card">{msg}</div>
  {/if}

  <article class="panel surface-card">
    <h2>Jugadores Conectados ({runtime.onlinePlayers.length})</h2>
    {#if runtime.onlinePlayers.length === 0}
      <p class="empty">No hay jugadores conectados en este momento.</p>
    {:else}
      <div class="list">
        {#each runtime.onlinePlayers as player (player)}
          <div class="row">
            <div class="player-info">
              <img src="https://mc-heads.net/avatar/{encodeURIComponent(player)}/32" alt={player} class="skin" />
              <strong>{player}</strong>
            </div>
            <div class="p-btns">
              <button type="button" class="btn-secondary" onclick={() => onSendCommand(`op ${player}`)}>OP</button>
              <button type="button" class="btn-secondary" onclick={() => onSendCommand(`kick ${player}`)}>Kick</button>
              <button type="button" class="btn-danger" onclick={() => onSendCommand(`ban ${player}`)}>Ban</button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </article>

  <article class="panel surface-card">
    <h2>Historial de Backups ({backups.length})</h2>
    {#if backups.length === 0}
      <p class="empty">Todavía no has creado ningún backup para este servidor.</p>
    {:else}
      <div class="list">
        {#each backups as b (b.fileName)}
          <div class="row">
            <div>
              <strong class="mono">{b.fileName}</strong>
              <span class="sub"> · {b.createdAt}</span>
            </div>
            <span class="badge mono">{b.sizeMb} MB</span>
          </div>
        {/each}
      </div>
    {/if}
  </article>
</section>

<style>
  .bp-view {
    height: 100%;
    overflow-y: auto;
    padding: 22px 26px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .head-btns {
    display: flex;
    gap: 10px;
  }

  h1 {
    font-size: 1.35rem;
    font-weight: 700;
  }

  h2 {
    font-size: 0.96rem;
    font-weight: 700;
    margin-bottom: 10px;
  }

  .sub,
  .empty {
    font-size: 0.84rem;
    color: var(--text-secondary);
  }

  .toast {
    padding: 10px 14px;
    background: var(--accent-emerald-soft);
    color: hsl(152, 65%, 66%);
    font-size: 0.83rem;
  }

  .panel {
    padding: 18px 20px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
  }

  .player-info {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .skin {
    width: 28px;
    height: 28px;
    border-radius: 5px;
    image-rendering: pixelated;
  }

  .p-btns {
    display: flex;
    gap: 6px;
  }
</style>
