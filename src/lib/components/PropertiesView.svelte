<script lang="ts">
  import { getServerProperties, saveServerProperties } from "../ipc";
  import type { ServerProfile, ServerProperties } from "../types";

  interface Props {
    server: ServerProfile;
  }

  let { server }: Props = $props();
  let serverProps = $state<ServerProperties | null>(null);
  let savedMsg = $state("");

  $effect(() => {
    void server.id;
    getServerProperties(server.id).then((p) => (serverProps = p));
  });

  async function handleSave(e: SubmitEvent) {
    e.preventDefault();
    if (!serverProps) return;
    await saveServerProperties(server.id, serverProps);
    savedMsg = "server.properties guardado. Reinicia el servidor si está encendido.";
    setTimeout(() => (savedMsg = ""), 3000);
  }
</script>

<section class="props-view">
  <header>
    <h1>Editor Visual de server.properties</h1>
    <p class="sub">Configura tu mundo y reglas sin tocar archivos de texto a mano.</p>
  </header>

  {#if savedMsg}
    <div class="toast surface-card">{savedMsg}</div>
  {/if}

  {#if serverProps}
    <form class="form surface-card" onsubmit={handleSave}>
      <div class="grid">
        <label>
          <span>MOTD (Descripción en la lista de servidores)</span>
          <input class="input-field" bind:value={serverProps.motd} />
        </label>

        <label>
          <span>Seed del mundo (opcional)</span>
          <input class="input-field mono" placeholder="Aleatoria" bind:value={serverProps.levelSeed} />
        </label>

        <label>
          <span>Dificultad</span>
          <select class="select-field" bind:value={serverProps.difficulty}>
            <option value="peaceful">Pacífico</option>
            <option value="easy">Fácil</option>
            <option value="normal">Normal</option>
            <option value="hard">Difícil</option>
          </select>
        </label>

        <label>
          <span>Modo de juego</span>
          <select class="select-field" bind:value={serverProps.gamemode}>
            <option value="survival">Survival</option>
            <option value="creative">Creativo</option>
            <option value="adventure">Aventura</option>
          </select>
        </label>

        <label>
          <span>Máximo de jugadores</span>
          <input class="input-field mono" type="number" min="1" max="500" bind:value={serverProps.maxPlayers} />
        </label>

        <label>
          <span>Puerto del servidor</span>
          <input class="input-field mono" type="number" min="1024" max="65535" bind:value={serverProps.serverPort} />
        </label>

        <label>
          <span>Distancia de renderizado (chunks)</span>
          <input class="input-field mono" type="number" min="4" max="32" bind:value={serverProps.viewDistance} />
        </label>

        <label>
          <span>Distancia de simulación (chunks)</span>
          <input class="input-field mono" type="number" min="4" max="32" bind:value={serverProps.simulationDistance} />
        </label>
      </div>

      <div class="toggles">
        <label class="chk">
          <input type="checkbox" bind:checked={serverProps.onlineMode} />
          <span><strong>Solo cuentas Premium (online-mode)</strong> — Desactívalo para entrar en modo Offline con amigos</span>
        </label>
        <label class="chk">
          <input type="checkbox" bind:checked={serverProps.pvp} />
          <span><strong>PvP activado</strong></span>
        </label>
        <label class="chk">
          <input type="checkbox" bind:checked={serverProps.whiteList} />
          <span><strong>Whitelist activada</strong></span>
        </label>
      </div>

      <div class="actions">
        <button type="submit" class="btn-primary">Guardar server.properties</button>
      </div>
    </form>
  {/if}
</section>

<style>
  .props-view {
    height: 100%;
    overflow-y: auto;
    padding: 22px 26px;
    display: flex;
    flex-direction: column;
    gap: 14px;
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
    color: hsl(152, 65%, 66%);
    font-size: 0.83rem;
  }

  .form {
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 0.8rem;
    color: var(--text-secondary);
  }

  .toggles {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .chk {
    flex-direction: row;
    align-items: center;
    gap: 10px;
    cursor: pointer;
    color: var(--text-primary);
  }

  .chk input {
    width: 17px;
    height: 17px;
    accent-color: var(--accent-emerald);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
