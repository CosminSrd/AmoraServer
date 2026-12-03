<script lang="ts">
  import { onMount } from "svelte";
  import AddonsView from "$lib/components/AddonsView.svelte";
  import BackupsView from "$lib/components/BackupsView.svelte";
  import ConsoleView from "$lib/components/ConsoleView.svelte";
  import DashboardView from "$lib/components/DashboardView.svelte";
  import PropertiesView from "$lib/components/PropertiesView.svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import {
    getHostInfo,
    getPlayitStatus,
    getRuntimeStatus,
    getServersState,
    openServerFolder,
    selectServerProfile,
    sendServerCommand,
    startPlayitTunnel,
    startServer,
    stopPlayitTunnel,
    stopServer,
    subscribeServerEvents,
    upsertServerProfile,
  } from "$lib/ipc";
  import type {
    ConsoleLogEvent,
    NavTab,
    PersistedServersState,
    PlayitStatus,
    ServerProfile,
    ServerRuntimeStatus,
    SystemHostInfo,
  } from "$lib/types";

  let activeTab = $state<NavTab>("dashboard");
  let stateData = $state<PersistedServersState | null>(null);
  let hostInfo = $state<SystemHostInfo | null>(null);
  let runtime = $state<ServerRuntimeStatus>({
    running: false,
    activeServerId: null,
    phase: "stopped",
    pid: null,
    ramUsedMb: 0,
    cpuPercent: 0,
    uptimeSecs: 0,
    onlinePlayers: [],
  });
  let playit = $state<PlayitStatus>({
    installed: false,
    running: false,
    claimUrl: null,
    tunnelAddress: null,
    statusMessage: "Túnel playit.gg apagado",
  });
  let logs = $state<ConsoleLogEvent[]>([]);

  let activeServer = $derived.by(() => {
    if (!stateData) return null;
    return (
      stateData.servers.find((s) => s.id === stateData!.activeServerId) ??
      stateData.servers[0]
    );
  });

  onMount(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      const [st, host, rt, pl] = await Promise.all([
        getServersState(),
        getHostInfo(),
        getRuntimeStatus(),
        getPlayitStatus(),
      ]);
      stateData = st;
      hostInfo = host;
      runtime = rt;
      playit = pl;

      unlisten = await subscribeServerEvents(
        (logEv) => (logs = [...logs.slice(-400), logEv]),
        (rtEv) => (runtime = rtEv),
        (plEv) => (playit = plEv),
      );
    })();
    return () => unlisten?.();
  });

  async function handleSelectServer(id: string) {
    stateData = await selectServerProfile(id);
  }

  async function handleSaveServer(profile: ServerProfile, setActive: boolean) {
    stateData = await upsertServerProfile(profile, setActive);
  }

  async function handleTogglePlayit() {
    playit = playit.running ? await stopPlayitTunnel() : await startPlayitTunnel();
  }
</script>

{#if stateData && activeServer}
  <div class="shell">
    <Sidebar
      {activeTab}
      {runtime}
      {playit}
      {hostInfo}
      onSelectTab={(t) => (activeTab = t)}
    />

    <main class="main">
      {#if activeTab === "dashboard"}
        <DashboardView
          servers={stateData.servers}
          {activeServer}
          {runtime}
          {playit}
          {hostInfo}
          onSelectServer={handleSelectServer}
          onSaveServer={handleSaveServer}
          onStartServer={() => startServer(activeServer.id)}
          onStopServer={() => stopServer()}
          onTogglePlayit={handleTogglePlayit}
          onOpenFolder={() => openServerFolder(activeServer.id)}
        />
      {:else if activeTab === "console"}
        <ConsoleView
          {logs}
          running={runtime.running}
          onSendCommand={(c) => sendServerCommand(c)}
          onClear={() => (logs = [])}
        />
      {:else if activeTab === "addons"}
        <AddonsView server={activeServer} />
      {:else if activeTab === "properties"}
        <PropertiesView server={activeServer} />
      {:else}
        <BackupsView
          server={activeServer}
          {runtime}
          onSendCommand={(c) => sendServerCommand(c)}
        />
      {/if}
    </main>
  </div>
{:else}
  <div class="boot mono">Iniciando AmoraServer...</div>
{/if}

<style>
  .shell {
    display: flex;
    width: 100vw;
    height: 100vh;
    overflow: hidden;
  }

  .main {
    flex: 1;
    min-width: 0;
    height: 100%;
    overflow: hidden;
  }

  .boot {
    width: 100vw;
    height: 100vh;
    display: grid;
    place-items: center;
    color: var(--text-muted);
  }
</style>
