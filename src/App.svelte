<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    Home,
    Search,
    Heart,
    Plus,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    Shuffle,
    Repeat,
    Repeat1,
    Volume2,
    VolumeX,
    ListMusic,
    Mic2,
    Smartphone,
    Settings,
    ChevronLeft,
    ChevronRight,
    PanelLeftClose,
    PanelLeftOpen,
    Minus,
    Square,
    X,
    Link2,
    Trash2,
    Check,
    Music,
    Download,
  } from "lucide-svelte";
  import { api, formatTime } from "./api";
  import type {
    AppSettings,
    DeviceLinkInfo,
    HomeCard,
    HomeSection,
    LyricsResult,
    Playlist,
    Track,
    UpdateCheckResult,
  } from "./types";

  // Navigation
  type View =
    | { type: "home" }
    | { type: "search" }
    | { type: "liked" }
    | { type: "playlist"; id: string; name: string; thumbnail: string; isLocal: boolean }
    | { type: "settings" };

  let view = $state<View>({ type: "home" });
  let sidebarCollapsed = $state(false);
  let rightPanel = $state<"none" | "queue" | "lyrics">("none");

  // Data
  let serverPort = $state<number>(0);
  let settings = $state<AppSettings>({
    bgColor: "#0A0B0D",
    accentColor: "#C9A227",
    audioQuality: "normal",
    dataSaver: true,
    discordRpc: true,
    minimizeToTray: true,
    autoStart: false,
    autoUpdateCheck: true,
    volume: 0.8,
  });

  let homeSections = $state<HomeSection[]>([]);
  let homeLoading = $state(true);
  let history = $state<Track[]>([]);
  let likedTracks = $state<Track[]>([]);
  let playlists = $state<Playlist[]>([]);

  let searchQuery = $state("");
  let searchTracks = $state<Track[]>([]);
  let searchLoading = $state(false);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  let activePlaylistTracks = $state<Track[]>([]);
  let playlistLoading = $state(false);

  // Player state
  let audioEl: HTMLAudioElement;
  let queue = $state<Track[]>([]);
  let queueIndex = $state(-1);
  let isPlaying = $state(false);
  let isBuffering = $state(false);
  let currentTime = $state(0);
  let duration = $state(0);
  let volume = $state(0.8);
  let muted = $state(false);
  let shuffle = $state(false);
  let repeat = $state<"off" | "all" | "one">("off");

  let currentTrack = $derived(queueIndex >= 0 && queueIndex < queue.length ? queue[queueIndex] : null);
  let likedSet = $derived(new Set(likedTracks.map((t) => t.id)));

  // Lyrics
  let lyrics = $state<LyricsResult | null>(null);
  let lyricsLoading = $state(false);

  // Modals & context menu
  let showImportModal = $state(false);
  let importUrl = $state("");
  let importLoading = $state(false);
  let importError = $state("");
  let newPlaylistName = $state("");

  let showDeviceModal = $state(false);
  let deviceInfo = $state<DeviceLinkInfo | null>(null);

  let updateInfo = $state<UpdateCheckResult | null>(null);
  let toast = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  let ctxMenu = $state<{ x: number; y: number; track: Track } | null>(null);

  const THEME_PRESETS = [
    { name: "Obsidyen & Altın", bg: "#0A0B0D", accent: "#C9A227" },
    { name: "Saf Siyah & Zümrüt", bg: "#060807", accent: "#1DB954" },
    { name: "Gece Mavisi & Buz", bg: "#090D16", accent: "#38BDF8" },
    { name: "Koyu Bordo & Gül", bg: "#10090C", accent: "#F43F5E" },
  ];

  function showToast(msg: string) {
    toast = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 2800);
  }

  function applyTheme(s: AppSettings) {
    const root = document.documentElement;
    root.style.setProperty("--bg", s.bgColor);
    root.style.setProperty("--accent", s.accentColor);
    root.style.setProperty("--accent-dim", `${s.accentColor}29`);
  }

  async function saveSettingsNow(next: AppSettings) {
    settings = next;
    applyTheme(next);
    try {
      await api.saveSettings(next);
    } catch {}
  }

  async function ensureServerPort(): Promise<number> {
    if (serverPort > 0) return serverPort;
    for (let i = 0; i < 20; i++) {
      try {
        serverPort = await api.getServerPort();
        return serverPort;
      } catch {
        await new Promise((r) => setTimeout(r, 150));
      }
    }
    return 0;
  }

  async function playTrack(track: Track, newQueue?: Track[], startIndex = 0) {
    const port = await ensureServerPort();
    if (!port) {
      showToast("Ses motoru hazırlanıyor...");
      return;
    }

    if (newQueue) {
      queue = [...newQueue];
      queueIndex = startIndex;
    } else {
      const existing = queue.findIndex((t) => t.id === track.id);
      if (existing >= 0) {
        queueIndex = existing;
      } else {
        queue = [track, ...queue];
        queueIndex = 0;
      }
    }

    const active = queue[queueIndex];
    if (!active) return;

    isBuffering = true;
    currentTime = 0;
    duration = active.durationSec || 0;

    const url = `http://127.0.0.1:${port}/stream/${encodeURIComponent(active.id)}?quality=${encodeURIComponent(settings.audioQuality)}`;
    audioEl.src = url;
    audioEl.volume = muted ? 0 : volume;
    audioEl.play().catch(() => {});

    api.recordHistory(active).then(async () => {
      history = await api.getHistory();
    });

    if (rightPanel === "lyrics") {
      loadLyrics(active);
    }

    // Auto-populate radio queue if playing a single track
    if (queue.length <= 1) {
      api.getRadioQueue(active.id).then((radio) => {
        if (radio.length > 0 && queue.length <= 1) {
          queue = [...queue, ...radio.slice(0, 15)];
        }
      }).catch(() => {});
    }

    updateMediaSession(active);
    syncState();
  }

  function togglePlay() {
    if (!currentTrack) return;
    if (audioEl.paused) {
      audioEl.play().catch(() => {});
    } else {
      audioEl.pause();
    }
  }

  function playNext() {
    if (queue.length === 0) return;
    if (repeat === "one") {
      audioEl.currentTime = 0;
      audioEl.play().catch(() => {});
      return;
    }
    let nextIdx = queueIndex + 1;
    if (shuffle && queue.length > 1) {
      nextIdx = Math.floor(Math.random() * queue.length);
    }
    if (nextIdx >= queue.length) {
      if (repeat === "all") nextIdx = 0;
      else return;
    }
    playTrack(queue[nextIdx], queue, nextIdx);
  }

  function playPrev() {
    if (queue.length === 0) return;
    if (currentTime > 3) {
      audioEl.currentTime = 0;
      return;
    }
    const prevIdx = queueIndex > 0 ? queueIndex - 1 : queue.length - 1;
    playTrack(queue[prevIdx], queue, prevIdx);
  }

  function addToQueue(track: Track, next = false) {
    if (next && queueIndex >= 0) {
      const copy = [...queue];
      copy.splice(queueIndex + 1, 0, track);
      queue = copy;
      showToast(`Sonraki çalınacak: ${track.title}`);
    } else {
      queue = [...queue, track];
      showToast(`Sıraya eklendi: ${track.title}`);
    }
  }

  async function toggleLikeTrack(track: Track) {
    const liked = await api.toggleLike(track);
    likedTracks = await api.getLikedTracks();
    showToast(liked ? "Beğenilenlere eklendi" : "Beğenilenlerden çıkarıldı");
  }

  async function loadLyrics(track: Track) {
    lyricsLoading = true;
    lyrics = null;
    try {
      lyrics = await api.getLyrics(track.title, track.artist, track.durationSec || Math.round(duration));
    } catch {
      lyrics = { synced: null, plain: null, source: "none" };
    } finally {
      lyricsLoading = false;
    }
  }

  function syncState() {
    api
      .syncPlayerState({
        currentTrack,
        isPlaying,
        positionSec: currentTime,
        durationSec: duration,
        volume,
        shuffle,
        repeat,
        queue: queue.slice(0, 20),
        queueIndex: Math.max(0, queueIndex),
      })
      .catch(() => {});
  }

  function updateMediaSession(track: Track) {
    if ("mediaSession" in navigator) {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: track.title,
        artist: track.artist,
        album: track.album || "Chester Music",
        artwork: track.thumbnail ? [{ src: track.thumbnail, sizes: "256x256", type: "image/jpeg" }] : [],
      });
      navigator.mediaSession.setActionHandler("play", () => audioEl.play());
      navigator.mediaSession.setActionHandler("pause", () => audioEl.pause());
      navigator.mediaSession.setActionHandler("previoustrack", playPrev);
      navigator.mediaSession.setActionHandler("nexttrack", playNext);
    }
  }

  function onSearchInput() {
    if (searchTimer) clearTimeout(searchTimer);
    if (!searchQuery.trim()) {
      searchTracks = [];
      return;
    }
    view = { type: "search" };
    searchTimer = setTimeout(async () => {
      searchLoading = true;
      try {
        const res = await api.searchMusic(searchQuery);
        searchTracks = res.tracks;
      } catch {
        searchTracks = [];
      } finally {
        searchLoading = false;
      }
    }, 280);
  }

  async function openPlaylist(pl: { id: string; name: string; thumbnail: string; isLocal: boolean }) {
    view = { type: "playlist", ...pl };
    playlistLoading = true;
    activePlaylistTracks = [];
    try {
      if (pl.isLocal) {
        activePlaylistTracks = await api.getPlaylistTracks(pl.id);
      } else {
        const [title, thumb, tracks] = await api.getRemotePlaylist(pl.id);
        activePlaylistTracks = tracks;
        view = { type: "playlist", id: pl.id, name: title || pl.name, thumbnail: thumb || pl.thumbnail, isLocal: false };
      }
    } catch {
      showToast("Çalma listesi yüklenemedi");
    } finally {
      playlistLoading = false;
    }
  }

  async function openCard(card: HomeCard) {
    if (card.kind === "track") {
      playTrack({
        id: card.id,
        title: card.title,
        artist: card.subtitle,
        album: "",
        durationSec: 0,
        thumbnail: card.thumbnail,
      });
    } else {
      openPlaylist({ id: card.id, name: card.title, thumbnail: card.thumbnail, isLocal: false });
    }
  }

  async function handleImportPlaylist() {
    if (!importUrl.trim()) return;
    importLoading = true;
    importError = "";
    try {
      const pl = await api.importPlaylistUrl(importUrl.trim());
      playlists = await api.getPlaylists();
      importUrl = "";
      showImportModal = false;
      showToast(`"${pl.name}" içe aktarıldı (${pl.trackCount} şarkı)`);
      openPlaylist(pl);
    } catch (e: any) {
      importError = String(e);
    } finally {
      importLoading = false;
    }
  }

  async function handleCreatePlaylist() {
    if (!newPlaylistName.trim()) return;
    const pl = await api.createPlaylist(newPlaylistName.trim());
    playlists = await api.getPlaylists();
    newPlaylistName = "";
    showImportModal = false;
    showToast(`"${pl.name}" oluşturuldu`);
    openPlaylist(pl);
  }

  async function openDeviceModal() {
    showDeviceModal = true;
    try {
      deviceInfo = await api.getDeviceLinkInfo();
    } catch {
      deviceInfo = null;
    }
  }

  function openContextMenu(e: MouseEvent, track: Track) {
    e.preventDefault();
    const x = Math.min(e.clientX, window.innerWidth - 220);
    const y = Math.min(e.clientY, window.innerHeight - 240);
    ctxMenu = { x, y, track };
  }

  function handleWindowAction(action: "min" | "max" | "close") {
    const win = getCurrentWindow();
    if (action === "min") win.minimize();
    else if (action === "max") win.toggleMaximize();
    else win.close();
  }

  onMount(async () => {
    window.addEventListener("click", () => (ctxMenu = null));

    const loadedSettings = await api.getSettings();
    settings = loadedSettings;
    volume = loadedSettings.volume ?? 0.8;
    applyTheme(loadedSettings);

    await ensureServerPort();

    // Load local library immediately (zero network)
    const [liked, hist, pls] = await Promise.all([
      api.getLikedTracks(),
      api.getHistory(),
      api.getPlaylists(),
    ]);
    likedTracks = liked;
    history = hist;
    playlists = pls;

    // Load Home sections in background
    api
      .getHome()
      .then((sections) => {
        homeSections = sections;
      })
      .catch(() => {})
      .finally(() => {
        homeLoading = false;
      });

    // Listen to mobile remote & tray commands
    listen<any>("remote-command", (event) => {
      const cmd = event.payload;
      if (!cmd) return;
      if (cmd.type === "toggle") togglePlay();
      else if (cmd.type === "next") playNext();
      else if (cmd.type === "prev") playPrev();
      else if (cmd.type === "volume" && typeof cmd.value === "number") {
        volume = Math.max(0, Math.min(1, cmd.value));
        audioEl.volume = volume;
        syncState();
      }
    });

    // Optional update check
    if (loadedSettings.autoUpdateCheck) {
      api
        .checkUpdates()
        .then((u) => {
          if (u.hasUpdate) updateInfo = u;
        })
        .catch(() => {});
    }
  });
</script>

<audio
  bind:this={audioEl}
  onplay={() => {
    isPlaying = true;
    isBuffering = false;
    syncState();
  }}
  onpause={() => {
    isPlaying = false;
    syncState();
  }}
  onwaiting={() => (isBuffering = true)}
  oncanplay={() => (isBuffering = false)}
  ontimeupdate={() => {
    currentTime = audioEl.currentTime || 0;
    if (Number.isFinite(audioEl.duration) && audioEl.duration > 0) {
      duration = audioEl.duration;
    }
  }}
  onended={playNext}
></audio>

<div class="shell">
  <!-- TOP BAR -->
  <header class="topbar" data-tauri-drag-region>
    <div class="topbar-left">
      <button class="icon-btn" onclick={() => (sidebarCollapsed = !sidebarCollapsed)} title="Kenar Çubuğu">
        {#if sidebarCollapsed}<PanelLeftOpen size={18} />{:else}<PanelLeftClose size={18} />{/if}
      </button>
      <button class="icon-btn" onclick={() => (view = { type: "home" })} title="Ana Sayfa" class:active={view.type === "home"}>
        <Home size={18} />
      </button>
    </div>

    <div class="search-wrap">
      <Search size={16} class="search-icon" />
      <input
        type="text"
        placeholder="Ne dinlemek istiyorsun?"
        bind:value={searchQuery}
        oninput={onSearchInput}
        onkeydown={(e) => e.key === "Enter" && onSearchInput()}
      />
      {#if searchQuery}
        <button class="clear-btn" onclick={() => { searchQuery = ""; searchTracks = []; }}>
          <X size={14} />
        </button>
      {/if}
    </div>

    <div class="topbar-right">
      {#if updateInfo?.hasUpdate}
        <button class="update-pill" onclick={() => openUrl(updateInfo!.releaseUrl)}>
          <Download size={13} /> v{updateInfo.latestVersion}
        </button>
      {/if}
      <button class="icon-btn" onclick={openDeviceModal} title="Mobil ile Eşleştir (QR)">
        <Smartphone size={18} />
      </button>
      <button class="icon-btn" onclick={() => (view = { type: "settings" })} title="Ayarlar" class:active={view.type === "settings"}>
        <Settings size={18} />
      </button>
      <div class="win-controls">
        <button class="win-btn" onclick={() => handleWindowAction("min")} title="Küçült"><Minus size={14} /></button>
        <button class="win-btn" onclick={() => handleWindowAction("max")} title="Büyüt"><Square size={12} /></button>
        <button class="win-btn close" onclick={() => handleWindowAction("close")} title="Kapat"><X size={15} /></button>
      </div>
    </div>
  </header>

  <!-- BODY -->
  <div class="body-grid">
    <!-- LEFT SIDEBAR -->
    <aside class="sidebar" class:collapsed={sidebarCollapsed}>
      <div class="brand">
        <div class="brand-dot"></div>
        {#if !sidebarCollapsed}
          <span class="brand-name">Chester Music</span>
        {/if}
      </div>

      <nav class="nav-list">
        <button class="nav-item" class:active={view.type === "home"} onclick={() => (view = { type: "home" })}>
          <Home size={18} />
          {#if !sidebarCollapsed}<span>Ana Sayfa</span>{/if}
        </button>
        <button class="nav-item" class:active={view.type === "liked"} onclick={() => (view = { type: "liked" })}>
          <Heart size={18} />
          {#if !sidebarCollapsed}<span>Beğenilenler</span><span class="count">{likedTracks.length}</span>{/if}
        </button>
      </nav>

      <div class="sidebar-divider"></div>

      <div class="lib-header">
        {#if !sidebarCollapsed}<span>Çalma Listeleri</span>{/if}
        <button class="icon-btn small" onclick={() => (showImportModal = true)} title="Yeni Liste / İçe Aktar">
          <Plus size={16} />
        </button>
      </div>

      <div class="playlist-list">
        {#each playlists as pl}
          <button
            class="pl-item"
            class:active={view.type === "playlist" && view.id === pl.id}
            onclick={() => openPlaylist(pl)}
            title={pl.name}
          >
            {#if pl.thumbnail}
              <img src={pl.thumbnail} alt="" class="pl-thumb" loading="lazy" />
            {:else}
              <div class="pl-thumb placeholder"><Music size={15} /></div>
            {/if}
            {#if !sidebarCollapsed}
              <div class="pl-meta">
                <div class="truncate pl-name">{pl.name}</div>
                <div class="pl-sub">{pl.trackCount} şarkı</div>
              </div>
            {/if}
          </button>
        {/each}
      </div>
    </aside>

    <!-- MAIN CONTENT -->
    <main class="main-view">
      {#if view.type === "home"}
        <div class="page">
          <h1 class="greeting">Chester Music</h1>

          {#if history.length > 0}
            <div class="quick-grid">
              {#each history.slice(0, 6) as track}
                <div
                  class="quick-card"
                  role="button"
                  tabindex="0"
                  onclick={() => playTrack(track, history, history.indexOf(track))}
                  oncontextmenu={(e) => openContextMenu(e, track)}
                >
                  <img src={track.thumbnail} alt="" class="quick-img" loading="lazy" />
                  <span class="truncate quick-title">{track.title}</span>
                  <div class="quick-play"><Play size={16} fill="currentColor" /></div>
                </div>
              {/each}
            </div>
          {/if}

          {#if homeLoading}
            <div class="muted-state">Müzikler yükleniyor...</div>
          {:else}
            {#each homeSections as section}
              <section class="shelf">
                <h2>{section.title}</h2>
                <div class="card-row">
                  {#each section.items as card}
                    <div
                      class="music-card"
                      role="button"
                      tabindex="0"
                      onclick={() => openCard(card)}
                      oncontextmenu={(e) =>
                        card.kind === "track" &&
                        openContextMenu(e, {
                          id: card.id,
                          title: card.title,
                          artist: card.subtitle,
                          album: "",
                          durationSec: 0,
                          thumbnail: card.thumbnail,
                        })}
                    >
                      <div class="card-art-wrap">
                        <img src={card.thumbnail} alt="" class="card-art" loading="lazy" />
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{card.title}</div>
                      <div class="truncate card-sub">{card.subtitle}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/each}
          {/if}
        </div>
      {:else if view.type === "search"}
        <div class="page">
          <h1 class="page-title">Arama Sonuçları</h1>
          {#if searchLoading}
            <div class="muted-state">Aranıyor...</div>
          {:else if searchTracks.length === 0}
            <div class="muted-state">Sonuç bulunamadı.</div>
          {:else}
            <div class="track-table">
              <div class="track-head">
                <span>#</span>
                <span>BAŞLIK</span>
                <span>ALBÜM</span>
                <span class="right">SÜRE</span>
              </div>
              {#each searchTracks as track, i}
                <div
                  class="track-row"
                  class:playing={currentTrack?.id === track.id}
                  role="button"
                  tabindex="0"
                  onclick={() => playTrack(track, searchTracks, i)}
                  oncontextmenu={(e) => openContextMenu(e, track)}
                >
                  <span class="idx">{i + 1}</span>
                  <div class="track-main">
                    <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                    <div class="track-text">
                      <div class="truncate row-title">{track.title}</div>
                      <div class="truncate row-artist">{track.artist}</div>
                    </div>
                  </div>
                  <span class="truncate row-album">{track.album || "—"}</span>
                  <div class="row-actions">
                    <button
                      class="like-mini"
                      class:liked={likedSet.has(track.id)}
                      onclick={(e) => {
                        e.stopPropagation();
                        toggleLikeTrack(track);
                      }}
                    >
                      <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                    </button>
                    <span class="row-dur">{formatTime(track.durationSec)}</span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if view.type === "liked"}
        <div class="page">
          <div class="hero">
            <div class="hero-art liked-hero"><Heart size={46} fill="currentColor" /></div>
            <div class="hero-info">
              <span class="hero-tag">KİTAPLIK</span>
              <h1>Beğenilen Şarkılar</h1>
              <p>{likedTracks.length} şarkı</p>
              {#if likedTracks.length > 0}
                <button class="primary-play" onclick={() => playTrack(likedTracks[0], likedTracks, 0)}>
                  <Play size={18} fill="currentColor" /> Çal
                </button>
              {/if}
            </div>
          </div>

          <div class="track-table">
            <div class="track-head">
              <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">SÜRE</span>
            </div>
            {#each likedTracks as track, i}
              <div
                class="track-row"
                class:playing={currentTrack?.id === track.id}
                role="button"
                tabindex="0"
                onclick={() => playTrack(track, likedTracks, i)}
                oncontextmenu={(e) => openContextMenu(e, track)}
              >
                <span class="idx">{i + 1}</span>
                <div class="track-main">
                  <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                  <div class="track-text">
                    <div class="truncate row-title">{track.title}</div>
                    <div class="truncate row-artist">{track.artist}</div>
                  </div>
                </div>
                <span class="truncate row-album">{track.album || "—"}</span>
                <div class="row-actions">
                  <button
                    class="like-mini liked"
                    onclick={(e) => {
                      e.stopPropagation();
                      toggleLikeTrack(track);
                    }}
                  >
                    <Heart size={15} fill="currentColor" />
                  </button>
                  <span class="row-dur">{formatTime(track.durationSec)}</span>
                </div>
              </div>
            {/each}
          </div>
        </div>
      {:else if view.type === "playlist"}
        <div class="page">
          <div class="hero">
            {#if view.thumbnail}
              <img src={view.thumbnail} alt="" class="hero-art" />
            {:else}
              <div class="hero-art liked-hero"><Music size={44} /></div>
            {/if}
            <div class="hero-info">
              <span class="hero-tag">ÇALMA LİSTESİ</span>
              <h1>{view.name}</h1>
              <p>{activePlaylistTracks.length} şarkı</p>
              <div class="hero-btns">
                {#if activePlaylistTracks.length > 0}
                  <button
                    class="primary-play"
                    onclick={() => playTrack(activePlaylistTracks[0], activePlaylistTracks, 0)}
                  >
                    <Play size={18} fill="currentColor" /> Çal
                  </button>
                {/if}
                {#if view.isLocal}
                  <button
                    class="ghost-btn"
                    onclick={async () => {
                      if (view.type === "playlist") {
                        await api.deletePlaylist(view.id);
                        playlists = await api.getPlaylists();
                        view = { type: "home" };
                        showToast("Çalma listesi silindi");
                      }
                    }}
                  >
                    <Trash2 size={15} /> Sil
                  </button>
                {/if}
              </div>
            </div>
          </div>

          {#if playlistLoading}
            <div class="muted-state">Şarkılar yükleniyor...</div>
          {:else}
            <div class="track-table">
              <div class="track-head">
                <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">SÜRE</span>
              </div>
              {#each activePlaylistTracks as track, i}
                <div
                  class="track-row"
                  class:playing={currentTrack?.id === track.id}
                  role="button"
                  tabindex="0"
                  onclick={() => playTrack(track, activePlaylistTracks, i)}
                  oncontextmenu={(e) => openContextMenu(e, track)}
                >
                  <span class="idx">{i + 1}</span>
                  <div class="track-main">
                    <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                    <div class="track-text">
                      <div class="truncate row-title">{track.title}</div>
                      <div class="truncate row-artist">{track.artist}</div>
                    </div>
                  </div>
                  <span class="truncate row-album">{track.album || "—"}</span>
                  <div class="row-actions">
                    <button
                      class="like-mini"
                      class:liked={likedSet.has(track.id)}
                      onclick={(e) => {
                        e.stopPropagation();
                        toggleLikeTrack(track);
                      }}
                    >
                      <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                    </button>
                    <span class="row-dur">{formatTime(track.durationSec)}</span>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if view.type === "settings"}
        <div class="page settings-page">
          <h1 class="page-title">Ayarlar</h1>

          <div class="setting-card">
            <h3>Görünüm</h3>
            <div class="preset-row">
              {#each THEME_PRESETS as p}
                <button
                  class="preset-chip"
                  class:selected={settings.bgColor === p.bg && settings.accentColor === p.accent}
                  onclick={() => saveSettingsNow({ ...settings, bgColor: p.bg, accentColor: p.accent })}
                >
                  <span class="swatch" style="background:{p.bg};border-color:{p.accent}">
                    <span class="swatch-dot" style="background:{p.accent}"></span>
                  </span>
                  {p.name}
                </button>
              {/each}
            </div>
            <div class="color-inputs">
              <label>
                Arka Plan
                <input
                  type="color"
                  value={settings.bgColor}
                  oninput={(e) => saveSettingsNow({ ...settings, bgColor: (e.target as HTMLInputElement).value })}
                />
              </label>
              <label>
                Vurgu Rengi
                <input
                  type="color"
                  value={settings.accentColor}
                  oninput={(e) => saveSettingsNow({ ...settings, accentColor: (e.target as HTMLInputElement).value })}
                />
              </label>
            </div>
          </div>

          <div class="setting-card">
            <h3>Ses ve İnternet Tasarrufu</h3>
            <div class="setting-row">
              <div>
                <div class="s-label">Ses Kalitesi</div>
                <div class="s-sub">Düşük kalite daha az internet harcar</div>
              </div>
              <div class="seg-group">
                {#each [
                  { id: "low", label: "Veri Tasarrufu" },
                  { id: "normal", label: "Normal" },
                  { id: "high", label: "Yüksek" },
                ] as q}
                  <button
                    class="seg-btn"
                    class:active={settings.audioQuality === q.id}
                    onclick={() => saveSettingsNow({ ...settings, audioQuality: q.id })}
                  >
                    {q.label}
                  </button>
                {/each}
              </div>
            </div>
            <div class="setting-row">
              <div>
                <div class="s-label">Görsel Veri Tasarrufu</div>
                <div class="s-sub">Albüm kapaklarını daha hafif boyutta indirir</div>
              </div>
              <input
                type="checkbox"
                class="toggle"
                checked={settings.dataSaver}
                onchange={(e) => saveSettingsNow({ ...settings, dataSaver: (e.target as HTMLInputElement).checked })}
              />
            </div>
          </div>

          <div class="setting-card">
            <h3>Discord ve Sistem</h3>
            <div class="setting-row">
              <div>
                <div class="s-label">Discord'da Etkinliği Göster</div>
                <div class="s-sub">Giriş yapmadan doğrudan Discord'a bağlanır</div>
              </div>
              <input
                type="checkbox"
                class="toggle"
                checked={settings.discordRpc}
                onchange={(e) => saveSettingsNow({ ...settings, discordRpc: (e.target as HTMLInputElement).checked })}
              />
            </div>
            <div class="setting-row">
              <div>
                <div class="s-label">Kapatınca Sistem Tepsisine Küçült</div>
                <div class="s-sub">Arka planda müzik çalmaya devam eder</div>
              </div>
              <input
                type="checkbox"
                class="toggle"
                checked={settings.minimizeToTray}
                onchange={(e) =>
                  saveSettingsNow({ ...settings, minimizeToTray: (e.target as HTMLInputElement).checked })}
              />
            </div>
            <div class="setting-row">
              <div>
                <div class="s-label">Güncellemeleri Otomatik Kontrol Et</div>
                <div class="s-sub">Chester Music v3.0.0</div>
              </div>
              <input
                type="checkbox"
                class="toggle"
                checked={settings.autoUpdateCheck}
                onchange={(e) =>
                  saveSettingsNow({ ...settings, autoUpdateCheck: (e.target as HTMLInputElement).checked })}
              />
            </div>
          </div>
        </div>
      {/if}
    </main>

    <!-- RIGHT PANEL (Queue / Lyrics) -->
    {#if rightPanel !== "none"}
      <aside class="right-panel">
        <div class="rp-header">
          <span>{rightPanel === "queue" ? "Sıradaki Şarkılar" : "Şarkı Sözleri"}</span>
          <button class="icon-btn small" onclick={() => (rightPanel = "none")}><X size={16} /></button>
        </div>

        {#if rightPanel === "queue"}
          <div class="rp-list">
            {#each queue as track, i}
              <button
                class="rp-track"
                class:active={i === queueIndex}
                onclick={() => playTrack(track, queue, i)}
              >
                <img src={track.thumbnail} alt="" class="rp-art" />
                <div class="rp-meta">
                  <div class="truncate rp-title">{track.title}</div>
                  <div class="truncate rp-artist">{track.artist}</div>
                </div>
              </button>
            {/each}
          </div>
        {:else}
          <div class="lyrics-box">
            {#if lyricsLoading}
              <div class="muted-state">Şarkı sözleri aranıyor...</div>
            {:else if lyrics?.plain}
              <pre class="lyrics-text">{lyrics.plain}</pre>
            {:else}
              <div class="muted-state">Bu şarkı için söz bulunamadı.</div>
            {/if}
          </div>
        {/if}
      </aside>
    {/if}
  </div>

  <!-- BOTTOM PLAYER BAR -->
  <footer class="player-bar">
    <div class="pb-left">
      {#if currentTrack}
        <img src={currentTrack.thumbnail} alt="" class="pb-art" />
        <div class="pb-info">
          <div class="truncate pb-title">{currentTrack.title}</div>
          <div class="truncate pb-artist">{currentTrack.artist}</div>
        </div>
        <button
          class="like-mini"
          class:liked={likedSet.has(currentTrack.id)}
          onclick={() => toggleLikeTrack(currentTrack!)}
        >
          <Heart size={16} fill={likedSet.has(currentTrack.id) ? "currentColor" : "none"} />
        </button>
      {:else}
        <div class="pb-empty">Bir şarkı seç ve dinlemeye başla</div>
      {/if}
    </div>

    <div class="pb-center">
      <div class="pb-controls">
        <button class="ctrl-btn" class:active={shuffle} onclick={() => (shuffle = !shuffle)} title="Karıştır">
          <Shuffle size={16} />
        </button>
        <button class="ctrl-btn" onclick={playPrev} title="Önceki"><SkipBack size={18} fill="currentColor" /></button>
        <button class="play-circle" onclick={togglePlay} title="Oynat / Duraklat">
          {#if isPlaying}<Pause size={18} fill="currentColor" />{:else}<Play size={18} fill="currentColor" />{/if}
        </button>
        <button class="ctrl-btn" onclick={playNext} title="Sonraki"><SkipForward size={18} fill="currentColor" /></button>
        <button
          class="ctrl-btn"
          class:active={repeat !== "off"}
          onclick={() => (repeat = repeat === "off" ? "all" : repeat === "all" ? "one" : "off")}
          title="Tekrarla"
        >
          {#if repeat === "one"}<Repeat1 size={16} />{:else}<Repeat size={16} />{/if}
        </button>
      </div>

      <div class="progress-row">
        <span class="time">{formatTime(currentTime)}</span>
        <input
          type="range"
          class="seek-bar"
          min="0"
          max={duration || 1}
          step="0.5"
          value={currentTime}
          oninput={(e) => {
            const v = parseFloat((e.target as HTMLInputElement).value);
            audioEl.currentTime = v;
            currentTime = v;
          }}
        />
        <span class="time">{formatTime(duration)}</span>
      </div>
    </div>

    <div class="pb-right">
      <button
        class="ctrl-btn"
        class:active={rightPanel === "lyrics"}
        onclick={() => {
          rightPanel = rightPanel === "lyrics" ? "none" : "lyrics";
          if (rightPanel === "lyrics" && currentTrack) loadLyrics(currentTrack);
        }}
        title="Şarkı Sözleri"
      >
        <Mic2 size={17} />
      </button>
      <button
        class="ctrl-btn"
        class:active={rightPanel === "queue"}
        onclick={() => (rightPanel = rightPanel === "queue" ? "none" : "queue")}
        title="Sıra"
      >
        <ListMusic size={17} />
      </button>
      <button class="ctrl-btn" onclick={openDeviceModal} title="Mobil Kumanda">
        <Smartphone size={17} />
      </button>
      <button
        class="ctrl-btn"
        onclick={() => {
          muted = !muted;
          audioEl.volume = muted ? 0 : volume;
        }}
      >
        {#if muted || volume === 0}<VolumeX size={17} />{:else}<Volume2 size={17} />{/if}
      </button>
      <input
        type="range"
        class="vol-bar"
        min="0"
        max="1"
        step="0.02"
        value={muted ? 0 : volume}
        oninput={(e) => {
          volume = parseFloat((e.target as HTMLInputElement).value);
          muted = false;
          audioEl.volume = volume;
        }}
      />
    </div>
  </footer>
</div>

<!-- CONTEXT MENU -->
{#if ctxMenu}
  <div class="ctx-menu" style="left:{ctxMenu.x}px;top:{ctxMenu.y}px" onclick={(e) => e.stopPropagation()}>
    <button onclick={() => { playTrack(ctxMenu!.track); ctxMenu = null; }}>Hemen Çal</button>
    <button onclick={() => { addToQueue(ctxMenu!.track, true); ctxMenu = null; }}>Sonraki Çal</button>
    <button onclick={() => { addToQueue(ctxMenu!.track, false); ctxMenu = null; }}>Sıraya Ekle</button>
    <button onclick={() => { toggleLikeTrack(ctxMenu!.track); ctxMenu = null; }}>
      {likedSet.has(ctxMenu.track.id) ? "Beğeniyi Kaldır" : "Beğenilenlere Ekle"}
    </button>
    {#if playlists.length > 0}
      <div class="ctx-sep"></div>
      {#each playlists.slice(0, 5) as pl}
        <button
          onclick={async () => {
            await api.addTracksToPlaylist(pl.id, [ctxMenu!.track]);
            playlists = await api.getPlaylists();
            showToast(`"${pl.name}" listesine eklendi`);
            ctxMenu = null;
          }}
        >
          + {pl.name}
        </button>
      {/each}
    {/if}
  </div>
{/if}

<!-- IMPORT / CREATE PLAYLIST MODAL -->
{#if showImportModal}
  <div class="modal-backdrop" onclick={() => (showImportModal = false)}>
    <div class="modal" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Çalma Listesi Ekle</h3>
        <button class="icon-btn small" onclick={() => (showImportModal = false)}><X size={16} /></button>
      </div>

      <div class="modal-sec">
        <label class="m-label">YouTube veya Spotify Linkinden İçe Aktar</label>
        <div class="m-row">
          <input
            type="text"
            placeholder="https://open.spotify.com/playlist/... veya youtube.com/playlist?list=..."
            bind:value={importUrl}
          />
          <button class="accent-btn" disabled={importLoading} onclick={handleImportPlaylist}>
            {importLoading ? "Aktarılıyor..." : "İçe Aktar"}
          </button>
        </div>
        {#if importError}<div class="err">{importError}</div>{/if}
      </div>

      <div class="modal-sec">
        <label class="m-label">Veya Yeni Boş Liste Oluştur</label>
        <div class="m-row">
          <input type="text" placeholder="Liste adı..." bind:value={newPlaylistName} />
          <button class="ghost-btn" onclick={handleCreatePlaylist}>Oluştur</button>
        </div>
      </div>
    </div>
  </div>
{/if}

<!-- DEVICE LINK QR MODAL -->
{#if showDeviceModal}
  <div class="modal-backdrop" onclick={() => (showDeviceModal = false)}>
    <div class="modal qr-modal" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Mobil ile Eşleştir</h3>
        <button class="icon-btn small" onclick={() => (showDeviceModal = false)}><X size={16} /></button>
      </div>
      {#if deviceInfo}
        <p class="qr-desc">Telefonundan kamerayla QR kodu okut — aynı Wi-Fi üzerinden anında kontrol et.</p>
        <div class="qr-box">{@html deviceInfo.qrSvg}</div>
        <div class="qr-url">{deviceInfo.url}</div>
        <div class="qr-status">Bağlı cihaz: {deviceInfo.connectedClients}</div>
      {:else}
        <div class="muted-state">Yerel sunucu başlatılıyor...</div>
      {/if}
    </div>
  </div>
{/if}

{#if toast}
  <div class="toast">{toast}</div>
{/if}

<style>
  .shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--bg);
  }

  .topbar {
    height: 52px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 10px 0 14px;
    border-bottom: 1px solid var(--border);
    gap: 12px;
    flex-shrink: 0;
  }
  .topbar-left, .topbar-right {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .search-wrap {
    flex: 1;
    max-width: 460px;
    display: flex;
    align-items: center;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 99px;
    padding: 0 14px;
    height: 36px;
    gap: 8px;
  }
  .search-wrap:focus-within {
    border-color: var(--accent);
  }
  .search-wrap input {
    flex: 1;
    background: transparent;
    border: none;
    outline: none;
    font-size: 13.5px;
  }
  .clear-btn { color: var(--text-muted); display: flex; }

  .icon-btn {
    width: 34px;
    height: 34px;
    border-radius: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    transition: background 0.12s, color 0.12s;
  }
  .icon-btn:hover, .icon-btn.active {
    background: var(--surface-2);
    color: var(--text);
  }
  .icon-btn.small { width: 28px; height: 28px; }

  .update-pill {
    display: flex;
    align-items: center;
    gap: 5px;
    background: var(--accent-dim);
    color: var(--accent);
    padding: 5px 10px;
    border-radius: 99px;
    font-size: 12px;
    font-weight: 600;
  }

  .win-controls {
    display: flex;
    margin-left: 6px;
  }
  .win-btn {
    width: 36px;
    height: 32px;
    border-radius: 6px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }
  .win-btn:hover { background: var(--surface-2); color: var(--text); }
  .win-btn.close:hover { background: #dc2626; color: #fff; }

  .body-grid {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  .sidebar {
    width: 232px;
    background: var(--surface);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    padding: 12px 10px;
    flex-shrink: 0;
    transition: width 0.15s ease;
  }
  .sidebar.collapsed { width: 66px; align-items: center; }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px 14px;
  }
  .brand-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 10px var(--accent);
    flex-shrink: 0;
  }
  .brand-name { font-weight: 700; font-size: 15px; letter-spacing: -0.02em; }

  .nav-list { display: flex; flex-direction: column; gap: 4px; width: 100%; }
  .nav-item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    border-radius: 8px;
    color: var(--text-muted);
    font-weight: 500;
    width: 100%;
  }
  .nav-item:hover { background: var(--surface-2); color: var(--text); }
  .nav-item.active { background: var(--accent-dim); color: var(--accent); }
  .nav-item .count { margin-left: auto; font-size: 12px; opacity: 0.7; }

  .sidebar-divider { height: 1px; background: var(--border); margin: 12px 4px; width: calc(100% - 8px); }

  .lib-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 8px 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-subtle);
    text-transform: uppercase;
    letter-spacing: 0.05em;
    width: 100%;
  }

  .playlist-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
  }
  .pl-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-radius: 8px;
    text-align: left;
    width: 100%;
  }
  .pl-item:hover { background: var(--surface-2); }
  .pl-item.active { background: var(--surface-hover); }
  .pl-thumb {
    width: 36px;
    height: 36px;
    border-radius: 6px;
    object-fit: cover;
    flex-shrink: 0;
    background: var(--surface-2);
  }
  .pl-thumb.placeholder { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); }
  .pl-meta { min-width: 0; }
  .pl-name { font-size: 13.5px; font-weight: 500; }
  .pl-sub { font-size: 11.5px; color: var(--text-subtle); }

  .main-view {
    flex: 1;
    overflow-y: auto;
    min-width: 0;
  }
  .page { padding: 24px 28px 40px; max-width: 1320px; }
  .greeting, .page-title { font-size: 26px; font-weight: 700; letter-spacing: -0.02em; margin-bottom: 18px; }

  .quick-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 10px;
    margin-bottom: 28px;
  }
  .quick-card {
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
    padding-right: 12px;
    cursor: pointer;
    position: relative;
    transition: background 0.12s;
  }
  .quick-card:hover { background: var(--surface-hover); }
  .quick-img { width: 52px; height: 52px; object-fit: cover; flex-shrink: 0; }
  .quick-title { font-weight: 600; font-size: 13.5px; flex: 1; }
  .quick-play {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--accent);
    color: #0a0b0d;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transition: opacity 0.12s;
  }
  .quick-card:hover .quick-play { opacity: 1; }

  .shelf { margin-bottom: 28px; }
  .shelf h2 { font-size: 18px; font-weight: 700; margin-bottom: 14px; }
  .card-row {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(156px, 1fr));
    gap: 16px;
  }
  .music-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px;
    cursor: pointer;
    transition: background 0.14s;
  }
  .music-card:hover { background: var(--surface-hover); }
  .card-art-wrap { position: relative; margin-bottom: 10px; }
  .card-art { width: 100%; aspect-ratio: 1; border-radius: 8px; object-fit: cover; display: block; background: var(--surface-2); }
  .card-play {
    position: absolute;
    right: 8px;
    bottom: 8px;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--accent);
    color: #0a0b0d;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transform: translateY(4px);
    transition: opacity 0.14s, transform 0.14s;
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.45);
  }
  .music-card:hover .card-play { opacity: 1; transform: translateY(0); }
  .card-title { font-weight: 600; font-size: 13.5px; margin-bottom: 3px; }
  .card-sub { font-size: 12px; color: var(--text-muted); }

  .hero { display: flex; align-items: flex-end; gap: 22px; margin-bottom: 24px; }
  .hero-art { width: 164px; height: 164px; border-radius: 12px; object-fit: cover; flex-shrink: 0; }
  .liked-hero {
    background: linear-gradient(135deg, var(--accent), #272213);
    color: #0a0b0d;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .hero-tag { font-size: 11px; font-weight: 700; letter-spacing: 0.08em; color: var(--accent); }
  .hero-info h1 { font-size: 32px; font-weight: 800; margin: 4px 0 6px; }
  .hero-info p { color: var(--text-muted); margin-bottom: 14px; }
  .hero-btns { display: flex; gap: 10px; }
  .primary-play {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    background: var(--accent);
    color: #0a0b0d;
    font-weight: 700;
    padding: 10px 22px;
    border-radius: 99px;
  }
  .ghost-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    padding: 9px 16px;
    border-radius: 99px;
    font-size: 13px;
  }

  .track-table { display: flex; flex-direction: column; }
  .track-head, .track-row {
    display: grid;
    grid-template-columns: 36px 1fr 220px 84px;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
  }
  .track-head {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-subtle);
    border-bottom: 1px solid var(--border);
    margin-bottom: 4px;
  }
  .track-head .right { text-align: right; }
  .track-row {
    border-radius: 8px;
    cursor: pointer;
    transition: background 0.1s;
  }
  .track-row:hover { background: var(--surface-2); }
  .track-row.playing .row-title { color: var(--accent); }
  .idx { color: var(--text-subtle); font-size: 13px; }
  .track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .row-art { width: 40px; height: 40px; border-radius: 6px; object-fit: cover; flex-shrink: 0; background: var(--surface-2); }
  .track-text { min-width: 0; }
  .row-title { font-weight: 500; font-size: 14px; }
  .row-artist { font-size: 12.5px; color: var(--text-muted); }
  .row-album { font-size: 13px; color: var(--text-muted); }
  .row-actions { display: flex; align-items: center; justify-content: flex-end; gap: 10px; }
  .row-dur { font-size: 12.5px; color: var(--text-subtle); font-variant-numeric: tabular-nums; }
  .like-mini { color: var(--text-subtle); display: flex; }
  .like-mini.liked { color: var(--accent); }

  .right-panel {
    width: 300px;
    background: var(--surface);
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }
  .rp-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 16px;
    font-weight: 600;
    border-bottom: 1px solid var(--border);
  }
  .rp-list { flex: 1; overflow-y: auto; padding: 8px; display: flex; flex-direction: column; gap: 2px; }
  .rp-track {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-radius: 8px;
    text-align: left;
    width: 100%;
  }
  .rp-track:hover { background: var(--surface-2); }
  .rp-track.active { background: var(--accent-dim); }
  .rp-art { width: 38px; height: 38px; border-radius: 6px; object-fit: cover; flex-shrink: 0; }
  .rp-meta { min-width: 0; }
  .rp-title { font-size: 13px; font-weight: 500; }
  .rp-artist { font-size: 11.5px; color: var(--text-muted); }

  .lyrics-box { flex: 1; overflow-y: auto; padding: 18px; }
  .lyrics-text {
    white-space: pre-wrap;
    font-family: inherit;
    font-size: 14.5px;
    line-height: 1.7;
    color: var(--text);
  }

  .player-bar {
    height: 76px;
    background: var(--surface);
    border-top: 1px solid var(--border);
    display: grid;
    grid-template-columns: 1fr 1.3fr 1fr;
    align-items: center;
    padding: 0 18px;
    gap: 16px;
    flex-shrink: 0;
  }
  .pb-left { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .pb-art { width: 48px; height: 48px; border-radius: 8px; object-fit: cover; flex-shrink: 0; }
  .pb-info { min-width: 0; }
  .pb-title { font-weight: 600; font-size: 13.5px; }
  .pb-artist { font-size: 12px; color: var(--text-muted); }
  .pb-empty { font-size: 13px; color: var(--text-subtle); }

  .pb-center { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .pb-controls { display: flex; align-items: center; gap: 14px; }
  .ctrl-btn { color: var(--text-muted); display: flex; align-items: center; justify-content: center; padding: 4px; }
  .ctrl-btn:hover, .ctrl-btn.active { color: var(--accent); }
  .play-circle {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    background: var(--accent);
    color: #0a0b0d;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .progress-row { display: flex; align-items: center; gap: 10px; width: 100%; max-width: 500px; }
  .time { font-size: 11px; color: var(--text-subtle); font-variant-numeric: tabular-nums; min-width: 32px; }
  .seek-bar, .vol-bar { accent-color: var(--accent); height: 4px; cursor: pointer; }
  .seek-bar { flex: 1; }
  .vol-bar { width: 90px; }

  .pb-right { display: flex; align-items: center; justify-content: flex-end; gap: 10px; }

  .settings-page { max-width: 720px; }
  .setting-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 18px 20px;
    margin-bottom: 16px;
  }
  .setting-card h3 { font-size: 14px; font-weight: 700; color: var(--accent); margin-bottom: 14px; }
  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 0;
    border-top: 1px solid var(--border);
  }
  .setting-row:first-of-type { border-top: none; padding-top: 0; }
  .s-label { font-weight: 500; font-size: 14px; }
  .s-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .preset-row { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 14px; }
  .preset-chip {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: 99px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: 12.5px;
  }
  .preset-chip.selected { border-color: var(--accent); }
  .swatch { width: 16px; height: 16px; border-radius: 50%; border: 2px solid; display: flex; align-items: center; justify-content: center; }
  .swatch-dot { width: 6px; height: 6px; border-radius: 50%; }
  .color-inputs { display: flex; gap: 18px; }
  .color-inputs label { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--text-muted); }
  .seg-group { display: flex; background: var(--surface-2); padding: 3px; border-radius: 8px; gap: 2px; }
  .seg-btn { padding: 6px 12px; border-radius: 6px; font-size: 12.5px; color: var(--text-muted); }
  .seg-btn.active { background: var(--accent); color: #0a0b0d; font-weight: 600; }
  .toggle { width: 18px; height: 18px; accent-color: var(--accent); cursor: pointer; }

  .ctx-menu {
    position: fixed;
    z-index: 999;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 6px;
    min-width: 196px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.55);
    display: flex;
    flex-direction: column;
  }
  .ctx-menu button {
    text-align: left;
    padding: 8px 10px;
    border-radius: 6px;
    font-size: 13px;
  }
  .ctx-menu button:hover { background: var(--surface-hover); color: var(--accent); }
  .ctx-sep { height: 1px; background: var(--border); margin: 4px 0; }

  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.65);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
  }
  .modal {
    width: 480px;
    max-width: 92vw;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 20px;
  }
  .qr-modal { width: 360px; text-align: center; }
  .modal-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 16px; }
  .modal-sec { margin-bottom: 16px; }
  .m-label { display: block; font-size: 12.5px; color: var(--text-muted); margin-bottom: 8px; }
  .m-row { display: flex; gap: 8px; }
  .m-row input {
    flex: 1;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 9px 12px;
    outline: none;
  }
  .accent-btn {
    background: var(--accent);
    color: #0a0b0d;
    font-weight: 700;
    padding: 9px 16px;
    border-radius: 8px;
    white-space: nowrap;
  }
  .err { color: #f87171; font-size: 12px; margin-top: 6px; }
  .qr-desc { font-size: 13px; color: var(--text-muted); margin-bottom: 14px; }
  .qr-box { background: #fff; padding: 12px; border-radius: 12px; display: inline-block; margin-bottom: 10px; }
  .qr-url { font-size: 12px; color: var(--accent); font-family: monospace; margin-bottom: 4px; }
  .qr-status { font-size: 12px; color: var(--text-muted); }

  .muted-state { color: var(--text-muted); padding: 24px 0; font-size: 14px; }
  .toast {
    position: fixed;
    bottom: 92px;
    left: 50%;
    transform: translateX(-50%);
    background: var(--surface-2);
    border: 1px solid var(--accent);
    color: var(--text);
    padding: 9px 18px;
    border-radius: 99px;
    font-size: 13px;
    z-index: 1200;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5);
  }
</style>
