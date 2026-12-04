<script lang="ts">
  import {
    fetchServerIcon,
    getAccessLists,
    importMrpackServer,
    listServerConfigs,
    optimizeServerTps,
    readServerConfig,
    saveServerConfig,
    sendServerCommand,
    testDiscordWebhook,
    updateAccessList,
    uploadServerIcon,
  } from "../ipc";
  import type {
    ConfigFileEntry,
    PersistedServersState,
    PlayerAccessLists,
    ServerProfile,
    ServerRuntimeStatus,
  } from "../types";

  interface Props {
    server: ServerProfile;
    runtime: ServerRuntimeStatus;
    onSaveServer: (profile: ServerProfile, setActive: boolean) => void;
    onStateReplaced: (next: PersistedServersState) => void;
  }

  let { server, runtime, onSaveServer, onStateReplaced }: Props = $props();

  let adminTab = $state<"live" | "access" | "branding" | "auto" | "configs">("live");
  let access = $state<PlayerAccessLists>({ whitelist: [], ops: [], banned: [] });
  let iconDataUrl = $state<string | null>(null);

  let broadcastMsg = $state("");
  let targetPlayer = $state("");
  let giveItem = $state("minecraft:diamond 16");
  let newWhitelistName = $state("");
  let newOpName = $state("");
  let newBanName = $state("");
  let newBanReason = $state("");

  // Automation & Discord state
  let webhookDraft = $state("");
  let announceTextDraft = $state("");
  let announceMinsDraft = $state(0);
  let restartHoursDraft = $state(0);

  // YAML Config Editor state
  let configFiles = $state<ConfigFileEntry[]>([]);
  let selectedConfig = $state("bukkit.yml");
  let configContent = $state("");

  let busy = $state(false);
  let toast = $state("");
  let errorMsg = $state("");

  const isThisOnline = $derived(
    runtime.running && runtime.activeServerId === server.id,
  );

  $effect(() => {
    void server.id;
    webhookDraft = server.discordWebhookUrl ?? "";
    announceTextDraft = server.scheduledAnnounceText ?? "";
    announceMinsDraft = server.scheduledAnnounceMinutes ?? 0;
    restartHoursDraft = server.scheduledRestartHours ?? 0;
    getAccessLists(server.id).then((res) => (access = res)).catch(() => {});
    fetchServerIcon(server.id).then((ic) => (iconDataUrl = ic)).catch(() => {});
    listServerConfigs(server.id)
      .then((list) => {
        configFiles = list;
        const firstExisting = list.find((c) => c.exists)?.path ?? list[0]?.path ?? "bukkit.yml";
        selectedConfig = firstExisting;
        return readServerConfig(server.id, firstExisting);
      })
      .then((txt) => (configContent = txt))
      .catch(() => {});
  });

  function showToast(msg: string) {
    toast = msg;
    errorMsg = "";
    setTimeout(() => (toast = ""), 3200);
  }

  async function runCmd(cmd: string, label?: string) {
    if (!isThisOnline) {
      errorMsg = "Enciende el servidor primero para ejecutar comandos en vivo.";
      return;
    }
    try {
      await sendServerCommand(cmd);
      showToast(label ?? `Comando enviado: /${cmd}`);
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function handleBroadcast(e: SubmitEvent) {
    e.preventDefault();
    if (!broadcastMsg.trim()) return;
    await runCmd(`say ${broadcastMsg.trim()}`, "Anuncio enviado a todos los jugadores.");
    broadcastMsg = "";
  }

  async function handleListAction(
    listKind: "whitelist" | "ops" | "banned",
    action: "add" | "remove",
    username: string,
    reason?: string,
  ) {
    if (!username.trim()) return;
    errorMsg = "";
    try {
      access = await updateAccessList(server.id, listKind, action, username.trim(), reason);
      // Also mirror command live if server is online
      if (isThisOnline) {
        const u = username.trim();
        if (listKind === "whitelist") {
          await sendServerCommand(`whitelist ${action === "add" ? "add" : "remove"} ${u}`);
        } else if (listKind === "ops") {
          await sendServerCommand(`${action === "add" ? "op" : "deop"} ${u}`);
        } else if (listKind === "banned") {
          await sendServerCommand(
            action === "add" ? `ban ${u} ${reason || ""}`.trim() : `pardon ${u}`,
          );
        }
      }
      showToast(
        `${username.trim()} ${action === "add" ? "añadido a" : "quitado de"} ${listKind}.`,
      );
      if (listKind === "whitelist") newWhitelistName = "";
      if (listKind === "ops") newOpName = "";
      if (listKind === "banned") {
        newBanName = "";
        newBanReason = "";
      }
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function resizeImageTo64Png(file: File): Promise<string> {
    const bitmap = await createImageBitmap(file);
    const canvas = document.createElement("canvas");
    canvas.width = 64;
    canvas.height = 64;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Canvas no disponible");
    ctx.drawImage(bitmap, 0, 0, 64, 64);
    bitmap.close();
    return canvas.toDataURL("image/png");
  }

  async function handleIconUpload(files: FileList | null) {
    const file = files?.[0];
    if (!file) return;
    busy = true;
    errorMsg = "";
    try {
      const png64 = await resizeImageTo64Png(file);
      iconDataUrl = await uploadServerIcon(server.id, png64);
      showToast("server-icon.png (64×64) guardado. Reinicia el servidor para verlo en la lista.");
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function handleOptimizeTps() {
    busy = true;
    errorMsg = "";
    try {
      const res = await optimizeServerTps(server.id);
      const summary = [
        res.installed.length ? `Instalado: ${res.installed.join(", ")}` : "",
        ...res.notes,
      ]
        .filter(Boolean)
        .join(" · ");
      showToast(summary || "Optimización 20 TPS aplicada.");
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  function handleSaveAutomation() {
    onSaveServer(
      {
        ...server,
        discordWebhookUrl: webhookDraft.trim() || null,
        scheduledAnnounceText: announceTextDraft.trim() || null,
        scheduledAnnounceMinutes: Number(announceMinsDraft) || 0,
        scheduledRestartHours: Number(restartHoursDraft) || 0,
      },
      true,
    );
    showToast("Automatización y alertas de Discord guardadas.");
  }

  async function handleTestWebhook() {
    if (!webhookDraft.trim()) {
      errorMsg = "Introduce primero la URL del Webhook de Discord.";
      return;
    }
    busy = true;
    errorMsg = "";
    try {
      await testDiscordWebhook(webhookDraft.trim(), server.name);
      showToast("Mensaje de prueba enviado a Discord correctamente.");
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function handleSelectConfig(path: string) {
    selectedConfig = path;
    try {
      configContent = await readServerConfig(server.id, path);
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  async function handleSaveConfig() {
    busy = true;
    errorMsg = "";
    try {
      await saveServerConfig(server.id, selectedConfig, configContent);
      configFiles = await listServerConfigs(server.id);
      showToast(`${selectedConfig} guardado correctamente.`);
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function handleImportMrpack(files: FileList | null) {
    const file = files?.[0];
    if (!file) return;
    busy = true;
    errorMsg = "";
    try {
      const buf = await file.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let bin = "";
      for (let i = 0; i < bytes.length; i += 0x8000) {
        bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      }
      const [nextState, summary] = await importMrpackServer(server.id, btoa(bin));
      onStateReplaced(nextState);
      showToast(summary);
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<section class="admin-view">
  <header class="view-head">
    <div>
      <h1>Menú de Administración</h1>
      <p class="sub">
        Controla tu servidor en vivo, gestiona Whitelist/OPs/Bans, alertas de Discord, tareas programadas y archivos YAML.
      </p>
    </div>
    <span class="badge" class:badge-emerald={isThisOnline} class:badge-muted={!isThisOnline}>
      {isThisOnline ? `En línea (${runtime.onlinePlayers.length} jugadores)` : "Servidor apagado"}
    </span>
  </header>

  {#if toast}
    <div class="toast ok">{toast}</div>
  {/if}
  {#if errorMsg}
    <div class="toast err">{errorMsg}</div>
  {/if}

  <div class="tab-bar" role="tablist">
    <button
      type="button"
      class="tab-btn"
      class:active={adminTab === "live"}
      onclick={() => (adminTab = "live")}
    >
      Acciones en Vivo
    </button>
    <button
      type="button"
      class="tab-btn"
      class:active={adminTab === "access"}
      onclick={() => (adminTab = "access")}
    >
      Whitelist / OPs / Bans
    </button>
    <button
      type="button"
      class="tab-btn"
      class:active={adminTab === "branding"}
      onclick={() => (adminTab = "branding")}
    >
      Icono y Pack 20 TPS
    </button>
    <button
      type="button"
      class="tab-btn"
      class:active={adminTab === "auto"}
      onclick={() => (adminTab = "auto")}
    >
      Discord, Tareas y .mrpack
    </button>
    <button
      type="button"
      class="tab-btn"
      class:active={adminTab === "configs"}
      onclick={() => (adminTab = "configs")}
    >
      Editor YAML
    </button>
  </div>

  <div class="tab-body">
    {#if adminTab === "live"}
      <div class="grid-2">
        <div class="surface-card block">
          <h2>Mundo, Clima y Hora</h2>
          <div class="btn-grid">
            <button class="btn-secondary" onclick={() => runCmd("time set day", "Hora: Día")}>
              Día
            </button>
            <button class="btn-secondary" onclick={() => runCmd("time set night", "Hora: Noche")}>
              Noche
            </button>
            <button class="btn-secondary" onclick={() => runCmd("weather clear", "Clima: Despejado")}>
              Despejado
            </button>
            <button class="btn-secondary" onclick={() => runCmd("weather rain", "Clima: Lluvia")}>
              Lluvia
            </button>
            <button class="btn-secondary" onclick={() => runCmd("weather thunder", "Clima: Tormenta")}>
              Tormenta
            </button>
            <button class="btn-secondary" onclick={() => runCmd("save-all", "Mundo guardado en disco.")}>
              Guardar Mundo
            </button>
          </div>

          <div class="sub-row">
            <button class="btn-secondary" onclick={() => runCmd("whitelist on", "Whitelist activada.")}>
              Whitelist ON
            </button>
            <button class="btn-secondary" onclick={() => runCmd("whitelist off", "Whitelist desactivada.")}>
              Whitelist OFF
            </button>
            <button class="btn-secondary" onclick={() => runCmd("difficulty peaceful", "Dificultad: Pacífico")}>
              Pacífico
            </button>
            <button class="btn-secondary" onclick={() => runCmd("difficulty hard", "Dificultad: Difícil")}>
              Difícil
            </button>
          </div>
        </div>

        <div class="surface-card block">
          <h2>Anuncio Global (/say)</h2>
          <form class="row" onsubmit={handleBroadcast}>
            <input
              class="input-field"
              placeholder="Ej: Reinicio en 5 minutos..."
              bind:value={broadcastMsg}
            />
            <button type="submit" class="btn-primary">Enviar</button>
          </form>

          <h2 style="margin-top: 8px;">Acciones sobre un Jugador</h2>
          <div class="row">
            <input
              class="input-field mono"
              placeholder="Nick del jugador (o elige conectado)"
              bind:value={targetPlayer}
            />
          </div>
          {#if runtime.onlinePlayers.length > 0}
            <div class="chips">
              {#each runtime.onlinePlayers as p}
                <button type="button" class="chip mono" onclick={() => (targetPlayer = p)}>
                  {p}
                </button>
              {/each}
            </div>
          {/if}
          <div class="sub-row">
            <button
              class="btn-secondary"
              onclick={() => targetPlayer && runCmd(`gamemode creative ${targetPlayer}`)}
            >
              Creativo
            </button>
            <button
              class="btn-secondary"
              onclick={() => targetPlayer && runCmd(`gamemode survival ${targetPlayer}`)}
            >
              Survival
            </button>
            <button
              class="btn-secondary"
              onclick={() => targetPlayer && runCmd(`op ${targetPlayer}`)}
            >
              Dar OP
            </button>
            <button
              class="btn-secondary"
              onclick={() => targetPlayer && runCmd(`kick ${targetPlayer}`)}
            >
              Kick
            </button>
            <button
              class="btn-danger"
              onclick={() => targetPlayer && runCmd(`ban ${targetPlayer}`)}
            >
              Ban
            </button>
          </div>

          <div class="row">
            <input class="input-field mono" bind:value={giveItem} placeholder="minecraft:diamond 16" />
            <button
              type="button"
              class="btn-secondary"
              onclick={() => targetPlayer && runCmd(`give ${targetPlayer} ${giveItem}`)}
            >
              Dar ítem
            </button>
          </div>
        </div>
      </div>
    {:else if adminTab === "access"}
      <div class="grid-3">
        <!-- Whitelist -->
        <div class="surface-card block">
          <h2>Whitelist ({access.whitelist.length})</h2>
          <div class="row">
            <input class="input-field mono" placeholder="Nick..." bind:value={newWhitelistName} />
            <button
              class="btn-primary"
              onclick={() => handleListAction("whitelist", "add", newWhitelistName)}
            >
              +
            </button>
          </div>
          <div class="list">
            {#each access.whitelist as item (item.name)}
              <div class="list-row">
                <span class="mono">{item.name}</span>
                <button
                  class="btn-mini-del"
                  onclick={() => handleListAction("whitelist", "remove", item.name)}
                >
                  ✕
                </button>
              </div>
            {:else}
              <span class="empty">Sin jugadores en whitelist.</span>
            {/each}
          </div>
        </div>

        <!-- OPs -->
        <div class="surface-card block">
          <h2>Operadores / OP ({access.ops.length})</h2>
          <div class="row">
            <input class="input-field mono" placeholder="Nick..." bind:value={newOpName} />
            <button
              class="btn-primary"
              onclick={() => handleListAction("ops", "add", newOpName)}
            >
              +
            </button>
          </div>
          <div class="list">
            {#each access.ops as item (item.name)}
              <div class="list-row">
                <span class="mono">{item.name}</span>
                <button
                  class="btn-mini-del"
                  onclick={() => handleListAction("ops", "remove", item.name)}
                >
                  ✕
                </button>
              </div>
            {:else}
              <span class="empty">Sin operadores asignados.</span>
            {/each}
          </div>
        </div>

        <!-- Banned -->
        <div class="surface-card block">
          <h2>Baneados ({access.banned.length})</h2>
          <div class="col">
            <input class="input-field mono" placeholder="Nick..." bind:value={newBanName} />
            <div class="row">
              <input class="input-field" placeholder="Motivo (opcional)" bind:value={newBanReason} />
              <button
                class="btn-danger"
                onclick={() => handleListAction("banned", "add", newBanName, newBanReason)}
              >
                Ban
              </button>
            </div>
          </div>
          <div class="list">
            {#each access.banned as item (item.name)}
              <div class="list-row">
                <div>
                  <div class="mono">{item.name}</div>
                  {#if item.extra}
                    <small class="reason">{item.extra}</small>
                  {/if}
                </div>
                <button
                  class="btn-mini-del"
                  onclick={() => handleListAction("banned", "remove", item.name)}
                >
                  Unban
                </button>
              </div>
            {:else}
              <span class="empty">Ningún jugador baneado.</span>
            {/each}
          </div>
        </div>
      </div>
    {:else if adminTab === "branding"}
      <div class="grid-2">
        <div class="surface-card block">
          <h2>Icono del Servidor (server-icon.png)</h2>
          <p class="sub">
            Sube cualquier imagen (PNG, JPG o WebP): AmoraServer la convierte automáticamente a <strong>64×64 PNG</strong>.
          </p>
          <div class="icon-row">
            {#if iconDataUrl}
              <img src={iconDataUrl} alt="Icono del servidor" class="srv-icon" />
            {:else}
              <div class="srv-icon empty-icon">64×64</div>
            {/if}
            <label class="btn-primary upload-btn">
              {busy ? "Procesando..." : "Elegir imagen"}
              <input
                type="file"
                accept="image/png,image/jpeg,image/webp"
                hidden
                onchange={(e) => handleIconUpload((e.currentTarget as HTMLInputElement).files)}
              />
            </label>
          </div>
        </div>

        <div class="surface-card block">
          <h2>Pack de Optimización 20 TPS (1 clic)</h2>
          <p class="sub">
            Instala <strong>Spark + Chunky</strong> (Paper/Purpur) o <strong>Lithium + FerriteCore + Spark</strong> (Fabric/NeoForge) y aplica límites óptimos en <code>server.properties</code> y <code>bukkit.yml</code>.
          </p>
          <button
            type="button"
            class="btn-primary"
            disabled={busy}
            onclick={handleOptimizeTps}
          >
            {busy ? "Optimizando servidor..." : "Aplicar Pack 20 TPS ahora"}
          </button>
        </div>
      </div>
    {:else if adminTab === "auto"}
      <div class="grid-2">
        <div class="surface-card block">
          <h2>Alertas por Discord Webhook</h2>
          <p class="sub">
            Recibe un aviso automático en tu canal de Discord cuando el servidor se encienda, se apague o sufra un crash (con diagnóstico).
          </p>
          <input
            type="url"
            class="input-field mono"
            placeholder="https://discord.com/api/webhooks/..."
            bind:value={webhookDraft}
          />
          <div class="sub-row">
            <button type="button" class="btn-primary" onclick={handleSaveAutomation}>
              Guardar Webhook
            </button>
            <button type="button" class="btn-secondary" disabled={busy} onclick={handleTestWebhook}>
              Enviar prueba
            </button>
          </div>

          <h2 style="margin-top: 10px;">Importar Modpack (.mrpack)</h2>
          <p class="sub">
            Importa un modpack de Modrinth directamente al servidor (solo descarga mods compatibles con servidor y aplica overrides). Requiere el servidor apagado.
          </p>
          <label class="btn-secondary upload-btn">
            {busy ? "Importando modpack..." : "Seleccionar archivo .mrpack"}
            <input
              type="file"
              accept=".mrpack,application/zip"
              hidden
              disabled={busy || isThisOnline}
              onchange={(e) => handleImportMrpack((e.currentTarget as HTMLInputElement).files)}
            />
          </label>
        </div>

        <div class="surface-card block">
          <h2>Tareas Programadas</h2>
          <p class="sub">
            Programa anuncios periódicos en el chat del juego y reinicios automáticos con cuenta atrás de 60 segundos.
          </p>
          <div class="col">
            <label class="field-lbl" for="sched-msg">Mensaje de anuncio automático (/say)</label>
            <input
              id="sched-msg"
              type="text"
              class="input-field"
              placeholder="Ej: ¡Recuerda hacer backup y unirte al Discord!"
              bind:value={announceTextDraft}
            />
            <label class="field-lbl" for="sched-mins">Intervalo de anuncios (minutos, 0 = desactivado)</label>
            <input
              id="sched-mins"
              type="number"
              min="0"
              max="1440"
              class="input-field mono"
              bind:value={announceMinsDraft}
            />
            <label class="field-lbl" for="sched-restart">Reinicio automático cada N horas (0 = desactivado)</label>
            <input
              id="sched-restart"
              type="number"
              min="0"
              max="168"
              class="input-field mono"
              bind:value={restartHoursDraft}
            />
            <button type="button" class="btn-primary" onclick={handleSaveAutomation}>
              Guardar programación
            </button>
          </div>
        </div>
      </div>
    {:else}
      <div class="surface-card block yaml-panel">
        <div class="yaml-head">
          <div class="yaml-files">
            {#each configFiles as cf (cf.path)}
              <button
                type="button"
                class="chip mono"
                class:chip-active={selectedConfig === cf.path}
                onclick={() => handleSelectConfig(cf.path)}
              >
                {cf.path}{cf.exists ? "" : " (nuevo)"}
              </button>
            {/each}
          </div>
          <button type="button" class="btn-primary" disabled={busy} onclick={handleSaveConfig}>
            Guardar {selectedConfig}
          </button>
        </div>
        <textarea
          class="yaml-editor mono"
          spellcheck="false"
          bind:value={configContent}
          placeholder="# Archivo vacío o aún no generado por el servidor..."
        ></textarea>
      </div>
    {/if}
  </div>
</section>

<style>
  .admin-view {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 22px 26px;
    overflow: hidden;
  }

  .view-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
  }

  h1 {
    font-size: 1.35rem;
    font-weight: 800;
  }

  h2 {
    font-size: 0.96rem;
    font-weight: 700;
  }

  .sub {
    font-size: 0.82rem;
    color: var(--text-secondary);
  }

  .badge-muted {
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-secondary);
  }

  .toast {
    padding: 9px 14px;
    border-radius: 9px;
    font-size: 0.82rem;
    font-weight: 600;
  }

  .toast.ok {
    background: var(--accent-emerald-soft);
    color: hsl(152, 65%, 66%);
  }

  .toast.err {
    background: rgba(239, 68, 68, 0.16);
    color: #fca5a5;
  }

  .tab-bar {
    display: flex;
    gap: 8px;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 10px;
  }

  .tab-btn {
    padding: 7px 14px;
    border-radius: 8px;
    font-size: 0.83rem;
    font-weight: 600;
    color: var(--text-secondary);
    border: 1px solid transparent;
  }

  .tab-btn.active {
    background: var(--accent-emerald-soft);
    color: hsl(152, 65%, 66%);
    border-color: hsla(152, 65%, 45%, 0.35);
  }

  .tab-body {
    flex: 1;
    overflow-y: auto;
    padding-right: 4px;
  }

  .grid-2 {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 14px;
  }

  .grid-3 {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 12px;
  }

  .block {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .btn-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .sub-row,
  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .row .input-field {
    flex: 1;
    min-width: 120px;
  }

  .col {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip {
    padding: 3px 9px;
    border-radius: 999px;
    font-size: 0.74rem;
    background: var(--accent-emerald-soft);
    color: hsl(152, 65%, 66%);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    overflow-y: auto;
  }

  .list-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 7px 10px;
    border-radius: 8px;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    font-size: 0.82rem;
  }

  .reason {
    display: block;
    font-size: 0.7rem;
    color: var(--text-muted);
  }

  .btn-mini-del {
    padding: 3px 8px;
    border-radius: 6px;
    font-size: 0.74rem;
    background: rgba(239, 68, 68, 0.14);
    color: #fca5a5;
  }

  .empty {
    font-size: 0.78rem;
    color: var(--text-muted);
  }

  .icon-row {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .srv-icon {
    width: 64px;
    height: 64px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    image-rendering: pixelated;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    font-size: 0.74rem;
    color: var(--text-muted);
    background: var(--bg-canvas);
  }

  .upload-btn {
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }

  .btn-danger {
    padding: 7px 12px;
    border-radius: 8px;
    background: rgba(239, 68, 68, 0.18);
    border: 1px solid rgba(239, 68, 68, 0.35);
    color: #fca5a5;
    font-size: 0.82rem;
    font-weight: 600;
  }

  .field-lbl {
    font-size: 0.78rem;
    color: var(--text-muted);
    font-weight: 600;
  }

  .yaml-panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
    min-height: 360px;
  }

  .yaml-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .yaml-files {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .chip-active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-hover);
  }

  .yaml-editor {
    width: 100%;
    min-height: 320px;
    flex: 1;
    padding: 12px;
    border-radius: 10px;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 0.82rem;
    line-height: 1.5;
    resize: vertical;
  }
</style>
