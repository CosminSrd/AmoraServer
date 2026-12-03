<script lang="ts">
  import { backupServerWorld, listBackups, openServerFolder, restoreBackup } from "../ipc";
  import type { BackupEntry, ServerProfile, ServerRuntimeStatus } from "../types";

  interface Props {
    server: ServerProfile;
    runtime: ServerRuntimeStatus;
    onSendCommand: (cmd: string) => void;
    onSaveServer: (profile: ServerProfile, setActive: boolean) => void;
  }

  let { server, runtime, onSendCommand, onSaveServer }: Props = $props();
  let backups = $state<BackupEntry[]>([]);
  let creating = $state(false);
  let restoring = $state<string | null>(null);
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

  async function handleRestore(fileName: string) {
    if (runtime.running) {
      msg = "Apaga el servidor antes de restaurar un backup.";
      return;
    }
    restoring = fileName;
    msg = "";
    try {
      await restoreBackup(server.id, fileName);
      msg = `Backup '${fileName}' restaurado correctamente en world/.`;
    } catch (err) {
      msg = err instanceof Error ? err.message : String(err);
    } finally {
      restoring = null;
    }
  }

  function updateAutoBackup(minutes: number, maxCopies: number) {
    onSaveServer(
      {
        ...server,
        autoBackupMinutes: minutes,
        maxBackups: maxCopies,
      },
      true,
    );
    msg =
      minutes === 0
        ? "Backups automáticos desactivados."
        : `Backup automático configurado cada ${minutes} min (máximo ${maxCopies} copias).`;
  }
</script>

<section class="bp-view">
  <header class="head">
    <div>
      <h1>Jugadores y Backups del Mundo</h1>
      <p class="sub">Copias automáticas con rotación, restauración en 1 clic y control de conectados.</p>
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
    <h2>Backups Automáticos Programados</h2>
    <div class="auto-row">
      <label class="cfg-field">
        <span>Frecuencia (mientras el servidor está encendido)</span>
        <select
          class="select-field"
          value={server.autoBackupMinutes ?? 0}
          onchange={(e) =>
            updateAutoBackup(
              Number((e.currentTarget as HTMLSelectElement).value),
              server.maxBackups ?? 5,
            )}
        >
          <option value={0}>Desactivado (solo manual)</option>
          <option value={30}>Cada 30 minutos</option>
          <option value={60}>Cada 1 hora</option>
          <option value={180}>Cada 3 horas</option>
          <option value={360}>Cada 6 horas</option>
        </select>
      </label>

      <label class="cfg-field">
        <span>Máximo de copias a conservar</span>
        <select
          class="select-field mono"
          value={server.maxBackups ?? 5}
          onchange={(e) =>
            updateAutoBackup(
              server.autoBackupMinutes ?? 0,
              Number((e.currentTarget as HTMLSelectElement).value),
            )}
        >
          <option value={3}>3 copias</option>
          <option value={5}>5 copias (Recomendado)</option>
          <option value={10}>10 copias</option>
          <option value={20}>20 copias</option>
        </select>
      </label>
    </div>
  </article>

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
            <div class="p-btns">
              <span class="badge mono">{b.sizeMb} MB</span>
              <button
                type="button"
                class="btn-secondary"
                disabled={runtime.running || restoring === b.fileName}
                title={runtime.running ? "Apaga el servidor para restaurar" : "Restaurar este mundo"}
                onclick={() => handleRestore(b.fileName)}
              >
                {restoring === b.fileName ? "Restaurando..." : "Restaurar"}
              </button>
            </div>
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

  .auto-row {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 12px;
  }

  .cfg-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.8rem;
    color: var(--text-secondary);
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
