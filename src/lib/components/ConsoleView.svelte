<script lang="ts">
  import type { ConsoleLogEvent } from "../types";

  interface Props {
    logs: ConsoleLogEvent[];
    running: boolean;
    onSendCommand: (cmd: string) => void;
    onClear: () => void;
  }

  let { logs, running, onSendCommand, onClear }: Props = $props();
  let input = $state("");

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!input.trim()) return;
    onSendCommand(input.trim());
    input = "";
  }
</script>

<section class="console-view">
  <header class="head">
    <div>
      <h1>Consola Interactiva del Servidor</h1>
      <p class="sub">Envía comandos en vivo directamente a la JVM (sin barra /).</p>
    </div>
    <div class="quick-btns">
      <button type="button" class="btn-secondary" disabled={!running} onclick={() => onSendCommand("save-all")}>
        Guardar mundo
      </button>
      <button type="button" class="btn-secondary" disabled={!running} onclick={() => onSendCommand("time set day")}>
        Hacer de día
      </button>
      <button type="button" class="btn-secondary" disabled={!running} onclick={() => onSendCommand("weather clear")}>
        Quitar lluvia
      </button>
      <button type="button" class="btn-secondary" onclick={onClear}>Limpiar</button>
    </div>
  </header>

  <div class="terminal surface-card mono">
    {#if logs.length === 0}
      <div class="empty">Inicia el servidor o playit.gg para ver la consola en vivo.</div>
    {:else}
      {#each logs as line, i (i)}
        <div class="line lvl-{line.level.toLowerCase()}">
          <span class="ts">{line.timestamp}</span>
          <span class="src">[{line.source}]</span>
          <span class="msg">{line.message}</span>
        </div>
      {/each}
    {/if}
  </div>

  <form class="cmd-bar" onsubmit={submit}>
    <input
      class="input-field mono"
      placeholder={running ? "Escribe un comando (ej: op CosminSrd, say Hola, list)..." : "Inicia el servidor para enviar comandos..."}
      disabled={!running}
      bind:value={input}
    />
    <button type="submit" class="btn-primary" disabled={!running}>Enviar</button>
  </form>
</section>

<style>
  .console-view {
    height: 100%;
    padding: 22px 26px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  h1 {
    font-size: 1.35rem;
    font-weight: 700;
  }

  .sub {
    font-size: 0.84rem;
    color: var(--text-secondary);
  }

  .quick-btns {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .terminal {
    flex: 1;
    min-height: 0;
    padding: 14px;
    background: hsl(215, 20%, 5%);
    overflow-y: auto;
    font-size: 0.78rem;
    display: flex;
    flex-direction: column;
    gap: 5px;
    user-select: text;
  }

  .empty {
    margin: auto;
    color: var(--text-muted);
    font-family: var(--font-sans);
  }

  .line {
    display: flex;
    gap: 8px;
    word-break: break-word;
  }

  .ts {
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .src {
    color: hsl(152, 50%, 60%);
    flex-shrink: 0;
  }

  .lvl-playit .src,
  .lvl-playit .msg {
    color: hsl(36, 92%, 66%);
  }

  .lvl-warn .msg,
  .lvl-error .msg {
    color: hsl(4, 82%, 72%);
  }

  .cmd-bar {
    display: flex;
    gap: 10px;
  }
</style>
