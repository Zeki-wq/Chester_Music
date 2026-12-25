<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    enable as enableAutostart,
    disable as disableAutostart,
    isEnabled as isAutostartEnabled,
  } from "@tauri-apps/plugin-autostart";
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
    PanelLeftClose,
    PanelLeftOpen,
    Minus,
    Square,
    X,
    Trash2,
    Check,
    Music,
    Download,
    MoreHorizontal,
    Maximize2,
    Minimize2,
    RefreshCw,
    HardDriveDownload,
    TrendingUp,
    Sparkles,
    ChevronLeft,
    ChevronRight,
    Disc3,
    User,
    Library,
    Link2,
    Laptop,
  } from "lucide-svelte";
  import { api, formatBytes, formatListenTime, formatTime, parseLrc, sampleArtworkTint } from "./api";
  import type {
    AppSettings,
    ArtistProfile,
    ConnectDevice,
    ConnectStatus,
    DownloadedTrack,
    HomeCard,
    HomeSection,
    ImportProgress,
    ListeningStats,
    LyricsResult,
    Playlist,
    ProfileImportPreview,
    RemoteCollection,
    SearchResults,
    Track,
    UpdateCheckResult,
  } from "./types";

  type View =
    | { type: "home" }
    | { type: "discover" }
    | { type: "library" }
    | { type: "search" }
    | { type: "liked" }
    | { type: "downloads" }
    | { type: "profile" }
    | { type: "artist"; id: string; name: string }
    | {
        type: "playlist";
        id: string;
        name: string;
        thumbnail: string;
        isLocal: boolean;
        kind?: "album" | "playlist";
        year?: string;
        artistName?: string | null;
        artistId?: string | null;
      }
    | { type: "settings" };

  let platform = $state<string>("windows");
  let isMobile = $derived(platform === "android" || platform === "ios");

  let view = $state<View>({ type: "home" });
  let navBack = $state<View[]>([]);
  let navForward = $state<View[]>([]);

  function navigate(next: View) {
    navBack = [...navBack.slice(-24), view];
    navForward = [];
    view = next;
  }

  function goBack() {
    if (navBack.length === 0) return;
    const prev = navBack[navBack.length - 1];
    navBack = navBack.slice(0, -1);
    navForward = [view, ...navForward];
    view = prev;
  }

  function goForward() {
    if (navForward.length === 0) return;
    const next = navForward[0];
    navForward = navForward.slice(1);
    navBack = [...navBack, view];
    view = next;
  }

  let discoverTab = $state<"top50" | "new" | "recommended">("top50");
  let searchTab = $state<"all" | "songs" | "artists" | "albums" | "playlists">("all");
  let libraryFilter = $state<"all" | "playlists" | "liked" | "downloads">("all");
  let recentSearches = $state<string[]>([]);
  let chartTracks = $state<Track[]>([]);
  let newReleaseSections = $state<HomeSection[]>([]);
  let recommendedTracks = $state<Track[]>([]);
  let discoverLoading = $state(false);
  let discoverLoaded = $state(false);

  let sidebarCollapsed = $state(false);
  let rightPanel = $state<"none" | "queue" | "lyrics">("none");
  let nowPlayingExpanded = $state(false);
  let npTab = $state<"cover" | "lyrics" | "queue">("cover");
  let activeMood = $state("Tümü");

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
    eqEnabled: false,
    eqPreset: "flat",
    eqBands: [0, 0, 0, 0, 0],
    deviceName: "",
    profileName: "",
    profileAvatar: "",
  });

  // Local Listening Stats & Profile (100% on-device SQLite)
  let statsPeriod = $state<"month" | "year" | "all">("month");
  let listeningStats = $state<ListeningStats | null>(null);
  let statsLoading = $state(false);
  let avatarInputEl: HTMLInputElement | undefined;
  let statTrack: Track | null = null;
  let statAccumSec = 0;
  let statLastTick = 0;

  function flushPlayStat() {
    if (statTrack && statAccumSec >= 15) {
      const t = statTrack;
      const sec = Math.round(statAccumSec);
      api.recordPlayStat(t, sec).catch(() => {});
    }
    statTrack = null;
    statAccumSec = 0;
    statLastTick = 0;
  }

  async function loadStats(period: "month" | "year" | "all" = statsPeriod) {
    statsPeriod = period;
    statsLoading = true;
    try {
      listeningStats = await api.getListeningStats(period);
    } catch {
      listeningStats = null;
    } finally {
      statsLoading = false;
    }
  }

  function openProfileView() {
    flushPlayStat();
    navigate({ type: "profile" });
    loadStats(statsPeriod);
  }

  function formatPeakHourLabel(hour: number): string {
    const hh = `${hour < 10 ? "0" : ""}${hour}:00`;
    if (hour >= 22 || hour < 5) return `Gece (${hh})`;
    if (hour < 12) return `Sabah (${hh})`;
    if (hour < 18) return `Öğleden Sonra (${hh})`;
    return `Akşam (${hh})`;
  }

  function handleAvatarFile(e: Event) {
    const input = e.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const img = new Image();
      img.onload = () => {
        const size = 180;
        const canvas = document.createElement("canvas");
        canvas.width = size;
        canvas.height = size;
        const ctx = canvas.getContext("2d");
        if (!ctx) return;
        const side = Math.min(img.width, img.height);
        const sx = (img.width - side) / 2;
        const sy = (img.height - side) / 2;
        ctx.drawImage(img, sx, sy, side, side, 0, 0, size, size);
        const dataUrl = canvas.toDataURL("image/jpeg", 0.82);
        saveSettingsNow({ ...settings, profileAvatar: dataUrl });
        showToast("Profil fotoğrafı güncellendi");
      };
      img.src = String(reader.result);
    };
    reader.readAsDataURL(file);
    input.value = "";
  }

  function notifyAndroidMedia(clear = false) {
    const bridge = (window as any).ChesterAndroid;
    if (!bridge) return;
    if (clear || !currentTrack) {
      try {
        bridge.clearMedia();
      } catch {}
      return;
    }
    try {
      bridge.updateMedia(
        currentTrack.title || "",
        currentTrack.artist || "",
        currentTrack.album || "Chester Music",
        currentTrack.thumbnail || "",
        Boolean(isPlaying),
        Math.round((duration || currentTrack.durationSec || 0) * 1000),
        Math.round((currentTime || 0) * 1000)
      );
    } catch {}
  }

  let homeSections = $state<HomeSection[]>([]);
  let homeLoading = $state(true);
  let history = $state<Track[]>([]);
  let likedTracks = $state<Track[]>([]);
  let downloads = $state<DownloadedTrack[]>([]);
  let downloadingIds = $state<Set<string>>(new Set());
  let playlists = $state<Playlist[]>([]);

  let searchInputEl: HTMLInputElement | undefined;
  let searchQuery = $state("");
  let searchRes = $state<SearchResults>({
    topTrack: null,
    topArtist: null,
    tracks: [],
    artists: [],
    albums: [],
    playlists: [],
  });
  let searchLoading = $state(false);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  let moodTracks = $state<Track[]>([]);
  let moodPlaylists = $state<HomeCard[]>([]);
  let moodAlbums = $state<HomeCard[]>([]);
  let moodLoading = $state(false);
  let homeRecommended = $state<Track[]>([]);
  let homeTopPreview = $state<Track[]>([]);

  let artistProfile = $state<ArtistProfile | null>(null);
  let artistLoading = $state(false);

  let activePlaylistTracks = $state<Track[]>([]);
  let playlistLoading = $state(false);

  // Audio & Web Audio Equalizer
  let audioEl: HTMLAudioElement;
  let audioCtx: AudioContext | null = null;
  let eqFilters: BiquadFilterNode[] = [];
  const EQ_FREQS = [60, 230, 910, 3600, 14000];
  const EQ_LABELS = ["60Hz", "230Hz", "910Hz", "3.6kHz", "14kHz"];
  const EQ_PRESETS: Record<string, { label: string; bands: number[] }> = {
    flat: { label: "Düz", bands: [0, 0, 0, 0, 0] },
    bass: { label: "Bas Güçlü", bands: [6, 4, 0, 1, 2] },
    vocal: { label: "Vokal", bands: [-2, 1, 4, 3, 1] },
    rock: { label: "Rock", bands: [4, 2, -1, 3, 5] },
    electronic: { label: "Elektronik", bands: [5, 3, 0, 2, 5] },
    acoustic: { label: "Akustik", bands: [2, 1, 2, 3, 2] },
  };

  let queue = $state<Track[]>([]);
  let queueIndex = $state(-1);
  let userQueuedCount = $state(0);
  let isPlaying = $state(false);
  let isBuffering = $state(false);
  let currentTime = $state(0);
  let duration = $state(0);
  let volume = $state(0.8);
  let muted = $state(false);
  let shuffle = $state(false);
  let repeat = $state<"off" | "all" | "one">("off");

  let streamRetryCount = 0;
  let streamUseWebm = false;
  let lastGoodTime = 0;
  let pendingSeekSec = 0;
  let lastStateSyncAt = 0;

  let currentTrack = $derived(queueIndex >= 0 && queueIndex < queue.length ? queue[queueIndex] : null);
  let likedSet = $derived(new Set(likedTracks.map((t) => t.id)));
  let downloadedSet = $derived(new Set(downloads.map((d) => d.track.id)));
  let totalDownloadBytes = $derived(downloads.reduce((acc, d) => acc + d.fileSize, 0));

  // Chester Connect (Spotify Connect style bidirectional control & library sync)
  let connectStatus = $state<ConnectStatus | null>(null);
  let connectedPeers = $derived(connectStatus?.peers.filter((p) => p.connected) ?? []);
  let activeRemotePeer = $derived(!isPlaying ? (connectedPeers.find((p) => p.isPlaying) ?? null) : null);
  let controllingRemote = $derived(activeRemotePeer !== null && !isPlaying);

  let displayTrack = $derived(controllingRemote ? activeRemotePeer!.currentTrack : currentTrack);
  let displayPlaying = $derived(controllingRemote ? activeRemotePeer!.isPlaying : isPlaying);
  let displayTime = $derived(controllingRemote ? activeRemotePeer!.positionSec : currentTime);
  let displayDuration = $derived(
    controllingRemote
      ? activeRemotePeer!.durationSec || activeRemotePeer!.currentTrack?.durationSec || 0
      : duration
  );
  let displayVolume = $derived(controllingRemote ? activeRemotePeer!.volume : muted ? 0 : volume);

  let seekPct = $derived(displayDuration > 0 ? Math.min(100, (displayTime / displayDuration) * 100) : 0);
  let volPct = $derived(Math.min(100, Math.max(0, displayVolume * 100)));

  // Artwork ambient tinting
  let npTint = $state<string | null>(null);
  let pageTint = $state<string | null>(null);

  $effect(() => {
    const thumb = displayTrack?.thumbnail;
    sampleArtworkTint(thumb).then((t) => (npTint = t));
  });

  $effect(() => {
    const thumb =
      view.type === "artist"
        ? artistProfile?.thumbnail
        : view.type === "playlist"
          ? view.thumbnail
          : null;
    if (!thumb) {
      pageTint = null;
    } else {
      sampleArtworkTint(thumb).then((t) => (pageTint = t));
    }
  });

  // Lyrics
  let lyrics = $state<LyricsResult | null>(null);
  let lyricsLoading = $state(false);
  let parsedSyncedLyrics = $derived(lyrics?.synced ? parseLrc(lyrics.synced) : []);
  let activeLyricIdx = $derived.by(() => {
    if (parsedSyncedLyrics.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < parsedSyncedLyrics.length; i++) {
      if (parsedSyncedLyrics[i].time <= currentTime + 0.25) idx = i;
      else break;
    }
    return idx;
  });

  // Modals & menus
  let showImportModal = $state(false);
  let importTab = $state<"playlist" | "profile" | "new">("playlist");
  let importUrl = $state("");
  let importLoading = $state(false);
  let importError = $state("");
  let importProgress = $state<ImportProgress | null>(null);
  let profileUrl = $state("");
  let profileLoading = $state(false);
  let profilePreview = $state<ProfileImportPreview | null>(null);
  let selectedProfileIds = $state<Set<string>>(new Set());
  let newPlaylistName = $state("");

  let showConnectModal = $state(false);
  let showManualConnect = $state(false);
  let manualAddress = $state("");
  let connectingManual = $state(false);

  let updateInfo = $state<UpdateCheckResult | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);

  let toast = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let ctxMenu = $state<{ x: number; y: number; track: Track } | null>(null);

  interface MoodDef {
    id: string;
    label: string;
    query: string;
    desc: string;
    tint: string;
    featured?: boolean;
  }

  const MOODS: MoodDef[] = [
    { id: "Tümü", label: "Tümü", query: "", desc: "", tint: "#C9A227" },
    { id: "Enerjik", label: "Enerjik", query: "enerjik motivasyon hit müzik", desc: "Günü yükselten yüksek tempolu seçkiler", tint: "#D97706", featured: true },
    { id: "Gece Sürüşü", label: "Gece Sürüşü", query: "night drive synthwave türkçe gece sürüşü", desc: "Gece yollarına yakışan atmosferik ritimler", tint: "#4F46E5", featured: true },
    { id: "Odaklan", label: "Odaklan", query: "focus deep work instrumental lo-fi", desc: "Çalışırken ve kod yazarken dikkat dağıtmayan sesler", tint: "#0D9488", featured: true },
    { id: "Antrenman", label: "Antrenman", query: "gym workout phonk trap enerji", desc: "Spor ve yüksek tempo için sert beat'ler", tint: "#DC2626", featured: true },
    { id: "Rahatla", label: "Rahatla", query: "chill acoustic sakin rahatlatıcı müzik", desc: "Günün yorgunluğunu atan yumuşak melodiler", tint: "#059669", featured: true },
    { id: "Hüzünlü", label: "Hüzünlü", query: "türkçe duygusal slow hüzünlü şarkılar", desc: "Derin ve duygusal Türkçe slow parçalar", tint: "#6366F1", featured: true },
    { id: "Türkçe Rap", label: "Türkçe Rap", query: "türkçe rap trap yeni hitler", desc: "Güncel Türkçe Rap ve Hip-Hop sahnesi", tint: "#B45309", featured: true },
    { id: "90'lar", label: "90'lar Türkçe", query: "90lar türkçe pop nostalji klasikler", desc: "Unutulmayan 90'lar Türkçe pop klasikleri", tint: "#BE185D", featured: true },
    { id: "Türkçe Pop", label: "Türkçe Pop", query: "türkçe pop 2025 2026 hit şarkılar", desc: "En güncel Türkçe Pop hitleri", tint: "#CA8A04" },
    { id: "Anadolu Rock", label: "Anadolu Rock", query: "türkçe rock anadolu rock klasikleri", desc: "Efsane ve modern Türkçe Rock seçkisi", tint: "#9A3412" },
    { id: "Arabesk", label: "Arabesk", query: "arabesk damar en sevilen şarkılar", desc: "Klasik ve modern arabesk parçalar", tint: "#7C2D12" },
    { id: "Lo-Fi", label: "Lo-Fi", query: "lofi hip hop beats chill study", desc: "Sakin Lo-Fi beat'ler", tint: "#0F766E" },
    { id: "Elektronik", label: "Elektronik / Phonk", query: "electronic house phonk club mix", desc: "Elektronik, House ve Phonk seçkileri", tint: "#4338CA" },
    { id: "Parti", label: "Parti", query: "party club dance hits 2025", desc: "Ortamı hareketlendiren dans ve parti hitleri", tint: "#DB2777" },
    { id: "Yabancı Hit", label: "Yabancı Hit", query: "global top hits pop english 2025", desc: "Dünya listelerindeki en popüler yabancı parçalar", tint: "#2563EB" },
  ];

  let activeMoodDef = $derived(MOODS.find((m) => m.id === activeMood) ?? MOODS[0]);

  const THEME_PRESETS = [
    { name: "Obsidyen & Altın", bg: "#0A0B0D", accent: "#C9A227" },
    { name: "Saf Siyah & Zümrüt", bg: "#060807", accent: "#1DB954" },
    { name: "Gece Mavisi & Buz", bg: "#090D16", accent: "#38BDF8" },
    { name: "Koyu Bordo & Gül", bg: "#10090C", accent: "#F43F5E" },
  ];

  function getGreeting(): string {
    const h = new Date().getHours();
    if (h < 6) return "İyi geceler";
    if (h < 12) return "Günaydın";
    if (h < 18) return "İyi günler";
    return "İyi akşamlar";
  }

  function showToast(msg: string) {
    toast = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 2800);
  }

  function applyTheme(s: AppSettings) {
    const root = document.documentElement;
    root.style.setProperty("--bg", s.bgColor);
    root.style.setProperty("--accent", s.accentColor);
    root.style.setProperty("--accent-dim", `${s.accentColor}26`);
  }

  function initEqualizer() {
    if (audioCtx || !audioEl) return;
    try {
      audioCtx = new AudioContext();
      const source = audioCtx.createMediaElementSource(audioEl);
      let prev: AudioNode = source;
      eqFilters = EQ_FREQS.map((freq, idx) => {
        const f = audioCtx!.createBiquadFilter();
        f.type = idx === 0 ? "lowshelf" : idx === EQ_FREQS.length - 1 ? "highshelf" : "peaking";
        f.frequency.value = freq;
        f.Q.value = 1.0;
        f.gain.value = settings.eqEnabled ? settings.eqBands[idx] ?? 0 : 0;
        prev.connect(f);
        prev = f;
        return f;
      });
      prev.connect(audioCtx.destination);
    } catch {}
  }

  function applyEqualizer(s: AppSettings) {
    if (eqFilters.length === 0) return;
    eqFilters.forEach((f, idx) => {
      f.gain.value = s.eqEnabled ? s.eqBands[idx] ?? 0 : 0;
    });
  }

  async function toggleAutoStart(enabled: boolean) {
    if (isMobile) return;
    try {
      if (enabled) await enableAutostart();
      else await disableAutostart();
      await saveSettingsNow({ ...settings, autoStart: enabled });
      showToast(enabled ? "Otomatik başlatma açıldı" : "Otomatik başlatma kapatıldı");
    } catch {
      showToast("Otomatik başlatma değiştirilemedi");
    }
  }

  async function saveSettingsNow(next: AppSettings) {
    settings = next;
    applyTheme(next);
    applyEqualizer(next);
    try {
      await api.saveSettings(next);
    } catch {}
  }

  async function ensureServerPort(): Promise<number> {
    if (serverPort > 0) return serverPort;
    for (let i = 0; i < 25; i++) {
      try {
        serverPort = await api.getServerPort();
        return serverPort;
      } catch {
        await new Promise((r) => setTimeout(r, 150));
      }
    }
    return 0;
  }

  async function playTrack(
    track: Track,
    newQueue?: Track[],
    startIndex = 0,
    preserveUserQueue = false,
    startAtSec = 0,
    autoPlay = true
  ) {
    const port = await ensureServerPort();
    if (!port) {
      showToast("Hazırlanıyor...");
      return;
    }

    if (settings.eqEnabled) {
      initEqualizer();
      if (audioCtx && audioCtx.state === "suspended") {
        audioCtx.resume().catch(() => {});
      }
    }

    if (newQueue) {
      queue = [...newQueue];
      queueIndex = startIndex;
      if (!preserveUserQueue) userQueuedCount = 0;
    } else {
      const existing = queue.findIndex((t) => t.id === track.id);
      if (existing >= 0) {
        queueIndex = existing;
      } else {
        queue = [track, ...queue];
        queueIndex = 0;
        userQueuedCount = 0;
      }
    }

    const active = queue[queueIndex];
    if (!active) return;

    flushPlayStat();
    statTrack = active;
    statAccumSec = 0;
    statLastTick = startAtSec;

    streamRetryCount = 0;
    streamUseWebm = false;
    lastGoodTime = startAtSec;
    pendingSeekSec = startAtSec;

    isBuffering = true;
    currentTime = startAtSec;
    duration = active.durationSec || 0;

    const url = `http://127.0.0.1:${port}/stream/${encodeURIComponent(active.id)}?quality=${encodeURIComponent(settings.audioQuality)}`;
    audioEl.src = url;
    audioEl.load();
    audioEl.volume = muted ? 0 : volume;
    if (autoPlay) {
      audioEl.play().catch((err) => {
        if (err?.name === "AbortError") return;
        isBuffering = false;
        handleAudioError();
      });
    } else {
      isBuffering = false;
      isPlaying = false;
    }

    api.recordHistory(active).then(async () => {
      history = await api.getHistory();
    });

    if (rightPanel === "lyrics" || nowPlayingExpanded) {
      loadLyrics(active);
    }

    if (queue.length <= 1) {
      api
        .getRadioQueue(active.id)
        .then((radio) => {
          if (radio.length > 0 && queue.length <= 1) {
            queue = [...queue, ...radio.slice(0, 15)];
          }
        })
        .catch(() => {});
    }

    updateMediaSession(active);
    syncState();
  }

  function stopLocalPlayback() {
    flushPlayStat();
    if (!audioEl) return;
    audioEl.pause();
    audioEl.removeAttribute("src");
    audioEl.load();
    isPlaying = false;
    isBuffering = false;
    currentTime = 0;
    duration = 0;
    lastGoodTime = 0;
    pendingSeekSec = 0;
    queue = [];
    queueIndex = -1;
    userQueuedCount = 0;
    notifyAndroidMedia(true);
    syncState();
  }

  function handleAudioError() {
    if (!currentTrack || !serverPort) return;
    const resumeAt = Math.max(lastGoodTime, audioEl?.currentTime || 0);
    if (streamRetryCount === 0) {
      streamRetryCount = 1;
      pendingSeekSec = resumeAt;
      isBuffering = true;
      const url = `http://127.0.0.1:${serverPort}/stream/${encodeURIComponent(currentTrack.id)}?quality=${encodeURIComponent(settings.audioQuality)}&_r=1`;
      audioEl.src = url;
      audioEl.load();
      audioEl.play().catch(() => {});
      return;
    }
    if (streamRetryCount === 1 && !streamUseWebm) {
      streamRetryCount = 2;
      streamUseWebm = true;
      pendingSeekSec = resumeAt;
      isBuffering = true;
      const url = `http://127.0.0.1:${serverPort}/stream/${encodeURIComponent(currentTrack.id)}?quality=${encodeURIComponent(settings.audioQuality)}&format=webm&_r=2`;
      audioEl.src = url;
      audioEl.load();
      audioEl.play().catch(() => {});
      return;
    }
    isBuffering = false;
    isPlaying = false;
    showToast("Şarkı şu an çalınamıyor");
  }

  function togglePlay() {
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "toggle" }).catch(() => {});
      return;
    }
    if (!currentTrack) return;
    if (audioCtx && audioCtx.state === "suspended") {
      audioCtx.resume().catch(() => {});
    }
    if (audioEl.paused) {
      audioEl.play().catch(() => {});
    } else {
      audioEl.pause();
    }
  }

  function playNext() {
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "next" }).catch(() => {});
      return;
    }
    if (queue.length === 0) return;
    if (repeat === "one") {
      audioEl.currentTime = 0;
      audioEl.play().catch(() => {});
      return;
    }
    let nextIdx = queueIndex + 1;
    if (userQueuedCount > 0) {
      userQueuedCount = Math.max(0, userQueuedCount - 1);
    } else if (shuffle && queue.length > 1) {
      nextIdx = Math.floor(Math.random() * queue.length);
    }
    if (nextIdx >= queue.length) {
      if (repeat === "all") nextIdx = 0;
      else return;
    }
    playTrack(queue[nextIdx], queue, nextIdx, true);
  }

  function playPrev() {
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "prev" }).catch(() => {});
      return;
    }
    if (queue.length === 0) return;
    if (currentTime > 3) {
      audioEl.currentTime = 0;
      return;
    }
    const prevIdx = queueIndex > 0 ? queueIndex - 1 : queue.length - 1;
    playTrack(queue[prevIdx], queue, prevIdx, true);
  }

  function seekTo(sec: number) {
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "seek", value: sec }).catch(() => {});
      return;
    }
    if (!audioEl || !currentTrack) return;
    audioEl.currentTime = sec;
    currentTime = sec;
    lastGoodTime = sec;
    syncState();
  }

  function setVolumeLevel(val: number) {
    const clamped = Math.max(0, Math.min(1, val));
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "volume", value: clamped }).catch(() => {});
      return;
    }
    volume = clamped;
    muted = false;
    if (audioEl) audioEl.volume = clamped;
    syncState();
  }

  function toggleMute() {
    if (controllingRemote && activeRemotePeer) {
      const next = activeRemotePeer.volume > 0 ? 0 : 0.8;
      api.sendPeerCommand(activeRemotePeer.id, { type: "volume", value: next }).catch(() => {});
      return;
    }
    muted = !muted;
    if (audioEl) audioEl.volume = muted ? 0 : volume;
    syncState();
  }

  async function handoffToPeer(peer: ConnectDevice) {
    if (!currentTrack) {
      showToast("Önce bir şarkı başlat");
      return;
    }
    const snapPos = audioEl?.currentTime || currentTime;
    const snapQueue = queue.slice(0, 30);
    const snapIdx = Math.max(0, queueIndex);
    try {
      await api.sendPeerCommand(peer.id, {
        type: "handoff",
        track: currentTrack,
        queue: snapQueue,
        queueIndex: snapIdx,
        positionSec: snapPos,
        isPlaying: true,
        volume,
      });
      if (audioEl) audioEl.pause();
      isPlaying = false;
      syncState();
      showConnectModal = false;
      showToast(`${peer.name} cihazına aktarıldı`);
    } catch {
      showToast("Cihaza aktarılamadı");
    }
  }

  async function pullPlaybackHere(peer: ConnectDevice) {
    if (!peer.currentTrack) return;
    const track = peer.currentTrack;
    const pos = peer.positionSec || 0;
    await api.sendPeerCommand(peer.id, { type: "stop" }).catch(() => {});
    showConnectModal = false;
    await playTrack(track, [track], 0, false, pos, true);
    showToast("Bu cihazda çalınıyor");
  }

  async function stopRemoteDevice(peer: ConnectDevice) {
    try {
      await api.sendPeerCommand(peer.id, { type: "stop" });
      showToast(`${peer.name} durduruldu`);
    } catch {
      showToast("Komut gönderilemedi");
    }
  }

  async function refreshConnectStatus() {
    try {
      connectStatus = await api.getConnectStatus();
    } catch {}
  }

  async function handleManualConnect() {
    if (!manualAddress.trim()) return;
    connectingManual = true;
    try {
      await api.connectPeerAddress(manualAddress.trim());
      manualAddress = "";
      showToast("Cihaza bağlanılıyor...");
      setTimeout(refreshConnectStatus, 1200);
    } catch (e: any) {
      showToast(String(e));
    } finally {
      connectingManual = false;
    }
  }

  function addToQueue(track: Track, next = false) {
    if (queue.length === 0 || queueIndex < 0) {
      playTrack(track, [track], 0);
      showToast(`Çalınıyor: ${track.title}`);
      return;
    }
    const copy = [...queue];
    if (next) {
      copy.splice(queueIndex + 1, 0, track);
      userQueuedCount += 1;
      queue = copy;
      showToast(`Sonraki çalınacak: ${track.title}`);
    } else {
      const insertAt = Math.min(copy.length, queueIndex + 1 + userQueuedCount);
      copy.splice(insertAt, 0, track);
      userQueuedCount += 1;
      queue = copy;
      showToast(`Sıraya eklendi: ${track.title}`);
    }
    syncState();
  }

  function moveQueueItem(from: number, to: number) {
    if (to < 0 || to >= queue.length) return;
    const copy = [...queue];
    const [item] = copy.splice(from, 1);
    copy.splice(to, 0, item);
    queue = copy;
    if (queueIndex === from) queueIndex = to;
    else if (from < queueIndex && to >= queueIndex) queueIndex -= 1;
    else if (from > queueIndex && to <= queueIndex) queueIndex += 1;
    syncState();
  }

  function removeFromQueue(idx: number) {
    const copy = [...queue];
    copy.splice(idx, 1);
    queue = copy;
    if (idx < queueIndex) queueIndex -= 1;
    else if (idx === queueIndex && queue.length > 0) {
      queueIndex = Math.min(queueIndex, queue.length - 1);
    } else if (queue.length === 0) {
      queueIndex = -1;
    }
  }

  async function toggleLikeTrack(track: Track) {
    const liked = await api.toggleLike(track);
    likedTracks = await api.getLikedTracks();
    showToast(liked ? "Beğenilenlere eklendi" : "Beğenilenlerden çıkarıldı");
  }

  async function handleDownloadTrack(track: Track) {
    if (downloadedSet.has(track.id)) {
      showToast("Bu şarkı zaten indirildi");
      return;
    }
    if (downloadingIds.has(track.id)) return;
    downloadingIds = new Set([...downloadingIds, track.id]);
    showToast(`İndiriliyor: ${track.title}`);
    try {
      await api.downloadTrack(track);
      downloads = await api.getDownloads();
      showToast(`İndirildi: ${track.title}`);
    } catch (e: any) {
      showToast(`İndirme hatası: ${e}`);
    } finally {
      const next = new Set(downloadingIds);
      next.delete(track.id);
      downloadingIds = next;
    }
  }

  async function handleDeleteDownload(videoId: string) {
    await api.deleteDownload(videoId);
    downloads = await api.getDownloads();
    showToast("İndirilenlerden kaldırıldı");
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
    notifyAndroidMedia(!currentTrack);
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

  function saveRecentSearch(q: string) {
    const clean = q.trim();
    if (clean.length < 2) return;
    recentSearches = [clean, ...recentSearches.filter((x) => x.toLowerCase() !== clean.toLowerCase())].slice(0, 8);
    try {
      localStorage.setItem("chester_recent_searches", JSON.stringify(recentSearches));
    } catch {}
  }

  function removeRecentSearch(q: string) {
    recentSearches = recentSearches.filter((x) => x !== q);
    try {
      localStorage.setItem("chester_recent_searches", JSON.stringify(recentSearches));
    } catch {}
  }

  function runSearch(q: string) {
    searchQuery = q;
    onSearchInput(true);
  }

  function onSearchInput(immediate = false) {
    if (searchTimer) clearTimeout(searchTimer);
    if (!searchQuery.trim()) {
      searchRes = { topTrack: null, topArtist: null, tracks: [], artists: [], albums: [], playlists: [] };
      return;
    }
    if (view.type !== "search") navigate({ type: "search" });
    searchTab = "all";
    const delay = immediate ? 0 : 280;
    searchTimer = setTimeout(async () => {
      searchLoading = true;
      try {
        searchRes = await api.searchMusic(searchQuery);
        if (searchRes.tracks.length > 0 || searchRes.artists.length > 0) {
          saveRecentSearch(searchQuery);
        }
      } catch {
        searchRes = { topTrack: null, topArtist: null, tracks: [], artists: [], albums: [], playlists: [] };
      } finally {
        searchLoading = false;
      }
    }, delay);
  }

  async function openArtistById(artistId: string, fallbackName = "Sanatçı") {
    nowPlayingExpanded = false;
    navigate({ type: "artist", id: artistId, name: fallbackName });
    artistLoading = true;
    artistProfile = null;
    try {
      artistProfile = await api.getArtist(artistId);
    } catch {
      showToast("Sanatçı profili yüklenemedi");
    } finally {
      artistLoading = false;
    }
  }

  async function openArtistFromTrack(track: { artist: string; artistId?: string | null }) {
    if (track.artistId) {
      openArtistById(track.artistId, track.artist);
      return;
    }
    const cleanName = track.artist.split(/[,&•·]/)[0].trim();
    if (!cleanName || cleanName === "Bilinmeyen Sanatçı") return;
    showToast(`${cleanName} profili açılıyor...`);
    try {
      const id = await api.findArtistId(cleanName);
      openArtistById(id, cleanName);
    } catch {
      showToast("Sanatçı profili bulunamadı");
    }
  }

  async function openDiscover(tab: "top50" | "new" | "recommended" = "top50") {
    navigate({ type: "discover" });
    discoverTab = tab;
    if (discoverLoaded) return;
    discoverLoading = true;
    try {
      const [chartsRes, newRes] = await Promise.all([
        api.getCharts().catch(() => [[], []] as [Track[], HomeSection[]]),
        api.getNewReleases().catch(() => [] as HomeSection[]),
      ]);
      chartTracks = chartsRes[0];
      newReleaseSections = newRes;

      const seedId = history[0]?.id || chartTracks[0]?.id;
      if (seedId) {
        recommendedTracks = await api.getRadioQueue(seedId).catch(() => []);
      }
      discoverLoaded = true;
    } finally {
      discoverLoading = false;
    }
  }

  async function selectMood(moodId: string) {
    activeMood = moodId;
    if (view.type !== "home") navigate({ type: "home" });
    if (moodId === "Tümü") {
      moodTracks = [];
      moodPlaylists = [];
      moodAlbums = [];
      return;
    }
    const def = MOODS.find((m) => m.id === moodId);
    if (!def) return;
    moodLoading = true;
    moodTracks = [];
    moodPlaylists = [];
    moodAlbums = [];
    try {
      const res = await api.searchMusic(def.query);
      moodTracks = res.tracks;
      moodPlaylists = res.playlists;
      moodAlbums = res.albums;
    } catch {
      showToast("Kategori yüklenemedi");
    } finally {
      moodLoading = false;
    }
  }

  async function openPlaylist(pl: {
    id: string;
    name: string;
    thumbnail: string;
    isLocal: boolean;
    kind?: "album" | "playlist";
  }) {
    nowPlayingExpanded = false;
    navigate({ type: "playlist", ...pl });
    playlistLoading = true;
    activePlaylistTracks = [];
    try {
      if (pl.isLocal) {
        activePlaylistTracks = await api.getPlaylistTracks(pl.id);
      } else {
        const col: RemoteCollection = await api.getCollection(pl.id);
        activePlaylistTracks = col.tracks;
        view = {
          type: "playlist",
          id: pl.id,
          name: col.title || pl.name,
          thumbnail: col.thumbnail || pl.thumbnail,
          isLocal: false,
          kind: col.kind === "album" ? "album" : "playlist",
          year: col.year,
          artistName: col.artistName,
          artistId: col.artistId,
        };
      }
    } catch {
      showToast("Liste yüklenemedi");
    } finally {
      playlistLoading = false;
    }
  }

  async function openCard(card: HomeCard) {
    if (card.kind === "artist" || card.id.startsWith("UC")) {
      openArtistById(card.id, card.title);
    } else if (card.kind === "track") {
      playTrack({
        id: card.id,
        title: card.title,
        artist: card.subtitle,
        album: "",
        durationSec: 0,
        thumbnail: card.thumbnail,
      });
    } else {
      openPlaylist({
        id: card.id,
        name: card.title,
        thumbnail: card.thumbnail,
        isLocal: false,
        kind: card.kind === "album" || card.id.startsWith("MPREb_") ? "album" : "playlist",
      });
    }
  }

  async function handleImportPlaylist() {
    const trimmed = importUrl.trim();
    if (!trimmed) return;
    // If user pasted a profile URL into the playlist tab, seamlessly switch to Profile tab & preview it!
    if (
      (trimmed.includes("spotify.com/user/") && !trimmed.includes("/playlist/")) ||
      ((trimmed.includes("youtube.com/@") || trimmed.includes("youtube.com/channel/")) && !trimmed.includes("list="))
    ) {
      importTab = "profile";
      profileUrl = trimmed;
      await handlePreviewProfile();
      return;
    }

    importLoading = true;
    importError = "";
    importProgress = { current: 0, total: 0, stage: "Liste hazırlanıyor..." };
    try {
      const pl = await api.importPlaylistUrl(trimmed);
      playlists = await api.getPlaylists();
      importUrl = "";
      importProgress = null;
      showImportModal = false;
      showToast(`"${pl.name}" eklendi (${pl.trackCount} şarkı)`);
      openPlaylist(pl);
    } catch (e: any) {
      importError = String(e);
    } finally {
      importLoading = false;
      importProgress = null;
    }
  }

  async function handlePreviewProfile() {
    if (!profileUrl.trim()) return;
    profileLoading = true;
    importError = "";
    profilePreview = null;
    try {
      const res = await api.previewProfileUrl(profileUrl.trim());
      profilePreview = res;
      selectedProfileIds = new Set(res.playlists.map((p) => p.id));
    } catch (e: any) {
      importError = String(e);
    } finally {
      profileLoading = false;
    }
  }

  async function handleImportSelectedProfilePlaylists() {
    if (!profilePreview) return;
    const chosen = profilePreview.playlists.filter((p) => selectedProfileIds.has(p.id));
    if (chosen.length === 0) return;
    importLoading = true;
    importError = "";
    let importedCount = 0;
    try {
      for (let i = 0; i < chosen.length; i++) {
        importProgress = {
          current: i,
          total: chosen.length,
          stage: `${chosen[i].title} aktarılıyor (${i + 1}/${chosen.length})...`,
        };
        try {
          await api.importPlaylistUrl(chosen[i].url);
          importedCount++;
        } catch {}
      }
      playlists = await api.getPlaylists();
      profilePreview = null;
      profileUrl = "";
      showImportModal = false;
      showToast(importedCount > 0 ? `${importedCount} çalma listesi eklendi` : "Listeler aktarılamadı");
    } finally {
      importLoading = false;
      importProgress = null;
    }
  }

  function openImportModal(tab: "playlist" | "profile" | "new" = "playlist") {
    importTab = tab;
    importError = "";
    showImportModal = true;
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

  async function openConnectModal() {
    showConnectModal = true;
    showManualConnect = false;
    await refreshConnectStatus();
  }

  async function handleCheckUpdates(manual = false) {
    checkingUpdate = true;
    try {
      const res = await api.checkUpdates();
      updateInfo = res;
      if (manual) {
        showToast(res.hasUpdate ? `Yeni sürüm mevcut: v${res.latestVersion}` : "Chester Music güncel");
      }
    } catch {
      if (manual) showToast("Güncelleme kontrol edilemedi");
    } finally {
      checkingUpdate = false;
    }
  }

  async function handleInstallUpdate() {
    if (!updateInfo) return;
    if (platform === "windows" && updateInfo.downloadUrl) {
      installingUpdate = true;
      showToast("Güncelleme indiriliyor...");
      try {
        await api.downloadAndInstallUpdate(updateInfo.downloadUrl);
        showToast("Kurulum başlatıldı");
      } catch {
        openUrl(updateInfo.releaseUrl);
      } finally {
        installingUpdate = false;
      }
    } else {
      openUrl(updateInfo.downloadUrl || updateInfo.releaseUrl);
    }
  }

  function openContextMenu(e: MouseEvent, track: Track) {
    e.preventDefault();
    e.stopPropagation();
    const x = Math.min(e.clientX, window.innerWidth - 230);
    const y = Math.min(e.clientY, window.innerHeight - 310);
    ctxMenu = { x, y, track };
  }

  function handleWindowAction(action: "min" | "max" | "close") {
    if (isMobile) return;
    const win = getCurrentWindow();
    if (action === "min") win.minimize();
    else if (action === "max") win.toggleMaximize();
    else win.close();
  }

  onMount(async () => {
    window.addEventListener("click", () => (ctxMenu = null));
    window.addEventListener("beforeunload", () => flushPlayStat());

    // Native Android Notification Shade & Lock Screen Media Controls callback
    (window as any).__chesterNativeMedia = (action: string, value?: number) => {
      if (action === "play") {
        if (audioEl && currentTrack) audioEl.play().catch(() => {});
      } else if (action === "pause") {
        if (audioEl) audioEl.pause();
      } else if (action === "toggle") {
        togglePlay();
      } else if (action === "next") {
        playNext();
      } else if (action === "prev") {
        playPrev();
      } else if (action === "seek" && typeof value === "number" && value >= 0) {
        seekTo(value);
      } else if (action === "stop") {
        stopLocalPlayback();
      }
    };
    window.addEventListener("keydown", (e) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchInputEl?.focus();
        return;
      }
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      if (e.code === "Space") {
        e.preventDefault();
        togglePlay();
      } else if (e.code === "ArrowRight" && currentTrack) {
        audioEl.currentTime = Math.min(duration, audioEl.currentTime + 5);
      } else if (e.code === "ArrowLeft" && currentTrack) {
        audioEl.currentTime = Math.max(0, audioEl.currentTime - 5);
      }
    });

    try {
      const savedRecent = localStorage.getItem("chester_recent_searches");
      if (savedRecent) recentSearches = JSON.parse(savedRecent);
    } catch {}

    try {
      platform = await api.getPlatform();
    } catch {
      platform = /Android|iPhone|iPad/i.test(navigator.userAgent) ? "android" : "windows";
    }

    const loadedSettings = await api.getSettings();
    if (!isMobile) {
      try {
        loadedSettings.autoStart = await isAutostartEnabled();
      } catch {}
    }
    settings = loadedSettings;
    volume = loadedSettings.volume ?? 0.8;
    applyTheme(loadedSettings);

    await ensureServerPort();
    refreshConnectStatus();

    const [liked, hist, pls, dls] = await Promise.all([
      api.getLikedTracks(),
      api.getHistory(),
      api.getPlaylists(),
      api.getDownloads(),
    ]);
    likedTracks = liked;
    history = hist;
    playlists = pls;
    downloads = dls;

    api
      .getHome()
      .then((sections) => (homeSections = sections))
      .catch(() => {})
      .finally(() => (homeLoading = false));

    api
      .getCharts()
      .then(([tracks]) => {
        homeTopPreview = tracks.slice(0, 10);
        const seed = hist[0]?.id || liked[0]?.id || tracks[0]?.id;
        if (seed) {
          api
            .getRadioQueue(seed)
            .then((rec) => (homeRecommended = rec.slice(0, 12)))
            .catch(() => {});
        }
      })
      .catch(() => {});

    listen<ConnectStatus>("connect-status-changed", (event) => {
      connectStatus = event.payload;
    });

    listen<ImportProgress>("import-progress", (event) => {
      importProgress = event.payload;
    });

    listen("library-synced", async () => {
      const [nl, nh, np] = await Promise.all([
        api.getLikedTracks(),
        api.getHistory(),
        api.getPlaylists(),
      ]);
      likedTracks = nl;
      history = nh;
      playlists = np;
      if (view.type === "playlist" && view.isLocal) {
        activePlaylistTracks = await api.getPlaylistTracks(view.id);
      }
    });

    listen<any>("remote-command", (event) => {
      const cmd = event.payload;
      if (!cmd) return;
      if (cmd.type === "toggle") {
        if (audioEl && currentTrack) {
          if (audioEl.paused) audioEl.play().catch(() => {});
          else audioEl.pause();
        }
      } else if (cmd.type === "play") {
        if (audioEl && currentTrack) audioEl.play().catch(() => {});
      } else if (cmd.type === "pause") {
        if (audioEl) audioEl.pause();
      } else if (cmd.type === "stop") {
        stopLocalPlayback();
      } else if (cmd.type === "next") {
        if (queue.length > 0) {
          let nextIdx = queueIndex + 1;
          if (nextIdx >= queue.length) nextIdx = 0;
          playTrack(queue[nextIdx], queue, nextIdx, true);
        }
      } else if (cmd.type === "prev") {
        if (queue.length > 0) {
          const prevIdx = queueIndex > 0 ? queueIndex - 1 : queue.length - 1;
          playTrack(queue[prevIdx], queue, prevIdx, true);
        }
      } else if (cmd.type === "seek" && typeof cmd.value === "number") {
        if (audioEl && currentTrack) {
          audioEl.currentTime = cmd.value;
          currentTime = cmd.value;
          lastGoodTime = cmd.value;
          syncState();
        }
      } else if (cmd.type === "volume" && typeof cmd.value === "number") {
        volume = Math.max(0, Math.min(1, cmd.value));
        muted = false;
        if (audioEl) audioEl.volume = volume;
        syncState();
      } else if (cmd.type === "handoff" && cmd.track) {
        const qList: Track[] = Array.isArray(cmd.queue) && cmd.queue.length > 0 ? cmd.queue : [cmd.track];
        const idx = typeof cmd.queueIndex === "number" && cmd.queueIndex < qList.length ? cmd.queueIndex : 0;
        const pos = typeof cmd.positionSec === "number" ? cmd.positionSec : 0;
        if (typeof cmd.volume === "number") {
          volume = Math.max(0, Math.min(1, cmd.volume));
        }
        playTrack(cmd.track, qList, idx, false, pos, cmd.isPlaying !== false);
      }
    });

    if (loadedSettings.autoUpdateCheck) {
      handleCheckUpdates(false);
    }
  });
</script>

<audio
  bind:this={audioEl}
  preload="auto"
  crossorigin={settings.eqEnabled ? "anonymous" : undefined}
  onloadedmetadata={() => {
    if (pendingSeekSec > 0 && Number.isFinite(audioEl.duration) && pendingSeekSec < audioEl.duration) {
      audioEl.currentTime = pendingSeekSec;
    }
    pendingSeekSec = 0;
  }}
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
  onerror={handleAudioError}
  ontimeupdate={() => {
    currentTime = audioEl.currentTime || 0;
    if (currentTime > 0.5) lastGoodTime = currentTime;
    if (Number.isFinite(audioEl.duration) && audioEl.duration > 0) {
      duration = audioEl.duration;
    }
    if (isPlaying && currentTrack) {
      if (statTrack?.id !== currentTrack.id) {
        flushPlayStat();
        statTrack = currentTrack;
        statAccumSec = 0;
        statLastTick = currentTime;
      } else {
        const dt = currentTime - statLastTick;
        if (dt > 0 && dt < 2.5) statAccumSec += dt;
        statLastTick = currentTime;
      }
    }
    const now = Date.now();
    if (isPlaying && now - lastStateSyncAt > 3000) {
      lastStateSyncAt = now;
      syncState();
    }
  }}
  onended={() => {
    flushPlayStat();
    playNext();
  }}
></audio>

<div class="shell" class:mobile-app={isMobile}>
  <!-- TOP BAR (Desktop vs Native Mobile Header) -->
  {#if isMobile}
    <header class="mobile-header">
      <div class="mh-left">
        {#if view.type === "home" || view.type === "search" || view.type === "library"}
          <img src="/logo.png" alt="Chester" class="brand-logo" />
          <span class="mh-title">
            {view.type === "home" ? getGreeting() : view.type === "search" ? "Ara" : "Kitaplığın"}
          </span>
        {:else}
          <button class="icon-btn" onclick={goBack} title="Geri">
            <ChevronLeft size={22} />
          </button>
          <span class="mh-title truncate">
            {view.type === "artist"
              ? view.name
              : view.type === "playlist"
                ? view.name
                : view.type === "liked"
                  ? "Beğenilenler"
                  : view.type === "downloads"
                    ? "İndirilenler"
                    : view.type === "profile"
                      ? "Profil & Özet"
                      : view.type === "discover"
                        ? "Listeler & Keşfet"
                        : "Ayarlar"}
          </span>
        {/if}
      </div>
      <div class="mh-right">
        <button
          class="connect-chip-sm"
          class:online={connectedPeers.length > 0}
          onclick={openConnectModal}
          title="Cihazlar"
        >
          {#if connectedPeers.length > 0}<span class="live-dot"></span>{/if}
          <Laptop size={17} />
        </button>
        {#if view.type === "library"}
          <button class="icon-btn" onclick={() => openImportModal("playlist")} title="İçe Aktar / Yeni Liste">
            <Plus size={20} />
          </button>
        {/if}
        {#if view.type !== "profile"}
          <button class="avatar-mini-btn" onclick={openProfileView} title="Profil ve Dinleme Özeti">
            {#if settings.profileAvatar}
              <img src={settings.profileAvatar} alt="" class="avatar-mini-img" />
            {:else}
              <User size={16} />
            {/if}
          </button>
        {/if}
        {#if view.type !== "settings"}
          <button class="icon-btn" onclick={() => navigate({ type: "settings" })} title="Ayarlar">
            <Settings size={20} />
          </button>
        {/if}
      </div>
    </header>
  {:else}
    <header class="topbar" data-tauri-drag-region>
      <div class="topbar-left">
        <button class="icon-btn" onclick={() => (sidebarCollapsed = !sidebarCollapsed)} title="Kenar Çubuğu">
          {#if sidebarCollapsed}<PanelLeftOpen size={18} />{:else}<PanelLeftClose size={18} />{/if}
        </button>
        <button class="icon-btn" onclick={goBack} disabled={navBack.length === 0} title="Geri">
          <ChevronLeft size={18} />
        </button>
        <button class="icon-btn" onclick={goForward} disabled={navForward.length === 0} title="İleri">
          <ChevronRight size={18} />
        </button>
        <button class="icon-btn" class:active={view.type === "home"} onclick={() => navigate({ type: "home" })} title="Ana Sayfa">
          <Home size={18} />
        </button>
      </div>

      <div class="search-wrap">
        <Search size={16} />
        <input
          bind:this={searchInputEl}
          type="text"
          placeholder="Şarkı, sanatçı veya albüm ara... (Ctrl+F)"
          bind:value={searchQuery}
          oninput={() => onSearchInput(false)}
          onkeydown={(e) => e.key === "Enter" && onSearchInput(true)}
        />
        {#if searchQuery}
          <button
            class="clear-btn"
            onclick={() => {
              searchQuery = "";
              searchRes = { topTrack: null, topArtist: null, tracks: [], artists: [], albums: [], playlists: [] };
            }}
          >
            <X size={14} />
          </button>
        {/if}
      </div>

      <div class="topbar-right">
        {#if updateInfo?.hasUpdate}
          <button class="update-pill" onclick={handleInstallUpdate} disabled={installingUpdate}>
            <Download size={13} /> {installingUpdate ? "İndiriliyor..." : `v${updateInfo.latestVersion}`}
          </button>
        {/if}
        {#if connectedPeers.length > 0}
          <button class="connect-pill" onclick={openConnectModal} title="Bağlı Cihazlar">
            <span class="live-dot"></span>
            <span class="truncate">{connectedPeers[0].name}</span>
          </button>
        {:else}
          <button class="icon-btn" onclick={openConnectModal} title="Cihazlar">
            <Smartphone size={18} />
          </button>
        {/if}
        <button class="icon-btn" class:active={view.type === "settings"} onclick={() => navigate({ type: "settings" })} title="Ayarlar">
          <Settings size={18} />
        </button>
        <div class="win-controls">
          <button class="win-btn" onclick={() => handleWindowAction("min")} title="Küçült"><Minus size={14} /></button>
          <button class="win-btn" onclick={() => handleWindowAction("max")} title="Büyüt"><Square size={12} /></button>
          <button class="win-btn close" onclick={() => handleWindowAction("close")} title="Kapat"><X size={15} /></button>
        </div>
      </div>
    </header>
  {/if}

  <!-- BODY -->
  <div class="body-grid">
    <!-- LEFT SIDEBAR (Desktop only) -->
    {#if !isMobile}
      <aside class="sidebar" class:collapsed={sidebarCollapsed}>
        <div class="brand">
          <img src="/logo.png" alt="Chester" class="brand-logo" />
          {#if !sidebarCollapsed}
            <span class="brand-name">Chester Music</span>
          {/if}
        </div>

        <nav class="nav-list">
          <button class="nav-item" class:active={view.type === "home"} onclick={() => navigate({ type: "home" })}>
            <Home size={18} />
            {#if !sidebarCollapsed}<span>Ana Sayfa</span>{/if}
          </button>
          <button class="nav-item" class:active={view.type === "search"} onclick={() => navigate({ type: "search" })}>
            <Search size={18} />
            {#if !sidebarCollapsed}<span>Ara & Keşfet</span>{/if}
          </button>
          <button class="nav-item" class:active={view.type === "liked"} onclick={() => navigate({ type: "liked" })}>
            <Heart size={18} />
            {#if !sidebarCollapsed}<span>Beğenilenler</span><span class="count">{likedTracks.length}</span>{/if}
          </button>
          <button class="nav-item" class:active={view.type === "downloads"} onclick={() => navigate({ type: "downloads" })}>
            <HardDriveDownload size={18} />
            {#if !sidebarCollapsed}<span>İndirilenler</span><span class="count">{downloads.length}</span>{/if}
          </button>
        </nav>

        <div class="sidebar-divider"></div>

        <button
          class="sidebar-import-btn"
          class:collapsed={sidebarCollapsed}
          onclick={() => openImportModal("playlist")}
          title="Linkten Çalma Listesi İçe Aktar"
        >
          <Link2 size={15} />
          {#if !sidebarCollapsed}<span>İçe Aktar</span>{/if}
        </button>

        <div class="lib-header">
          {#if !sidebarCollapsed}<span>Çalma Listeleri</span>{/if}
          <button class="icon-btn small" onclick={() => openImportModal("new")} title="Yeni Çalma Listesi">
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

        <div class="sidebar-divider"></div>

        <button
          class="sidebar-profile-btn"
          class:active={view.type === "profile"}
          class:collapsed={sidebarCollapsed}
          onclick={openProfileView}
          title="Profil ve Dinleme Özeti"
        >
          {#if settings.profileAvatar}
            <img src={settings.profileAvatar} alt="" class="sp-avatar" />
          {:else}
            <div class="sp-avatar placeholder"><User size={16} /></div>
          {/if}
          {#if !sidebarCollapsed}
            <div class="sp-meta">
              <div class="truncate sp-name">{settings.profileName || "Profilim"}</div>
              <div class="sp-sub">Dinleme Özeti</div>
            </div>
          {/if}
        </button>
      </aside>
    {/if}

    <!-- MAIN CONTENT -->
    <main class="main-view">
      {#if view.type === "home"}
        <div class="page ambient-top">
          <div class="home-header">
            {#if !isMobile}<h1 class="greeting">{getGreeting()}</h1>{/if}
            <div class="mood-bar">
              {#each MOODS as m}
                <button class="mood-chip" class:active={activeMood === m.id} onclick={() => selectMood(m.id)}>
                  {m.label}
                </button>
              {/each}
            </div>
          </div>

          {#if activeMood !== "Tümü"}
            <div class="mood-banner" style="--mood-tint: {activeMoodDef.tint}">
              <div>
                <span class="hero-tag">RUH HALİ & TÜR</span>
                <h2>{activeMoodDef.label}</h2>
                <p>{activeMoodDef.desc}</p>
              </div>
              <div class="hero-btns">
                {#if moodTracks.length > 0}
                  <button class="primary-play" onclick={() => playTrack(moodTracks[0], moodTracks, 0)}>
                    <Play size={18} fill="currentColor" /> Tümünü Çal
                  </button>
                {/if}
                <button class="ghost-btn" onclick={() => selectMood("Tümü")}>Tümü</button>
              </div>
            </div>

            {#if moodLoading}
              <div class="muted-state">{activeMoodDef.label} seçkisi yükleniyor...</div>
            {:else}
              {#if moodAlbums.length > 0}
                <section class="shelf">
                  <h2>Albümler</h2>
                  <div class="card-row">
                    {#each moodAlbums as card}
                      <div class="music-card" role="button" tabindex="0" onclick={() => openCard(card)}>
                        <div class="card-art-wrap">
                          <img src={card.thumbnail} alt="" class="card-art" loading="lazy" />
                          <span class="kind-pill">ALBÜM</span>
                          <div class="card-play"><Play size={18} fill="currentColor" /></div>
                        </div>
                        <div class="truncate card-title">{card.title}</div>
                        <div class="truncate card-sub">{card.subtitle}</div>
                      </div>
                    {/each}
                  </div>
                </section>
              {/if}

              {#if moodPlaylists.length > 0}
                <section class="shelf">
                  <h2>Öne Çıkan Çalma Listeleri</h2>
                  <div class="card-row">
                    {#each moodPlaylists as card}
                      <div class="music-card" role="button" tabindex="0" onclick={() => openCard(card)}>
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
              {/if}

              {#if moodTracks.length > 0}
                <section class="shelf">
                  <h2>Şarkılar</h2>
                  <div class="track-table">
                    <div class="track-head">
                      <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
                    </div>
                    {#each moodTracks as track, i}
                      <div
                        class="track-row"
                        class:playing={currentTrack?.id === track.id}
                        role="button"
                        tabindex="0"
                        onclick={() => playTrack(track, moodTracks, i)}
                        oncontextmenu={(e) => openContextMenu(e, track)}
                      >
                        {#if currentTrack?.id === track.id}
                          <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                        {:else}
                          <span class="idx">{i + 1}</span>
                        {/if}
                        <div class="track-main">
                          <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                          <div class="track-text">
                            <div class="truncate row-title">{track.title}</div>
                            <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                              {track.artist}
                            </button>
                          </div>
                        </div>
                        <span class="truncate row-album">{track.album || "—"}</span>
                        <div class="row-actions">
                          <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                            {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                          </button>
                          <button class="mini-act" class:liked={likedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                            <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                          </button>
                          <span class="row-dur">{formatTime(track.durationSec)}</span>
                          <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                        </div>
                      </div>
                    {/each}
                  </div>
                </section>
              {/if}
            {/if}
          {:else}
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
                    <div class="quick-text">
                      <div class="truncate quick-title">{track.title}</div>
                      <div class="truncate quick-sub">{track.artist}</div>
                    </div>
                    <div class="quick-play"><Play size={16} fill="currentColor" /></div>
                  </div>
                {/each}
              </div>
            {/if}

            <section class="shelf">
              <h2>Ruh Haline Göre Dinle</h2>
              <div class="mood-tiles">
                {#each MOODS.filter((m) => m.featured) as m}
                  <button class="mood-tile" style="--tile-tint: {m.tint}" onclick={() => selectMood(m.id)}>
                    <span class="tile-bar"></span>
                    <div class="tile-body">
                      <div class="tile-title">{m.label}</div>
                      <div class="truncate tile-desc">{m.desc}</div>
                    </div>
                  </button>
                {/each}
              </div>
            </section>

            {#if homeRecommended.length > 0}
              <section class="shelf">
                <div class="shelf-head">
                  <h2>Sana Özel Önerilenler</h2>
                  <button class="see-all" onclick={() => openDiscover("recommended")}>Tümünü Gör →</button>
                </div>
                <div class="card-row">
                  {#each homeRecommended as track, i}
                    <div
                      class="music-card"
                      role="button"
                      tabindex="0"
                      onclick={() => playTrack(track, homeRecommended, i)}
                      oncontextmenu={(e) => openContextMenu(e, track)}
                    >
                      <div class="card-art-wrap">
                        <img src={track.thumbnail} alt="" class="card-art" loading="lazy" />
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{track.title}</div>
                      <button class="truncate card-sub artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                        {track.artist}
                      </button>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if homeTopPreview.length > 0}
              <section class="shelf">
                <div class="shelf-head">
                  <h2>Haftanın Top 50'si</h2>
                  <button class="see-all" onclick={() => openDiscover("top50")}>Tümünü Gör →</button>
                </div>
                <div class="card-row">
                  {#each homeTopPreview as track, i}
                    <div
                      class="music-card"
                      role="button"
                      tabindex="0"
                      onclick={() => playTrack(track, homeTopPreview, i)}
                      oncontextmenu={(e) => openContextMenu(e, track)}
                    >
                      <div class="card-art-wrap">
                        <img src={track.thumbnail} alt="" class="card-art" loading="lazy" />
                        <span class="rank-pill">#{i + 1}</span>
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{track.title}</div>
                      <button class="truncate card-sub artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                        {track.artist}
                      </button>
                    </div>
                  {/each}
                </div>
              </section>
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
                          <img src={card.thumbnail} alt="" class="card-art" class:round-art={card.kind === "artist"} loading="lazy" />
                          {#if card.kind === "album"}<span class="kind-pill">ALBÜM</span>{/if}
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
          {/if}
        </div>
      {:else if view.type === "library"}
        <!-- CLEAN MOBILE LIBRARY HUB (All playlists, liked, downloads & visible import CTA!) -->
        <div class="page ambient-top">
          <button class="mobile-import-card" onclick={() => openImportModal("playlist")}>
            <div class="mic-icon"><Link2 size={18} /></div>
            <div class="mic-text">
              <div class="mic-title">Çalma Listesi İçe Aktar</div>
              <div class="mic-sub">Spotify veya YouTube linkiyle aktar</div>
            </div>
            <ChevronRight size={18} />
          </button>

          <div class="mood-bar" style="margin-bottom:16px">
            <button class="mood-chip" class:active={libraryFilter === "all"} onclick={() => (libraryFilter = "all")}>Tümü</button>
            <button class="mood-chip" class:active={libraryFilter === "playlists"} onclick={() => (libraryFilter = "playlists")}>
              Listeler ({playlists.length})
            </button>
            <button class="mood-chip" class:active={libraryFilter === "liked"} onclick={() => (libraryFilter = "liked")}>
              Beğenilenler ({likedTracks.length})
            </button>
            <button class="mood-chip" class:active={libraryFilter === "downloads"} onclick={() => (libraryFilter = "downloads")}>
              İndirilenler ({downloads.length})
            </button>
          </div>

          {#if libraryFilter === "all" || libraryFilter === "liked"}
            <button class="lib-row-item" onclick={() => navigate({ type: "liked" })}>
              <div class="lib-row-thumb liked-hero"><Heart size={22} fill="currentColor" /></div>
              <div class="lib-row-meta">
                <div class="lib-row-title">Beğenilen Şarkılar</div>
                <div class="lib-row-sub">Çalma listesi • {likedTracks.length} şarkı</div>
              </div>
            </button>
          {/if}

          {#if libraryFilter === "all" || libraryFilter === "downloads"}
            <button class="lib-row-item" onclick={() => navigate({ type: "downloads" })}>
              <div class="lib-row-thumb liked-hero"><HardDriveDownload size={22} /></div>
              <div class="lib-row-meta">
                <div class="lib-row-title">İndirilenler</div>
                <div class="lib-row-sub">Çevrimdışı • {downloads.length} şarkı • {formatBytes(totalDownloadBytes)}</div>
              </div>
            </button>
          {/if}

          {#if libraryFilter === "all" || libraryFilter === "playlists"}
            {#each playlists as pl}
              <button class="lib-row-item" onclick={() => openPlaylist(pl)}>
                {#if pl.thumbnail}
                  <img src={pl.thumbnail} alt="" class="lib-row-thumb" loading="lazy" />
                {:else}
                  <div class="lib-row-thumb liked-hero"><Music size={20} /></div>
                {/if}
                <div class="lib-row-meta">
                  <div class="truncate lib-row-title">{pl.name}</div>
                  <div class="lib-row-sub">Çalma listesi • {pl.trackCount} şarkı</div>
                </div>
              </button>
            {/each}
            <button class="lib-row-item add-lib-row" onclick={() => openImportModal("new")}>
              <div class="lib-row-thumb add-thumb"><Plus size={22} /></div>
              <div class="lib-row-meta">
                <div class="lib-row-title">Yeni çalma listesi oluştur</div>
                <div class="lib-row-sub">Kendi listeni sıfırdan başlat</div>
              </div>
            </button>
          {/if}
        </div>
      {:else if view.type === "artist"}
        <!-- SPOTIFY-STYLE ARTIST PROFILE -->
        <div class="page ambient-top" style="--page-tint: {pageTint || 'var(--accent-dim)'}">
          {#if artistLoading}
            <div class="muted-state">Sanatçı profili yükleniyor...</div>
          {:else if artistProfile}
            <div class="hero artist-hero">
              {#if artistProfile.thumbnail}
                <img src={artistProfile.thumbnail} alt="" class="hero-art round-art" />
              {:else}
                <div class="hero-art round-art liked-hero"><User size={50} /></div>
              {/if}
              <div class="hero-info">
                <span class="hero-tag">SANATÇI</span>
                <h1>{artistProfile.name}</h1>
                {#if artistProfile.subscribers}
                  <p>{artistProfile.subscribers}</p>
                {/if}
                <div class="hero-btns">
                  {#if artistProfile.topTracks.length > 0}
                    <button class="primary-play" onclick={() => playTrack(artistProfile!.topTracks[0], artistProfile!.topTracks, 0)}>
                      <Play size={18} fill="currentColor" /> Çal
                    </button>
                    <button
                      class="ghost-btn"
                      onclick={() => {
                        const shuffled = [...artistProfile!.topTracks].sort(() => Math.random() - 0.5);
                        playTrack(shuffled[0], shuffled, 0);
                      }}
                    >
                      <Shuffle size={15} /> Karıştır
                    </button>
                  {/if}
                </div>
              </div>
            </div>

            {#if artistProfile.topTracks.length > 0}
              <section class="shelf">
                <h2>Popüler</h2>
                <div class="track-table">
                  <div class="track-head">
                    <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
                  </div>
                  {#each artistProfile.topTracks as track, i}
                    <div
                      class="track-row"
                      class:playing={currentTrack?.id === track.id}
                      role="button"
                      tabindex="0"
                      onclick={() => playTrack(track, artistProfile!.topTracks, i)}
                      oncontextmenu={(e) => openContextMenu(e, track)}
                    >
                      {#if currentTrack?.id === track.id}
                        <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                      {:else}
                        <span class="idx">{i + 1}</span>
                      {/if}
                      <div class="track-main">
                        <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                        <div class="track-text">
                          <div class="truncate row-title">{track.title}</div>
                          <div class="truncate row-artist">{track.artist}</div>
                        </div>
                      </div>
                      <span class="truncate row-album">{track.album || "—"}</span>
                      <div class="row-actions">
                        <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                          {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                        </button>
                        <button class="mini-act" class:liked={likedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                          <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                        </button>
                        <span class="row-dur">{formatTime(track.durationSec)}</span>
                        <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                      </div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if artistProfile.albums.length > 0}
              <section class="shelf">
                <h2>Albümler</h2>
                <div class="card-row">
                  {#each artistProfile.albums as album}
                    <div class="music-card" role="button" tabindex="0" onclick={() => openCard(album)}>
                      <div class="card-art-wrap">
                        <img src={album.thumbnail} alt="" class="card-art" loading="lazy" />
                        <span class="kind-pill">ALBÜM</span>
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{album.title}</div>
                      <div class="truncate card-sub">{album.subtitle}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if artistProfile.singles.length > 0}
              <section class="shelf">
                <h2>Single'lar ve EP'ler</h2>
                <div class="card-row">
                  {#each artistProfile.singles as single}
                    <div class="music-card" role="button" tabindex="0" onclick={() => openCard(single)}>
                      <div class="card-art-wrap">
                        <img src={single.thumbnail} alt="" class="card-art" loading="lazy" />
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{single.title}</div>
                      <div class="truncate card-sub">{single.subtitle}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if artistProfile.relatedArtists.length > 0}
              <section class="shelf">
                <h2>Benzer Sanatçılar</h2>
                <div class="card-row">
                  {#each artistProfile.relatedArtists as rel}
                    <div class="music-card artist-card" role="button" tabindex="0" onclick={() => openArtistById(rel.id, rel.title)}>
                      <div class="card-art-wrap">
                        <img src={rel.thumbnail} alt="" class="card-art round-art" loading="lazy" />
                      </div>
                      <div class="truncate card-title">{rel.title}</div>
                      <div class="truncate card-sub">Sanatçı</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}
          {:else}
            <div class="muted-state">Sanatçı bulunamadı.</div>
          {/if}
        </div>
      {:else if view.type === "discover"}
        <div class="page ambient-top">
          <div class="home-header">
            <h1 class="greeting">Keşfet & Listeler</h1>
            <div class="mood-bar">
              <button class="mood-chip" class:active={discoverTab === "top50"} onclick={() => (discoverTab = "top50")}>Haftanın Top 50</button>
              <button class="mood-chip" class:active={discoverTab === "new"} onclick={() => (discoverTab = "new")}>Yeni Çıkanlar</button>
              <button class="mood-chip" class:active={discoverTab === "recommended"} onclick={() => (discoverTab = "recommended")}>Sana Özel</button>
              <button class="mood-chip" onclick={() => { discoverLoaded = false; openDiscover(discoverTab); }}>↻ Yenile</button>
            </div>
          </div>

          {#if discoverLoading}
            <div class="muted-state">Listeler yükleniyor...</div>
          {:else if discoverTab === "top50"}
            <div class="hero">
              <div class="hero-art liked-hero"><TrendingUp size={48} /></div>
              <div class="hero-info">
                <span class="hero-tag">LİSTELER</span>
                <h1>Haftanın Top 50</h1>
                <p>{chartTracks.length} şarkı</p>
                {#if chartTracks.length > 0}
                  <button class="primary-play" onclick={() => playTrack(chartTracks[0], chartTracks, 0)}>
                    <Play size={18} fill="currentColor" /> Tümünü Çal
                  </button>
                {/if}
              </div>
            </div>

            <div class="track-table">
              <div class="track-head">
                <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
              </div>
              {#each chartTracks as track, i}
                <div
                  class="track-row"
                  class:playing={currentTrack?.id === track.id}
                  role="button"
                  tabindex="0"
                  onclick={() => playTrack(track, chartTracks, i)}
                  oncontextmenu={(e) => openContextMenu(e, track)}
                >
                  {#if currentTrack?.id === track.id}
                    <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                  {:else}
                    <span class="idx">{i + 1}</span>
                  {/if}
                  <div class="track-main">
                    <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                    <div class="track-text">
                      <div class="truncate row-title">{track.title}</div>
                      <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                        {track.artist}
                      </button>
                    </div>
                  </div>
                  <span class="truncate row-album">{track.album || "—"}</span>
                  <div class="row-actions">
                    <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                      {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                    </button>
                    <button class="mini-act" class:liked={likedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                      <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                    </button>
                    <span class="row-dur">{formatTime(track.durationSec)}</span>
                    <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                  </div>
                </div>
              {/each}
            </div>
          {:else if discoverTab === "new"}
            {#each newReleaseSections as section}
              <section class="shelf">
                <h2>{section.title}</h2>
                <div class="card-row">
                  {#each section.items as card}
                    <div class="music-card" role="button" tabindex="0" onclick={() => openCard(card)}>
                      <div class="card-art-wrap">
                        <img src={card.thumbnail} alt="" class="card-art" loading="lazy" />
                        {#if card.kind === "album"}<span class="kind-pill">ALBÜM</span>{/if}
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{card.title}</div>
                      <div class="truncate card-sub">{card.subtitle}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/each}
          {:else}
            <div class="hero">
              <div class="hero-art liked-hero"><Sparkles size={46} /></div>
              <div class="hero-info">
                <span class="hero-tag">SENİN İÇİN</span>
                <h1>Sana Özel Önerilenler</h1>
                <p>{recommendedTracks.length} şarkı</p>
                {#if recommendedTracks.length > 0}
                  <button class="primary-play" onclick={() => playTrack(recommendedTracks[0], recommendedTracks, 0)}>
                    <Play size={18} fill="currentColor" /> Çal
                  </button>
                {/if}
              </div>
            </div>
            <div class="track-table">
              <div class="track-head">
                <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
              </div>
              {#each recommendedTracks as track, i}
                <div
                  class="track-row"
                  class:playing={currentTrack?.id === track.id}
                  role="button"
                  tabindex="0"
                  onclick={() => playTrack(track, recommendedTracks, i)}
                  oncontextmenu={(e) => openContextMenu(e, track)}
                >
                  {#if currentTrack?.id === track.id}
                    <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                  {:else}
                    <span class="idx">{i + 1}</span>
                  {/if}
                  <div class="track-main">
                    <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                    <div class="track-text">
                      <div class="truncate row-title">{track.title}</div>
                      <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                        {track.artist}
                      </button>
                    </div>
                  </div>
                  <span class="truncate row-album">{track.album || "—"}</span>
                  <div class="row-actions">
                    <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                      {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                    </button>
                    <button class="mini-act" class:liked={likedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                      <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                    </button>
                    <span class="row-dur">{formatTime(track.durationSec)}</span>
                    <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if view.type === "search"}
        <!-- SPOTIFY-GRADE SEARCH & BROWSE HUB (PC + Mobile) -->
        <div class="page ambient-top">
          <div class="search-hub-box">
            <Search size={18} />
            <input
              type="text"
              placeholder="Ne dinlemek istiyorsun? Şarkı, sanatçı, albüm..."
              bind:value={searchQuery}
              oninput={() => onSearchInput(false)}
              onkeydown={(e) => e.key === "Enter" && onSearchInput(true)}
            />
            {#if searchQuery}
              <button
                class="clear-btn"
                onclick={() => {
                  searchQuery = "";
                  searchRes = { topTrack: null, topArtist: null, tracks: [], artists: [], albums: [], playlists: [] };
                }}
              >
                <X size={16} />
              </button>
            {/if}
          </div>

          {#if !searchQuery.trim()}
            <!-- EMPTY SEARCH STATE: Recent Searches + Featured Charts + Browse All Genres + Recommendations -->
            {#if recentSearches.length > 0}
              <section class="shelf">
                <h2>Son Aramalar</h2>
                <div class="recent-chips">
                  {#each recentSearches as rq}
                    <div class="recent-chip">
                      <button class="rc-text" onclick={() => runSearch(rq)}>{rq}</button>
                      <button class="rc-del" onclick={() => removeRecentSearch(rq)}><X size={13} /></button>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <section class="shelf">
              <h2>Listeler ve Yeni Çıkanlar</h2>
              <div class="featured-browse-grid">
                <button class="featured-tile" style="--tile-tint: #C9A227" onclick={() => openDiscover("top50")}>
                  <TrendingUp size={24} />
                  <div>
                    <div class="ft-title">Haftanın Top 50'si</div>
                    <div class="ft-sub">En çok dinlenen güncel şarkılar</div>
                  </div>
                </button>
                <button class="featured-tile" style="--tile-tint: #10B981" onclick={() => openDiscover("new")}>
                  <Sparkles size={24} />
                  <div>
                    <div class="ft-title">Yeni Çıkanlar</div>
                    <div class="ft-sub">Yeni albümler ve tekliler</div>
                  </div>
                </button>
              </div>
            </section>

            <section class="shelf">
              <h2>Hepsine Göz At</h2>
              <div class="mood-tiles">
                {#each MOODS.filter((m) => m.id !== "Tümü") as m}
                  <button class="mood-tile" style="--tile-tint: {m.tint}" onclick={() => selectMood(m.id)}>
                    <span class="tile-bar"></span>
                    <div class="tile-body">
                      <div class="tile-title">{m.label}</div>
                      <div class="truncate tile-desc">{m.desc}</div>
                    </div>
                  </button>
                {/each}
              </div>
            </section>

            {#if homeRecommended.length > 0}
              <section class="shelf">
                <h2>Senin İçin Önerilenler</h2>
                <div class="card-row">
                  {#each homeRecommended as track, i}
                    <div
                      class="music-card"
                      role="button"
                      tabindex="0"
                      onclick={() => playTrack(track, homeRecommended, i)}
                      oncontextmenu={(e) => openContextMenu(e, track)}
                    >
                      <div class="card-art-wrap">
                        <img src={track.thumbnail} alt="" class="card-art" loading="lazy" />
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{track.title}</div>
                      <button class="truncate card-sub artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                        {track.artist}
                      </button>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}
          {:else}
            <div class="home-header">
              <div class="mood-bar">
                <button class="mood-chip" class:active={searchTab === "all"} onclick={() => (searchTab = "all")}>Tümü</button>
                <button class="mood-chip" class:active={searchTab === "songs"} onclick={() => (searchTab = "songs")}>
                  Şarkılar ({searchRes.tracks.length})
                </button>
                <button class="mood-chip" class:active={searchTab === "artists"} onclick={() => (searchTab = "artists")}>
                  Sanatçılar ({searchRes.artists.length})
                </button>
                <button class="mood-chip" class:active={searchTab === "albums"} onclick={() => (searchTab = "albums")}>
                  Albümler ({searchRes.albums.length})
                </button>
                <button class="mood-chip" class:active={searchTab === "playlists"} onclick={() => (searchTab = "playlists")}>
                  Listeler ({searchRes.playlists.length})
                </button>
              </div>
            </div>

            {#if searchLoading}
              <div class="muted-state">Aranıyor...</div>
            {:else if searchRes.tracks.length === 0 && searchRes.artists.length === 0 && searchRes.albums.length === 0}
              <div class="muted-state">Sonuç bulunamadı.</div>
            {:else}
            {#if searchTab === "all" && (searchRes.topArtist || searchRes.topTrack)}
              <div class="top-res-grid">
                {#if searchRes.topArtist}
                  <div class="top-result-card" role="button" tabindex="0" onclick={() => openArtistById(searchRes.topArtist!.id, searchRes.topArtist!.title)}>
                    <span class="hero-tag">EN İYİ SONUÇ</span>
                    <img src={searchRes.topArtist.thumbnail} alt="" class="top-res-img round-art" />
                    <h2>{searchRes.topArtist.title}</h2>
                    <p>{searchRes.topArtist.subtitle || "Sanatçı"}</p>
                  </div>
                {:else if searchRes.topTrack}
                  <div class="top-result-card" role="button" tabindex="0" onclick={() => playTrack(searchRes.topTrack!, searchRes.tracks, 0)}>
                    <span class="hero-tag">EN İYİ SONUÇ</span>
                    <img src={searchRes.topTrack.thumbnail} alt="" class="top-res-img" />
                    <h2 class="truncate">{searchRes.topTrack.title}</h2>
                    <button class="artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(searchRes.topTrack!); }}>
                      {searchRes.topTrack.artist}
                    </button>
                  </div>
                {/if}
              </div>
            {/if}

            {#if (searchTab === "all" || searchTab === "artists") && searchRes.artists.length > 0}
              <section class="shelf">
                <h2>Sanatçılar</h2>
                <div class="card-row">
                  {#each searchRes.artists as artist}
                    <div class="music-card artist-card" role="button" tabindex="0" onclick={() => openArtistById(artist.id, artist.title)}>
                      <div class="card-art-wrap">
                        <img src={artist.thumbnail} alt="" class="card-art round-art" loading="lazy" />
                      </div>
                      <div class="truncate card-title">{artist.title}</div>
                      <div class="truncate card-sub">{artist.subtitle || "Sanatçı"}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if (searchTab === "all" || searchTab === "albums") && searchRes.albums.length > 0}
              <section class="shelf">
                <h2>Albümler</h2>
                <div class="card-row">
                  {#each searchRes.albums as album}
                    <div class="music-card" role="button" tabindex="0" onclick={() => openCard(album)}>
                      <div class="card-art-wrap">
                        <img src={album.thumbnail} alt="" class="card-art" loading="lazy" />
                        <span class="kind-pill">ALBÜM</span>
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{album.title}</div>
                      <div class="truncate card-sub">{album.subtitle}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if (searchTab === "all" || searchTab === "songs") && searchRes.tracks.length > 0}
              <section class="shelf">
                <h2>Şarkılar</h2>
                <div class="track-table">
                  <div class="track-head">
                    <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
                  </div>
                  {#each searchRes.tracks as track, i}
                    <div
                      class="track-row"
                      class:playing={currentTrack?.id === track.id}
                      role="button"
                      tabindex="0"
                      onclick={() => playTrack(track, searchRes.tracks, i)}
                      oncontextmenu={(e) => openContextMenu(e, track)}
                    >
                      {#if currentTrack?.id === track.id}
                        <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                      {:else}
                        <span class="idx">{i + 1}</span>
                      {/if}
                      <div class="track-main">
                        <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                        <div class="track-text">
                          <div class="truncate row-title">{track.title}</div>
                          <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                            {track.artist}
                          </button>
                        </div>
                      </div>
                      <span class="truncate row-album">{track.album || "—"}</span>
                      <div class="row-actions">
                        <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                          {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                        </button>
                        <button class="mini-act" class:liked={likedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                          <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                        </button>
                        <span class="row-dur">{formatTime(track.durationSec)}</span>
                        <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                      </div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            {#if (searchTab === "all" || searchTab === "playlists") && searchRes.playlists.length > 0}
              <section class="shelf">
                <h2>Çalma Listeleri</h2>
                <div class="card-row">
                  {#each searchRes.playlists as pl}
                    <div class="music-card" role="button" tabindex="0" onclick={() => openCard(pl)}>
                      <div class="card-art-wrap">
                        <img src={pl.thumbnail} alt="" class="card-art" loading="lazy" />
                        <div class="card-play"><Play size={18} fill="currentColor" /></div>
                      </div>
                      <div class="truncate card-title">{pl.title}</div>
                      <div class="truncate card-sub">{pl.subtitle}</div>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}
          {/if}
          {/if}
        </div>
      {:else if view.type === "liked"}
        <div class="page ambient-top">
          <div class="hero">
            <div class="hero-art liked-hero"><Heart size={48} fill="currentColor" /></div>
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
              <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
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
                {#if currentTrack?.id === track.id}
                  <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                {:else}
                  <span class="idx">{i + 1}</span>
                {/if}
                <div class="track-main">
                  <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                  <div class="track-text">
                    <div class="truncate row-title">{track.title}</div>
                    <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                      {track.artist}
                    </button>
                  </div>
                </div>
                <span class="truncate row-album">{track.album || "—"}</span>
                <div class="row-actions">
                  <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                    {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                  </button>
                  <button class="mini-act liked" onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                    <Heart size={15} fill="currentColor" />
                  </button>
                  <span class="row-dur">{formatTime(track.durationSec)}</span>
                  <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                </div>
              </div>
            {/each}
          </div>
        </div>
      {:else if view.type === "downloads"}
        <div class="page ambient-top">
          <div class="hero">
            <div class="hero-art liked-hero"><HardDriveDownload size={46} /></div>
            <div class="hero-info">
              <span class="hero-tag">ÇEVRİMDIŞI</span>
              <h1>İndirilenler</h1>
              <p>{downloads.length} şarkı • {formatBytes(totalDownloadBytes)}</p>
              {#if downloads.length > 0}
                <button class="primary-play" onclick={() => playTrack(downloads[0].track, downloads.map((d) => d.track), 0)}>
                  <Play size={18} fill="currentColor" /> Tümünü Çal
                </button>
              {/if}
            </div>
          </div>

          {#if downloads.length === 0}
            <div class="muted-state">Henüz indirilen şarkı yok. Şarkıların yanındaki indirme ikonuna dokunarak çevrimdışı kaydedebilirsin.</div>
          {:else}
            <div class="track-table">
              <div class="track-head">
                <span>#</span><span>BAŞLIK</span><span>BOYUT</span><span class="right">İŞLEMLER</span>
              </div>
              {#each downloads as dl, i}
                <div
                  class="track-row"
                  class:playing={currentTrack?.id === dl.track.id}
                  role="button"
                  tabindex="0"
                  onclick={() => playTrack(dl.track, downloads.map((d) => d.track), i)}
                  oncontextmenu={(e) => openContextMenu(e, dl.track)}
                >
                  {#if currentTrack?.id === dl.track.id}
                    <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                  {:else}
                    <span class="idx">{i + 1}</span>
                  {/if}
                  <div class="track-main">
                    <img src={dl.track.thumbnail} alt="" class="row-art" loading="lazy" />
                    <div class="track-text">
                      <div class="truncate row-title">{dl.track.title}</div>
                      <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(dl.track); }}>
                        {dl.track.artist}
                      </button>
                    </div>
                  </div>
                  <span class="row-album">{formatBytes(dl.fileSize)}</span>
                  <div class="row-actions">
                    <span class="row-dur">{formatTime(dl.track.durationSec)}</span>
                    <button class="mini-act" title="Sil" onclick={(e) => { e.stopPropagation(); handleDeleteDownload(dl.track.id); }}>
                      <Trash2 size={15} />
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if view.type === "playlist"}
        <div class="page ambient-top" style="--page-tint: {pageTint || 'var(--accent-dim)'}">
          <div class="hero">
            {#if view.thumbnail}
              <img src={view.thumbnail} alt="" class="hero-art" />
            {:else}
              <div class="hero-art liked-hero">
                {#if view.kind === "album"}<Disc3 size={46} />{:else}<Music size={44} />{/if}
              </div>
            {/if}
            <div class="hero-info">
              <span class="hero-tag">{view.kind === "album" ? "ALBÜM" : "ÇALMA LİSTESİ"}</span>
              <h1>{view.name}</h1>
              <p class="hero-meta-row">
                {#if view.artistName}
                  <button
                    class="artist-link strong-artist"
                    onclick={() =>
                      view.type === "playlist" &&
                      openArtistFromTrack({ artist: view.artistName!, artistId: view.artistId })}
                  >
                    {view.artistName}
                  </button>
                  <span>•</span>
                {/if}
                {#if view.year}<span>{view.year} •</span>{/if}
                <span>{activePlaylistTracks.length} şarkı</span>
              </p>
              <div class="hero-btns">
                {#if activePlaylistTracks.length > 0}
                  <button class="primary-play" onclick={() => playTrack(activePlaylistTracks[0], activePlaylistTracks, 0)}>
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
                        navigate({ type: isMobile ? "library" : "home" });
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
                <span>#</span><span>BAŞLIK</span><span>ALBÜM</span><span class="right">İŞLEMLER</span>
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
                  {#if currentTrack?.id === track.id}
                    <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                  {:else}
                    <span class="idx">{i + 1}</span>
                  {/if}
                  <div class="track-main">
                    <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
                    <div class="track-text">
                      <div class="truncate row-title">{track.title}</div>
                      <button class="truncate row-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(track); }}>
                        {track.artist}
                      </button>
                    </div>
                  </div>
                  <span class="truncate row-album">{track.album || "—"}</span>
                  <div class="row-actions">
                    <button class="mini-act" class:done={downloadedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(track); }}>
                      {#if downloadedSet.has(track.id)}<Check size={15} />{:else}<Download size={15} />{/if}
                    </button>
                    <button class="mini-act" class:liked={likedSet.has(track.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(track); }}>
                      <Heart size={15} fill={likedSet.has(track.id) ? "currentColor" : "none"} />
                    </button>
                    <span class="row-dur">{formatTime(track.durationSec)}</span>
                    <button class="mini-act" onclick={(e) => openContextMenu(e, track)}><MoreHorizontal size={16} /></button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if view.type === "profile"}
        <div class="page ambient-top">
          <div class="profile-hero">
            <button class="profile-avatar-btn" onclick={() => avatarInputEl?.click()} title="Fotoğraf Değiştir">
              {#if settings.profileAvatar}
                <img src={settings.profileAvatar} alt="" class="profile-avatar-img" />
              {:else}
                <div class="profile-avatar-img placeholder"><User size={44} /></div>
              {/if}
              <span class="avatar-edit-badge">Değiştir</span>
            </button>
            <input
              bind:this={avatarInputEl}
              type="file"
              accept="image/*"
              style="display:none"
              onchange={handleAvatarFile}
            />
            <div class="profile-hero-info">
              <span class="hero-tag">PROFİL & DİNLEME ÖZETİ</span>
              <input
                type="text"
                class="profile-name-input"
                placeholder="Adını yaz..."
                value={settings.profileName ?? ""}
                onchange={(e) => saveSettingsNow({ ...settings, profileName: (e.target as HTMLInputElement).value.trim() })}
              />
              <p>{likedTracks.length} beğenilen • {playlists.length} çalma listesi</p>
            </div>
          </div>

          <div class="mood-bar" style="margin-bottom:20px">
            <button class="mood-chip" class:active={statsPeriod === "month"} onclick={() => loadStats("month")}>Bu Ay</button>
            <button class="mood-chip" class:active={statsPeriod === "year"} onclick={() => loadStats("year")}>Bu Yıl</button>
            <button class="mood-chip" class:active={statsPeriod === "all"} onclick={() => loadStats("all")}>Tüm Zamanlar</button>
          </div>

          {#if statsLoading}
            <div class="muted-state">Özet hazırlanıyor...</div>
          {:else if listeningStats}
            <div class="stat-cards-grid">
              <div class="stat-card">
                <span class="stat-label">Toplam Dinleme</span>
                <strong class="stat-val">{formatListenTime(listeningStats.totalSec)}</strong>
              </div>
              <div class="stat-card">
                <span class="stat-label">Dinlenen Şarkı</span>
                <strong class="stat-val">{listeningStats.totalPlays}</strong>
              </div>
              <div class="stat-card">
                <span class="stat-label">Farklı Sanatçı</span>
                <strong class="stat-val">{listeningStats.uniqueArtists}</strong>
              </div>
            </div>

            {#if listeningStats.peakHour != null}
              <div class="peak-hour-banner">
                En çok dinlediğin zaman: <strong>{formatPeakHourLabel(listeningStats.peakHour)}</strong>
              </div>
            {/if}

            {#if listeningStats.totalPlays === 0}
              <div class="muted-state">
                Bu dönem için henüz dinleme kaydın yok. Şarkı dinledikçe özetin burada otomatik oluşacak.
              </div>
            {:else}
              {#if listeningStats.topArtists.length > 0}
                <section class="shelf">
                  <h2>En Çok Dinlediğin Sanatçılar</h2>
                  <div class="stat-list">
                    {#each listeningStats.topArtists as item, i}
                      <button
                        class="stat-row"
                        onclick={() => openArtistFromTrack({ artist: item.artist, artistId: null })}
                      >
                        <span class="stat-rank">#{i + 1}</span>
                        {#if item.thumbnail}
                          <img src={item.thumbnail} alt="" class="stat-thumb round-art" loading="lazy" />
                        {:else}
                          <div class="stat-thumb round-art placeholder"><User size={16} /></div>
                        {/if}
                        <div class="stat-row-meta">
                          <div class="truncate stat-row-title">{item.artist}</div>
                          <div class="stat-row-sub">{item.playCount} dinleme • {formatListenTime(item.totalSec)}</div>
                        </div>
                        <ChevronRight size={16} />
                      </button>
                    {/each}
                  </div>
                </section>
              {/if}

              {#if listeningStats.topTracks.length > 0}
                <section class="shelf">
                  <h2>En Çok Dinlediğin Şarkılar</h2>
                  <div class="stat-list">
                    {#each listeningStats.topTracks as item, i}
                      <button
                        class="stat-row"
                        onclick={() =>
                          playTrack({
                            id: item.id,
                            title: item.title,
                            artist: item.artist,
                            album: "",
                            durationSec: 0,
                            thumbnail: item.thumbnail,
                          })}
                      >
                        <span class="stat-rank">#{i + 1}</span>
                        {#if item.thumbnail}
                          <img src={item.thumbnail} alt="" class="stat-thumb" loading="lazy" />
                        {:else}
                          <div class="stat-thumb placeholder"><Music size={16} /></div>
                        {/if}
                        <div class="stat-row-meta">
                          <div class="truncate stat-row-title">{item.title}</div>
                          <div class="truncate stat-row-sub">{item.artist} • {item.playCount} dinleme • {formatListenTime(item.totalSec)}</div>
                        </div>
                        <Play size={15} fill="currentColor" />
                      </button>
                    {/each}
                  </div>
                </section>
              {/if}
            {/if}
          {/if}
        </div>
      {:else if view.type === "settings"}
        <div class="page settings-page ambient-top">
          <h1 class="page-title">Ayarlar</h1>

          <div class="setting-card">
            <h3>Görünüm ve Tema</h3>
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
                <input type="color" value={settings.bgColor} oninput={(e) => saveSettingsNow({ ...settings, bgColor: (e.target as HTMLInputElement).value })} />
              </label>
              <label>
                Vurgu Rengi
                <input type="color" value={settings.accentColor} oninput={(e) => saveSettingsNow({ ...settings, accentColor: (e.target as HTMLInputElement).value })} />
              </label>
            </div>
          </div>

          <div class="setting-card">
            <h3>Ses Kalitesi ve İnternet Tasarrufu</h3>
            <div class="setting-row">
              <div>
                <div class="s-label">Ses Akış Kalitesi</div>
                <div class="s-sub">Veri Tasarrufu modu internet kullanımını ciddi oranda düşürür</div>
              </div>
              <div class="seg-group">
                {#each [
                  { id: "low", label: "Veri Tasarrufu" },
                  { id: "normal", label: "Normal" },
                  { id: "high", label: "Yüksek" },
                ] as q}
                  <button class="seg-btn" class:active={settings.audioQuality === q.id} onclick={() => saveSettingsNow({ ...settings, audioQuality: q.id })}>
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
              <input type="checkbox" class="toggle" checked={settings.dataSaver} onchange={(e) => saveSettingsNow({ ...settings, dataSaver: (e.target as HTMLInputElement).checked })} />
            </div>
          </div>

          <div class="setting-card">
            <div class="eq-head">
              <h3>5 Bant Ekolayzer</h3>
              <input
                type="checkbox"
                class="toggle"
                checked={settings.eqEnabled}
                onchange={(e) => {
                  initEqualizer();
                  saveSettingsNow({ ...settings, eqEnabled: (e.target as HTMLInputElement).checked });
                }}
              />
            </div>
            <div class="preset-row">
              {#each Object.entries(EQ_PRESETS) as [key, preset]}
                <button
                  class="preset-chip"
                  class:selected={settings.eqPreset === key}
                  onclick={() => {
                    initEqualizer();
                    saveSettingsNow({ ...settings, eqEnabled: true, eqPreset: key, eqBands: [...preset.bands] });
                  }}
                >
                  {preset.label}
                </button>
              {/each}
            </div>
            <div class="eq-sliders">
              {#each EQ_LABELS as label, idx}
                <div class="eq-col">
                  <span class="eq-db">{settings.eqBands[idx] > 0 ? `+${settings.eqBands[idx]}` : settings.eqBands[idx]} dB</span>
                  <input
                    type="range"
                    min="-12"
                    max="12"
                    step="1"
                    value={settings.eqBands[idx]}
                    disabled={!settings.eqEnabled}
                    oninput={(e) => {
                      const v = parseFloat((e.target as HTMLInputElement).value);
                      const nextBands = [...settings.eqBands];
                      nextBands[idx] = v;
                      saveSettingsNow({ ...settings, eqPreset: "custom", eqBands: nextBands });
                    }}
                  />
                  <span class="eq-freq">{label}</span>
                </div>
              {/each}
            </div>
          </div>

          <div class="setting-card">
            <h3>Cihaz</h3>
            <div class="setting-row">
              <div>
                <div class="s-label">Cihaz Adı</div>
                <div class="s-sub">Diğer cihazlarda görünecek ad</div>
              </div>
              <input
                type="text"
                class="device-name-input"
                placeholder={connectStatus?.selfName || "Cihazım"}
                value={settings.deviceName ?? ""}
                onchange={(e) => saveSettingsNow({ ...settings, deviceName: (e.target as HTMLInputElement).value.trim() })}
              />
            </div>
          </div>

          <div class="setting-card">
            <h3>Güncellemeler</h3>
            <div class="setting-row">
              <div>
                <div class="s-label">Chester Music v4.1.0</div>
                <div class="s-sub">
                  {#if updateInfo?.hasUpdate}
                    Yeni sürüm hazır: v{updateInfo.latestVersion}
                  {:else}
                    Güncel
                  {/if}
                </div>
              </div>
              <div class="upd-btns">
                <button class="ghost-btn" onclick={() => handleCheckUpdates(true)} disabled={checkingUpdate}>
                  <RefreshCw size={14} /> {checkingUpdate ? "Denetleniyor..." : "Denetle"}
                </button>
                {#if updateInfo?.hasUpdate}
                  <button class="accent-btn" onclick={handleInstallUpdate} disabled={installingUpdate}>
                    {installingUpdate ? "İndiriliyor..." : isMobile ? "İndir" : "İndir ve Kur"}
                  </button>
                {/if}
              </div>
            </div>
          </div>

          <!-- DESKTOP-ONLY SETTINGS (Hidden on Android / iOS!) -->
          {#if !isMobile}
            <div class="setting-card">
              <h3>Discord ve Sistem</h3>
              <div class="setting-row">
                <div>
                  <div class="s-label">Bilgisayar açıldığında otomatik başlat</div>
                  <div class="s-sub">Sistem başlangıcında Chester Music'i otomatik açar</div>
                </div>
                <input type="checkbox" class="toggle" checked={settings.autoStart} onchange={(e) => toggleAutoStart((e.target as HTMLInputElement).checked)} />
              </div>
              <div class="setting-row">
                <div>
                  <div class="s-label">Discord'da Etkinliği Göster</div>
                  <div class="s-sub">Dinlediğin şarkıyı Discord profilinde gösterir</div>
                </div>
                <input type="checkbox" class="toggle" checked={settings.discordRpc} onchange={(e) => saveSettingsNow({ ...settings, discordRpc: (e.target as HTMLInputElement).checked })} />
              </div>
              <div class="setting-row">
                <div>
                  <div class="s-label">Kapatınca Sistem Tepsisine Küçült</div>
                  <div class="s-sub">Arka planda çalmaya devam eder</div>
                </div>
                <input type="checkbox" class="toggle" checked={settings.minimizeToTray} onchange={(e) => saveSettingsNow({ ...settings, minimizeToTray: (e.target as HTMLInputElement).checked })} />
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </main>

    <!-- RIGHT PANEL (Desktop) -->
    {#if rightPanel !== "none" && !isMobile}
      <aside class="right-panel">
        <div class="rp-header">
          <span>{rightPanel === "queue" ? `Sıra (${queue.length})` : "Şarkı Sözleri"}</span>
          <div class="rp-head-btns">
            {#if rightPanel === "queue" && queue.length > 0}
              <button class="clear-q" onclick={() => { queue = currentTrack ? [currentTrack] : []; queueIndex = currentTrack ? 0 : -1; userQueuedCount = 0; }}>
                Temizle
              </button>
            {/if}
            <button class="icon-btn small" onclick={() => (rightPanel = "none")}><X size={16} /></button>
          </div>
        </div>

        {#if rightPanel === "queue"}
          <div class="rp-list">
            {#each queue as track, i}
              <div class="rp-track" class:active={i === queueIndex}>
                <button class="rp-track-btn" onclick={() => playTrack(track, queue, i, true)}>
                  <img src={track.thumbnail} alt="" class="rp-art" />
                  <div class="rp-meta">
                    <div class="truncate rp-title">{track.title}</div>
                    <div class="truncate rp-artist">{track.artist}</div>
                  </div>
                </button>
                <div class="rp-controls">
                  {#if i > 0}<button class="rp-del" onclick={() => moveQueueItem(i, i - 1)} title="Yukarı">↑</button>{/if}
                  {#if i < queue.length - 1}<button class="rp-del" onclick={() => moveQueueItem(i, i + 1)} title="Aşağı">↓</button>{/if}
                  <button class="rp-del" onclick={() => removeFromQueue(i)} title="Sıradan çıkar"><X size={13} /></button>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <div class="lyrics-box">
            {#if lyricsLoading}
              <div class="muted-state">Şarkı sözleri aranıyor...</div>
            {:else if parsedSyncedLyrics.length > 0}
              <div class="synced-list">
                {#each parsedSyncedLyrics as line, idx}
                  <button class="lyric-line" class:active={idx === activeLyricIdx} class:past={idx < activeLyricIdx} onclick={() => (audioEl.currentTime = line.time)}>
                    {line.text}
                  </button>
                {/each}
              </div>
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

  <!-- BOTTOM PLAYER BAR (Desktop & Floating Mobile Mini-Player) -->
  <footer
    class="player-bar"
    class:remote-active={controllingRemote}
    onclick={() => {
      if (isMobile && displayTrack) {
        nowPlayingExpanded = true;
        npTab = "cover";
        loadLyrics(displayTrack);
      }
    }}
  >
    {#if isMobile && displayTrack && displayDuration > 0}
      <div class="mini-progress" style="width: {seekPct}%"></div>
    {/if}
    <div class="pb-left">
      {#if displayTrack}
        <button
          class="pb-art-btn"
          onclick={(e) => {
            e.stopPropagation();
            nowPlayingExpanded = !nowPlayingExpanded;
            if (nowPlayingExpanded && displayTrack) loadLyrics(displayTrack);
          }}
          title="Şimdi Çalıyor"
        >
          <img src={displayTrack.thumbnail} alt="" class="pb-art" />
        </button>
        <div class="pb-info">
          <div class="truncate pb-title">{displayTrack.title}</div>
          {#if controllingRemote && activeRemotePeer}
            <button
              class="truncate pb-remote-sub"
              onclick={(e) => {
                e.stopPropagation();
                openConnectModal();
              }}
            >
              ● {activeRemotePeer.name} üzerinde çalıyor
            </button>
          {:else}
            <button
              class="truncate pb-artist artist-link"
              onclick={(e) => {
                e.stopPropagation();
                openArtistFromTrack(displayTrack!);
              }}
            >
              {displayTrack.artist}
            </button>
          {/if}
        </div>
        {#if !isMobile}
          <button class="mini-act" class:liked={likedSet.has(displayTrack.id)} onclick={(e) => { e.stopPropagation(); toggleLikeTrack(displayTrack!); }}>
            <Heart size={16} fill={likedSet.has(displayTrack.id) ? "currentColor" : "none"} />
          </button>
          <button class="mini-act" class:done={downloadedSet.has(displayTrack.id)} onclick={(e) => { e.stopPropagation(); handleDownloadTrack(displayTrack!); }} title="İndir">
            {#if downloadedSet.has(displayTrack.id)}<Check size={16} />{:else}<Download size={16} />{/if}
          </button>
        {/if}
      {:else}
        <div class="pb-empty">Bir şarkı seç ve dinlemeye başla</div>
      {/if}
    </div>

    <div class="pb-center" onclick={(e) => e.stopPropagation()}>
      <div class="pb-controls">
        {#if !isMobile}
          <button class="ctrl-btn" class:active={shuffle} onclick={() => (shuffle = !shuffle)} title="Karıştır"><Shuffle size={16} /></button>
        {/if}
        {#if isMobile && displayTrack}
          <button class="ctrl-btn" class:active={likedSet.has(displayTrack.id)} onclick={() => toggleLikeTrack(displayTrack!)} title="Beğen">
            <Heart size={18} fill={likedSet.has(displayTrack.id) ? "currentColor" : "none"} />
          </button>
        {:else}
          <button class="ctrl-btn" onclick={playPrev} title="Önceki"><SkipBack size={18} fill="currentColor" /></button>
        {/if}
        <button class="play-circle" onclick={togglePlay} title="Oynat / Duraklat">
          {#if displayPlaying}<Pause size={18} fill="currentColor" />{:else}<Play size={18} fill="currentColor" />{/if}
        </button>
        {#if !isMobile}
          <button class="ctrl-btn" onclick={playNext} title="Sonraki"><SkipForward size={18} fill="currentColor" /></button>
          <button class="ctrl-btn" class:active={repeat !== "off"} onclick={() => (repeat = repeat === "off" ? "all" : repeat === "all" ? "one" : "off")} title="Tekrarla">
            {#if repeat === "one"}<Repeat1 size={16} />{:else}<Repeat size={16} />{/if}
          </button>
        {/if}
      </div>

      <div class="progress-row">
        <span class="time">{formatTime(displayTime)}</span>
        <input
          type="range"
          class="cm-range seek-bar"
          style="--pct: {seekPct}%"
          min="0"
          max={displayDuration || 1}
          step="0.5"
          value={displayTime}
          oninput={(e) => seekTo(parseFloat((e.target as HTMLInputElement).value))}
        />
        <span class="time">{formatTime(displayDuration)}</span>
      </div>
    </div>

    <div class="pb-right" onclick={(e) => e.stopPropagation()}>
      <button
        class="ctrl-btn"
        class:active={rightPanel === "lyrics"}
        onclick={() => {
          rightPanel = rightPanel === "lyrics" ? "none" : "lyrics";
          if (rightPanel === "lyrics" && displayTrack) loadLyrics(displayTrack);
        }}
        title="Şarkı Sözleri"
      >
        <Mic2 size={17} />
      </button>
      <button class="ctrl-btn queue-btn" class:active={rightPanel === "queue"} onclick={() => (rightPanel = rightPanel === "queue" ? "none" : "queue")} title="Sıra">
        <ListMusic size={17} />
        {#if queue.length > 0}<span class="q-badge">{queue.length}</span>{/if}
      </button>
      <button
        class="ctrl-btn"
        class:active={connectedPeers.length > 0}
        onclick={openConnectModal}
        title="Cihazlar"
      >
        <Smartphone size={17} />
        {#if connectedPeers.length > 0}<span class="conn-dot-mini"></span>{/if}
      </button>
      <button class="ctrl-btn" onclick={toggleMute}>
        {#if displayVolume === 0}<VolumeX size={17} />{:else}<Volume2 size={17} />{/if}
      </button>
      <input
        type="range"
        class="cm-range always-thumb vol-bar"
        style="--pct: {volPct}%"
        min="0"
        max="1"
        step="0.02"
        value={displayVolume}
        oninput={(e) => setVolumeLevel(parseFloat((e.target as HTMLInputElement).value))}
      />
      {#if displayTrack}
        <button
          class="ctrl-btn"
          onclick={() => {
            nowPlayingExpanded = !nowPlayingExpanded;
            if (nowPlayingExpanded && displayTrack) loadLyrics(displayTrack);
          }}
          title="Genişlet"
        >
          {#if nowPlayingExpanded}<Minimize2 size={16} />{:else}<Maximize2 size={16} />{/if}
        </button>
      {/if}
    </div>
  </footer>

  <!-- MOBILE BOTTOM NAV (Clean 3-tab Spotify Standard: Ana Sayfa / Ara / Kitaplığın) -->
  {#if isMobile}
    <nav class="mobile-nav">
      <button class:active={view.type === "home"} onclick={() => navigate({ type: "home" })}>
        <Home size={22} /><span>Ana Sayfa</span>
      </button>
      <button class:active={view.type === "search" || view.type === "discover"} onclick={() => navigate({ type: "search" })}>
        <Search size={22} /><span>Ara</span>
      </button>
      <button class:active={view.type === "library" || view.type === "liked" || view.type === "downloads" || view.type === "playlist"} onclick={() => navigate({ type: "library" })}>
        <Library size={22} /><span>Kitaplığın</span>
      </button>
    </nav>
  {/if}
</div>

<!-- FULL-SCREEN NOW PLAYING (Artwork-Tinted Desktop + Rich Mobile Touch Player!) -->
{#if nowPlayingExpanded && displayTrack}
  <div class="np-overlay" class:mobile-np={isMobile} style="--np-tint: {npTint || 'var(--accent-dim)'}">
    <div class="np-topbar">
      {#if isMobile}
        <div class="np-tabs">
          <button class:active={npTab === "cover"} onclick={() => (npTab = "cover")}>Şarkı</button>
          <button class:active={npTab === "lyrics"} onclick={() => { npTab = "lyrics"; loadLyrics(displayTrack!); }}>Sözler</button>
          <button class:active={npTab === "queue"} onclick={() => (npTab = "queue")}>Sıra ({queue.length})</button>
        </div>
      {:else}
        <span class="hero-tag">ŞİMDİ ÇALIYOR</span>
      {/if}
      <button class="np-close" onclick={() => (nowPlayingExpanded = false)}><X size={20} /></button>
    </div>

    <div class="np-grid" class:mobile-np={isMobile}>
      {#if !isMobile || npTab === "cover"}
        <div class="np-left">
          <img src={displayTrack.thumbnail} alt="" class="np-art" />
          <h2 class="np-title">{displayTrack.title}</h2>
          <button class="np-artist artist-link" onclick={() => openArtistFromTrack(displayTrack!)}>
            {displayTrack.artist}
          </button>

          {#if controllingRemote && activeRemotePeer}
            <div class="np-remote-pill">
              <span class="live-dot"></span> {activeRemotePeer.name} üzerinde çalıyor
            </div>
          {/if}

          {#if isMobile}
            <div class="np-mobile-controls">
              <div class="progress-row" style="display:flex;max-width:100%">
                <span class="time">{formatTime(displayTime)}</span>
                <input
                  type="range"
                  class="cm-range always-thumb seek-bar"
                  style="--pct: {seekPct}%"
                  min="0"
                  max={displayDuration || 1}
                  step="0.5"
                  value={displayTime}
                  oninput={(e) => seekTo(parseFloat((e.target as HTMLInputElement).value))}
                />
                <span class="time">{formatTime(displayDuration)}</span>
              </div>
              <div class="np-btns">
                <button class="ctrl-btn" class:active={shuffle} onclick={() => (shuffle = !shuffle)}><Shuffle size={20} /></button>
                <button class="ctrl-btn" onclick={playPrev}><SkipBack size={26} fill="currentColor" /></button>
                <button class="play-circle big-play" onclick={togglePlay}>
                  {#if displayPlaying}<Pause size={26} fill="currentColor" />{:else}<Play size={26} fill="currentColor" />{/if}
                </button>
                <button class="ctrl-btn" onclick={playNext}><SkipForward size={26} fill="currentColor" /></button>
                <button class="ctrl-btn" class:active={repeat !== "off"} onclick={() => (repeat = repeat === "off" ? "all" : repeat === "all" ? "one" : "off")}>
                  {#if repeat === "one"}<Repeat1 size={20} />{:else}<Repeat size={20} />{/if}
                </button>
              </div>
              <div class="np-extra-acts">
                <button class="ghost-btn" class:active-pill={connectedPeers.length > 0} onclick={openConnectModal}>
                  <Laptop size={16} />
                  {activeRemotePeer ? activeRemotePeer.name : "Cihazlar"}
                </button>
                <button class="ghost-btn" onclick={() => toggleLikeTrack(displayTrack!)}>
                  <Heart size={16} fill={likedSet.has(displayTrack.id) ? "currentColor" : "none"} />
                  {likedSet.has(displayTrack.id) ? "Beğenildi" : "Beğen"}
                </button>
                <button class="ghost-btn" onclick={() => handleDownloadTrack(displayTrack!)}>
                  {#if downloadedSet.has(displayTrack.id)}<Check size={16} /> İndirildi{:else}<Download size={16} /> İndir{/if}
                </button>
              </div>
            </div>
          {/if}
        </div>
      {/if}

      {#if !isMobile || npTab === "lyrics"}
        <div class="np-lyrics">
          {#if lyricsLoading}
            <div class="muted-state">Şarkı sözleri aranıyor...</div>
          {:else if parsedSyncedLyrics.length > 0}
            <div class="synced-list large">
              {#each parsedSyncedLyrics as line, idx}
                <button class="lyric-line" class:active={idx === activeLyricIdx} class:past={idx < activeLyricIdx} onclick={() => seekTo(line.time)}>
                  {line.text}
                </button>
              {/each}
            </div>
          {:else if lyrics?.plain}
            <pre class="lyrics-text">{lyrics.plain}</pre>
          {:else}
            <div class="muted-state">Bu şarkı için söz bulunamadı.</div>
          {/if}
        </div>
      {/if}

      {#if isMobile && npTab === "queue"}
        <div class="np-lyrics">
          {#each queue as track, i}
            <div class="rp-track" class:active={i === queueIndex}>
              <button class="rp-track-btn" onclick={() => playTrack(track, queue, i, true)}>
                <img src={track.thumbnail} alt="" class="rp-art" />
                <div class="rp-meta">
                  <div class="truncate rp-title">{track.title}</div>
                  <div class="truncate rp-artist">{track.artist}</div>
                </div>
              </button>
              <button class="rp-del" onclick={() => removeFromQueue(i)}><X size={15} /></button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
{/if}

<!-- CONTEXT MENU -->
{#if ctxMenu}
  <div class="ctx-menu" style="left:{ctxMenu.x}px;top:{ctxMenu.y}px" onclick={(e) => e.stopPropagation()}>
    <button onclick={() => { playTrack(ctxMenu!.track); ctxMenu = null; }}>Hemen Çal</button>
    <button onclick={() => { addToQueue(ctxMenu!.track, true); ctxMenu = null; }}>Sonraki Çal</button>
    <button onclick={() => { addToQueue(ctxMenu!.track, false); ctxMenu = null; }}>Sıraya Ekle</button>
    <button onclick={() => { openArtistFromTrack(ctxMenu!.track); ctxMenu = null; }}>Sanatçıya Git</button>
    <button onclick={() => { handleDownloadTrack(ctxMenu!.track); ctxMenu = null; }}>
      {downloadedSet.has(ctxMenu.track.id) ? "İndirildi" : "İndir (Çevrimdışı)"}
    </button>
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

<!-- IMPORT / PROFILE / CREATE PLAYLIST MODAL (Clean & Zero Technical Jargon) -->
{#if showImportModal}
  <div class="modal-backdrop" onclick={() => !importLoading && (showImportModal = false)}>
    <div class="modal import-modal" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Çalma Listesi</h3>
        <button class="icon-btn small" onclick={() => !importLoading && (showImportModal = false)}><X size={16} /></button>
      </div>

      <div class="modal-tabs">
        <button class:active={importTab === "playlist"} onclick={() => { importTab = "playlist"; importError = ""; }}>Linkten Aktar</button>
        <button class:active={importTab === "profile"} onclick={() => { importTab = "profile"; importError = ""; }}>Profil</button>
        <button class:active={importTab === "new"} onclick={() => { importTab = "new"; importError = ""; }}>Yeni Liste</button>
      </div>

      {#if importTab === "playlist"}
        <div class="modal-sec">
          <div class="m-label">Spotify veya YouTube çalma listesi linki</div>
          <div class="m-row">
            <input
              type="text"
              placeholder="https://open.spotify.com/playlist/... veya youtube.com/playlist?list=..."
              bind:value={importUrl}
              disabled={importLoading}
              onkeydown={(e) => e.key === "Enter" && handleImportPlaylist()}
            />
            <button class="accent-btn" disabled={importLoading || !importUrl.trim()} onclick={handleImportPlaylist}>
              {importLoading ? "Aktarılıyor..." : "İçe Aktar"}
            </button>
          </div>
          {#if importProgress}
            <div class="import-prog-box">
              <div class="ip-text">{importProgress.stage}</div>
              {#if importProgress.total > 0}
                <div class="ip-track">
                  <div class="ip-fill" style="width: {Math.min(100, (importProgress.current / importProgress.total) * 100)}%"></div>
                </div>
              {/if}
            </div>
          {/if}
          {#if importError}<div class="err">{importError}</div>{/if}
        </div>
      {:else if importTab === "profile"}
        <div class="modal-sec">
          <div class="m-label">YouTube veya Spotify profil linki</div>
          <div class="m-row">
            <input
              type="text"
              placeholder="youtube.com/@kullanici veya open.spotify.com/user/..."
              bind:value={profileUrl}
              disabled={profileLoading || importLoading}
              onkeydown={(e) => e.key === "Enter" && handlePreviewProfile()}
            />
            <button class="accent-btn" disabled={profileLoading || importLoading || !profileUrl.trim()} onclick={handlePreviewProfile}>
              {profileLoading ? "Aranıyor..." : "Listeleri Bul"}
            </button>
          </div>
          <div class="m-hint">Yalnızca herkese açık çalma listeleri listelenir.</div>
          {#if importError}<div class="err">{importError}</div>{/if}

          {#if profilePreview}
            <div class="profile-preview-box">
              <div class="pp-head">
                <strong>{profilePreview.profileName}</strong>
                <span>{profilePreview.playlists.length} liste</span>
              </div>
              <div class="pp-list">
                {#each profilePreview.playlists as pl}
                  <label class="pp-item">
                    <input
                      type="checkbox"
                      checked={selectedProfileIds.has(pl.id)}
                      onchange={(e) => {
                        const next = new Set(selectedProfileIds);
                        if ((e.target as HTMLInputElement).checked) next.add(pl.id);
                        else next.delete(pl.id);
                        selectedProfileIds = next;
                      }}
                    />
                    {#if pl.thumbnail}
                      <img src={pl.thumbnail} alt="" class="pp-thumb" />
                    {:else}
                      <div class="pp-thumb placeholder"><Music size={14} /></div>
                    {/if}
                    <div class="pp-meta">
                      <div class="truncate pp-title">{pl.title}</div>
                      {#if pl.subtitle}<div class="truncate pp-sub">{pl.subtitle}</div>{/if}
                    </div>
                  </label>
                {/each}
              </div>
              {#if importProgress}
                <div class="import-prog-box">
                  <div class="ip-text">{importProgress.stage}</div>
                </div>
              {/if}
              <button
                class="accent-btn full-w"
                disabled={importLoading || selectedProfileIds.size === 0}
                onclick={handleImportSelectedProfilePlaylists}
              >
                {importLoading ? "Aktarılıyor..." : `Seçilenleri İçe Aktar (${selectedProfileIds.size})`}
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <div class="modal-sec">
          <div class="m-label">Yeni çalma listesi adı</div>
          <div class="m-row">
            <input
              type="text"
              placeholder="Liste adı..."
              bind:value={newPlaylistName}
              onkeydown={(e) => e.key === "Enter" && handleCreatePlaylist()}
            />
            <button class="accent-btn" disabled={!newPlaylistName.trim()} onclick={handleCreatePlaylist}>Oluştur</button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<!-- CHESTER CONNECT MODAL (Desktop & Mobile — Fully Abstracted, Zero Firewall/Port Jargon) -->
{#if showConnectModal}
  <div class="modal-backdrop" onclick={() => (showConnectModal = false)}>
    <div class="modal connect-modal" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Cihazlar</h3>
        <div class="mh-acts">
          <button class="icon-btn small" onclick={refreshConnectStatus} title="Yenile"><RefreshCw size={15} /></button>
          <button class="icon-btn small" onclick={() => (showConnectModal = false)}><X size={16} /></button>
        </div>
      </div>

      <!-- Current Device -->
      <div class="conn-card" class:active-dev={isPlaying}>
        <div class="conn-card-top">
          <div class="conn-dev-icon">
            {#if isMobile}<Smartphone size={18} />{:else}<Laptop size={18} />{/if}
          </div>
          <div class="conn-dev-meta">
            <div class="conn-dev-name">{connectStatus?.selfName || "Bu Cihaz"}</div>
            <div class="conn-dev-sub">
              {#if isPlaying && currentTrack}
                Çalıyor • {currentTrack.title}
              {:else}
                Bu cihaz
              {/if}
            </div>
          </div>
          {#if isPlaying}
            <button class="conn-stop-btn" onclick={stopLocalPlayback}>Durdur</button>
          {/if}
        </div>
      </div>

      <!-- Other Chester Devices on the Same Wi-Fi -->
      <div class="conn-section-title">Diğer Cihazlar</div>

      {#if connectedPeers.length === 0}
        <div class="conn-empty">
          <p>Aynı Wi-Fi ağındaki diğer Chester Music cihazları burada otomatik görünür.</p>
          <p class="conn-empty-sub">Beğenilerin, listelerin ve çalan müziğin otomatik eşitlenir.</p>
        </div>
      {:else}
        <div class="conn-list">
          {#each connectedPeers as peer}
            <div class="conn-card" class:active-dev={peer.isPlaying}>
              <div class="conn-card-top">
                <div class="conn-dev-icon">
                  {#if peer.platform === "android" || peer.platform === "ios"}
                    <Smartphone size={18} />
                  {:else}
                    <Laptop size={18} />
                  {/if}
                </div>
                <div class="conn-dev-meta">
                  <div class="conn-dev-name">
                    <span class="live-dot"></span> {peer.name}
                  </div>
                  <div class="truncate conn-dev-sub">
                    {#if peer.isPlaying && peer.currentTrack}
                      Çalıyor • {peer.currentTrack.title}
                    {:else}
                      Bağlı ve eşitlendi
                    {/if}
                  </div>
                </div>
              </div>

              <!-- Remote Volume Slider -->
              <div class="conn-vol-row">
                <Volume2 size={14} />
                <input
                  type="range"
                  class="cm-range always-thumb"
                  style="flex:1; --pct: {Math.round(peer.volume * 100)}%"
                  min="0"
                  max="1"
                  step="0.02"
                  value={peer.volume}
                  oninput={(e) =>
                    api
                      .sendPeerCommand(peer.id, {
                        type: "volume",
                        value: parseFloat((e.target as HTMLInputElement).value),
                      })
                      .catch(() => {})}
                />
              </div>

              <div class="conn-actions">
                {#if peer.isPlaying && peer.currentTrack}
                  <button class="accent-btn small-act" onclick={() => pullPlaybackHere(peer)}>
                    Bu Cihazda Çal
                  </button>
                  <button class="conn-stop-btn" onclick={() => stopRemoteDevice(peer)}>
                    Durdur
                  </button>
                {:else if currentTrack}
                  <button class="accent-btn small-act" onclick={() => handoffToPeer(peer)}>
                    Burada Çal
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}

      <!-- Tucked-away Manual Connect / QR Fallback (Clean & Optional) -->
      <div class="conn-footer">
        <button class="conn-help-toggle" onclick={() => (showManualConnect = !showManualConnect)}>
          {showManualConnect ? "Gizle" : "Cihaz görünmüyor mu?"}
        </button>
        {#if showManualConnect}
          <div class="conn-manual-box">
            <div class="m-row">
              <input
                type="text"
                placeholder="Diğer cihazın adresi (ör. 192.168.1.15)"
                bind:value={manualAddress}
                onkeydown={(e) => e.key === "Enter" && handleManualConnect()}
              />
              <button class="ghost-btn" disabled={connectingManual || !manualAddress.trim()} onclick={handleManualConnect}>
                Bağlan
              </button>
            </div>
            {#if !isMobile && connectStatus?.qrSvg}
              <div class="qr-mini-wrap">
                <div class="qr-box">{@html connectStatus.qrSvg}</div>
                <div class="m-hint">Veya telefon kamerasıyla okutarak tarayıcıdan yönet</div>
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}

{#if toast}
  <div class="toast" class:mobile-toast={isMobile}>{toast}</div>
{/if}

<style>
  .shell { display: flex; flex-direction: column; height: 100vh; background: var(--bg); }
  .topbar {
    height: 52px; display: flex; align-items: center; justify-content: space-between;
    padding: 0 10px 0 14px; border-bottom: 1px solid var(--border); gap: 10px; flex-shrink: 0;
  }
  .topbar-left, .topbar-right { display: flex; align-items: center; gap: 4px; }
  .search-wrap {
    flex: 1; max-width: 480px; display: flex; align-items: center;
    background: var(--surface-2); border: 1px solid var(--border); border-radius: 99px;
    padding: 0 14px; height: 36px; gap: 8px; color: var(--text-muted);
  }
  .search-wrap:focus-within { border-color: var(--accent); color: var(--text); }
  .search-wrap input { flex: 1; background: transparent; border: none; outline: none; font-size: 13.5px; color: var(--text); min-width: 0; }
  .clear-btn { color: var(--text-muted); display: flex; }

  .icon-btn {
    width: 34px; height: 34px; border-radius: 8px; display: flex; align-items: center;
    justify-content: center; color: var(--text-muted); transition: background 0.12s, color 0.12s;
  }
  .icon-btn:disabled { opacity: 0.32; cursor: default; }
  .icon-btn:not(:disabled):hover, .icon-btn.active { background: var(--surface-2); color: var(--text); }
  .icon-btn.small { width: 28px; height: 28px; }

  .update-pill {
    display: flex; align-items: center; gap: 5px; background: var(--accent);
    color: #0a0b0d; padding: 5px 12px; border-radius: 99px; font-size: 12px; font-weight: 700;
  }

  .win-controls { display: flex; margin-left: 6px; }
  .win-btn { width: 36px; height: 32px; border-radius: 6px; display: flex; align-items: center; justify-content: center; color: var(--text-muted); }
  .win-btn:hover { background: var(--surface-2); color: var(--text); }
  .win-btn.close:hover { background: #dc2626; color: #fff; }

  .body-grid { flex: 1; display: flex; min-height: 0; }
  .sidebar {
    width: 236px; background: var(--surface); border-right: 1px solid var(--border);
    display: flex; flex-direction: column; padding: 12px 10px; flex-shrink: 0; transition: width 0.15s ease;
  }
  .sidebar.collapsed { width: 66px; align-items: center; }

  .brand { display: flex; align-items: center; gap: 10px; padding: 2px 6px 14px; }
  .brand-logo { width: 28px; height: 28px; object-fit: contain; flex-shrink: 0; }
  .brand-name { font-weight: 700; font-size: 15.5px; letter-spacing: -0.02em; }

  .nav-list { display: flex; flex-direction: column; gap: 4px; width: 100%; }
  .nav-item { display: flex; align-items: center; gap: 12px; padding: 9px 10px; border-radius: 8px; color: var(--text-muted); font-weight: 500; width: 100%; }
  .nav-item:hover { background: var(--surface-2); color: var(--text); }
  .nav-item.active { background: var(--accent-dim); color: var(--accent); }
  .nav-item .count { margin-left: auto; font-size: 11.5px; opacity: 0.75; }

  .sidebar-divider { height: 1px; background: var(--border); margin: 12px 4px; width: calc(100% - 8px); }
  .lib-header { display: flex; align-items: center; justify-content: space-between; padding: 0 8px 8px; font-size: 11.5px; font-weight: 600; color: var(--text-subtle); text-transform: uppercase; letter-spacing: 0.05em; width: 100%; }
  .playlist-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 3px; width: 100%; }
  .pl-item { display: flex; align-items: center; gap: 10px; padding: 6px 8px; border-radius: 8px; text-align: left; width: 100%; }
  .pl-item:hover { background: var(--surface-2); }
  .pl-item.active { background: var(--surface-hover); }
  .pl-thumb { width: 36px; height: 36px; border-radius: 6px; object-fit: cover; flex-shrink: 0; background: var(--surface-2); }
  .pl-thumb.placeholder { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); }
  .pl-meta { min-width: 0; }
  .pl-name { font-size: 13.5px; font-weight: 500; }
  .pl-sub { font-size: 11.5px; color: var(--text-subtle); }

  .main-view { flex: 1; overflow-y: auto; min-width: 0; }
  .page { padding: 24px 28px 44px; max-width: 1360px; min-height: 100%; }
  .ambient-top { background: radial-gradient(ellipse 85% 260px at 22% 0%, var(--page-tint, var(--accent-dim)), transparent 74%); }
  .home-header { display: flex; flex-direction: column; gap: 14px; margin-bottom: 22px; }
  .greeting, .page-title { font-size: 28px; font-weight: 800; letter-spacing: -0.025em; }
  .mood-bar { display: flex; flex-wrap: nowrap; overflow-x: auto; gap: 8px; padding-bottom: 4px; }
  .mood-chip { padding: 6px 14px; border-radius: 99px; background: var(--surface-2); white-space: nowrap; flex-shrink: 0; border: 1px solid var(--border); font-size: 13px; color: var(--text-muted); font-weight: 500; }
  .mood-chip:hover { background: var(--surface-hover); color: var(--text); }
  .mood-chip.active { background: var(--accent); color: #0a0b0d; font-weight: 700; border-color: var(--accent); }

  .mood-banner {
    display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 20px 24px;
    border-radius: 14px; margin-bottom: 24px; flex-wrap: wrap;
    background: linear-gradient(120deg, color-mix(in srgb, var(--mood-tint) 22%, var(--surface)), var(--surface));
    border: 1px solid var(--border);
  }
  .mood-banner h2 { font-size: 26px; font-weight: 800; margin: 4px 0; }
  .mood-banner p { font-size: 13.5px; color: var(--text-muted); }

  .mood-tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(215px, 1fr)); gap: 10px; }
  .mood-tile { display: flex; align-items: stretch; text-align: left; overflow: hidden; background: var(--surface); border: 1px solid var(--border); border-radius: 10px; transition: background 0.14s, transform 0.14s; }
  .mood-tile:hover { background: var(--surface-hover); transform: translateY(-1px); }
  .tile-bar { width: 5px; background: var(--tile-tint); flex-shrink: 0; }
  .tile-body { padding: 12px 14px; min-width: 0; }
  .tile-title { font-weight: 700; font-size: 14px; margin-bottom: 3px; }
  .tile-desc { font-size: 12px; color: var(--text-muted); }

  .shelf-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 14px; gap: 12px; }
  .shelf-head h2 { margin-bottom: 0; }
  .see-all { font-size: 12.5px; font-weight: 600; color: var(--accent); padding: 4px 8px; border-radius: 6px; }
  .see-all:hover { background: var(--accent-dim); }
  .rank-pill, .kind-pill {
    position: absolute; left: 8px; top: 8px; background: rgba(10, 11, 13, 0.84);
    color: var(--accent); font-size: 10.5px; font-weight: 800; padding: 2px 7px; border-radius: 6px;
    border: 1px solid rgba(255, 255, 255, 0.12); letter-spacing: 0.04em;
  }

  .top-res-grid { margin-bottom: 24px; }
  .top-result-card {
    background: var(--surface); border: 1px solid var(--border); border-radius: 14px;
    padding: 18px 20px; max-width: 420px; cursor: pointer; transition: background 0.14s;
  }
  .top-result-card:hover { background: var(--surface-hover); }
  .top-res-img { width: 88px; height: 88px; border-radius: 10px; object-fit: cover; margin: 10px 0; display: block; }
  .top-result-card h2 { font-size: 22px; font-weight: 800; margin-bottom: 4px; }
  .top-result-card p { font-size: 13px; color: var(--text-muted); }

  .quick-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 10px; margin-bottom: 28px; }
  .quick-card { display: flex; align-items: center; gap: 12px; background: rgba(255, 255, 255, 0.04); border: 1px solid var(--border); border-radius: 10px; overflow: hidden; padding-right: 12px; cursor: pointer; text-align: left; transition: background 0.14s, transform 0.14s; }
  .quick-card:hover { background: var(--surface-hover); transform: translateY(-1px); }
  .quick-img { width: 56px; height: 56px; object-fit: cover; flex-shrink: 0; }
  .quick-text { flex: 1; min-width: 0; }
  .quick-title { font-weight: 600; font-size: 13.5px; }
  .quick-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .quick-play { width: 36px; height: 36px; border-radius: 50%; background: var(--accent); color: #0a0b0d; display: flex; align-items: center; justify-content: center; opacity: 0; transition: opacity 0.12s; }
  .quick-card:hover .quick-play { opacity: 1; }

  .shelf { margin-bottom: 30px; }
  .shelf h2 { font-size: 19px; font-weight: 700; margin-bottom: 14px; letter-spacing: -0.015em; }
  .card-row { display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 14px; }
  .music-card { background: var(--surface); border: 1px solid var(--border); border-radius: 12px; padding: 12px; cursor: pointer; transition: background 0.15s, transform 0.15s, border-color 0.15s; }
  .music-card:hover { background: var(--surface-hover); transform: translateY(-2px); border-color: rgba(255, 255, 255, 0.12); }
  .artist-card { text-align: center; }
  .card-art-wrap { position: relative; margin-bottom: 10px; }
  .card-art { width: 100%; aspect-ratio: 1; border-radius: 8px; object-fit: cover; display: block; background: var(--surface-2); }
  .round-art { border-radius: 50% !important; }
  .card-play { position: absolute; right: 8px; bottom: 8px; width: 42px; height: 42px; border-radius: 50%; background: var(--accent); color: #0a0b0d; display: flex; align-items: center; justify-content: center; opacity: 0; transform: translateY(5px); transition: opacity 0.14s, transform 0.14s; box-shadow: 0 8px 20px rgba(0, 0, 0, 0.5); }
  .music-card:hover .card-play { opacity: 1; transform: translateY(0); }
  .card-title { font-weight: 600; font-size: 13.5px; margin-bottom: 3px; }
  .card-sub { font-size: 12px; color: var(--text-muted); text-align: left; max-width: 100%; display: block; }
  .artist-card .card-sub { text-align: center; }

  .artist-link { color: var(--text-muted); text-align: left; max-width: 100%; display: inline-block; }
  .artist-link:hover { color: var(--accent); text-decoration: underline; }
  .strong-artist { color: var(--text); font-weight: 600; }

  .hero { display: flex; align-items: flex-end; gap: 22px; margin-bottom: 26px; }
  .hero-art { width: 172px; height: 172px; border-radius: 14px; object-fit: cover; flex-shrink: 0; box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45); }
  .liked-hero { background: linear-gradient(135deg, var(--accent), #241e10); color: #0a0b0d; display: flex; align-items: center; justify-content: center; }
  .hero-tag { font-size: 11px; font-weight: 700; letter-spacing: 0.08em; color: var(--accent); }
  .hero-info h1 { font-size: 34px; font-weight: 800; margin: 4px 0 6px; letter-spacing: -0.02em; }
  .hero-info p { color: var(--text-muted); margin-bottom: 14px; }
  .hero-meta-row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .hero-btns { display: flex; gap: 10px; flex-wrap: wrap; }
  .primary-play { display: inline-flex; align-items: center; gap: 8px; background: var(--accent); color: #0a0b0d; font-weight: 700; padding: 10px 24px; border-radius: 99px; }
  .primary-play.small-btn { padding: 8px 14px; font-size: 13px; }
  .ghost-btn { display: inline-flex; align-items: center; gap: 6px; background: var(--surface-2); border: 1px solid var(--border); padding: 9px 16px; border-radius: 99px; font-size: 13px; }

  .track-table { display: flex; flex-direction: column; }
  .track-head, .track-row { display: grid; grid-template-columns: 36px 1fr 200px 148px; align-items: center; gap: 12px; padding: 8px 12px; }
  .track-head { font-size: 11.5px; font-weight: 600; color: var(--text-subtle); border-bottom: 1px solid var(--border); margin-bottom: 4px; }
  .track-head .right { text-align: right; }
  .track-row { border-radius: 8px; cursor: pointer; transition: background 0.1s; }
  .track-row:hover { background: var(--surface-2); }
  .track-row.playing .row-title { color: var(--accent); }
  .idx { color: var(--text-subtle); font-size: 13px; }
  .track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .row-art { width: 42px; height: 42px; border-radius: 6px; object-fit: cover; flex-shrink: 0; background: var(--surface-2); }
  .track-text { min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .row-title { font-weight: 500; font-size: 14px; max-width: 100%; }
  .row-artist { font-size: 12.5px; }
  .row-album { font-size: 13px; color: var(--text-muted); }
  .row-actions { display: flex; align-items: center; justify-content: flex-end; gap: 10px; }
  .row-dur { font-size: 12.5px; color: var(--text-subtle); font-variant-numeric: tabular-nums; min-width: 34px; text-align: right; }
  .mini-act { color: var(--text-subtle); display: flex; align-items: center; padding: 3px; border-radius: 6px; }
  .mini-act:hover { color: var(--text); background: rgba(255, 255, 255, 0.06); }
  .mini-act.liked, .mini-act.done { color: var(--accent); }

  .right-panel { width: 310px; background: var(--surface); border-left: 1px solid var(--border); display: flex; flex-direction: column; flex-shrink: 0; }
  .rp-header { display: flex; align-items: center; justify-content: space-between; padding: 14px 16px; font-weight: 600; border-bottom: 1px solid var(--border); }
  .rp-head-btns { display: flex; align-items: center; gap: 6px; }
  .clear-q { font-size: 12px; color: var(--text-muted); padding: 4px 8px; border-radius: 6px; }
  .clear-q:hover { background: var(--surface-2); color: var(--text); }
  .rp-list { flex: 1; overflow-y: auto; padding: 8px; display: flex; flex-direction: column; gap: 2px; }
  .rp-track { display: flex; align-items: center; border-radius: 8px; padding-right: 6px; }
  .rp-track:hover { background: var(--surface-2); }
  .rp-track.active { background: var(--accent-dim); }
  .rp-track-btn { flex: 1; display: flex; align-items: center; gap: 10px; padding: 6px 8px; text-align: left; min-width: 0; }
  .rp-art { width: 38px; height: 38px; border-radius: 6px; object-fit: cover; flex-shrink: 0; }
  .rp-meta { min-width: 0; }
  .rp-title { font-size: 13px; font-weight: 500; }
  .rp-artist { font-size: 11.5px; color: var(--text-muted); }
  .rp-controls { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
  .rp-del { color: var(--text-subtle); padding: 4px; border-radius: 4px; font-size: 12px; }
  .rp-del:hover { color: var(--text); background: var(--surface-hover); }

  .lyrics-box { flex: 1; overflow-y: auto; padding: 18px; }
  .lyrics-text { white-space: pre-wrap; font-family: inherit; font-size: 14.5px; line-height: 1.75; color: var(--text); }
  .synced-list { display: flex; flex-direction: column; gap: 10px; }
  .synced-list.large .lyric-line { font-size: 20px; }
  .lyric-line { text-align: left; font-size: 15px; line-height: 1.5; color: var(--text-subtle); transition: color 0.15s, transform 0.15s; }
  .lyric-line.past { color: var(--text-muted); }
  .lyric-line.active { color: var(--accent); font-weight: 700; transform: scale(1.02); transform-origin: left; }

  .player-bar {
    height: 78px; background: var(--surface); border-top: 1px solid var(--border);
    display: grid; grid-template-columns: 1fr 1.35fr 1fr; align-items: center; padding: 0 18px; gap: 16px; flex-shrink: 0;
  }
  .pb-left { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .pb-art-btn { display: flex; border-radius: 8px; overflow: hidden; flex-shrink: 0; }
  .pb-art { width: 50px; height: 50px; object-fit: cover; }
  .pb-info { min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .pb-title { font-weight: 600; font-size: 13.5px; max-width: 100%; }
  .pb-artist { font-size: 12px; }
  .pb-empty { font-size: 13px; color: var(--text-subtle); }

  .pb-center { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .pb-controls { display: flex; align-items: center; gap: 14px; }
  .ctrl-btn { color: var(--text-muted); display: flex; align-items: center; justify-content: center; padding: 4px; position: relative; }
  .ctrl-btn:hover, .ctrl-btn.active { color: var(--accent); }
  .q-badge { position: absolute; top: -4px; right: -6px; background: var(--accent); color: #0a0b0d; font-size: 10px; font-weight: 700; padding: 1px 4px; border-radius: 99px; }
  .play-circle { width: 38px; height: 38px; border-radius: 50%; background: var(--accent); color: #0a0b0d; display: flex; align-items: center; justify-content: center; }
  .play-circle.big-play { width: 56px; height: 56px; }
  .progress-row { display: flex; align-items: center; gap: 10px; width: 100%; max-width: 520px; }
  .time { font-size: 11px; color: var(--text-subtle); font-variant-numeric: tabular-nums; min-width: 32px; }
  .seek-bar, .vol-bar { accent-color: var(--accent); height: 4px; cursor: pointer; }
  .seek-bar { flex: 1; }
  .vol-bar { width: 88px; }
  .pb-right { display: flex; align-items: center; justify-content: flex-end; gap: 10px; }

  .np-overlay {
    position: fixed; inset: 52px 0 78px 0; z-index: 600;
    background: radial-gradient(circle at 28% 22%, var(--np-tint, var(--accent-dim)), var(--bg) 70%);
    display: flex; flex-direction: column; padding: 20px 32px 32px;
  }
  .np-topbar { display: flex; align-items: center; justify-content: space-between; margin-bottom: 16px; }
  .np-tabs { display: flex; gap: 6px; }
  .np-tabs button { padding: 6px 12px; border-radius: 99px; font-size: 12.5px; color: var(--text-muted); background: var(--surface-2); }
  .np-tabs button.active { background: var(--accent); color: #0a0b0d; font-weight: 700; }
  .np-close { color: var(--text-muted); padding: 8px; border-radius: 8px; }
  .np-close:hover { background: var(--surface-2); color: var(--text); }
  .np-grid { flex: 1; display: grid; grid-template-columns: 340px 1fr; gap: 48px; width: 100%; max-width: 1040px; margin: 0 auto; min-height: 0; align-items: center; }
  .np-left { text-align: center; }
  .np-art { width: 290px; height: 290px; border-radius: 18px; object-fit: cover; box-shadow: 0 20px 50px rgba(0, 0, 0, 0.6); margin-bottom: 18px; }
  .np-title { font-size: 24px; font-weight: 800; margin-bottom: 6px; }
  .np-artist { font-size: 15px; }
  .np-lyrics { height: 100%; overflow-y: auto; padding: 12px 4px; }
  .np-mobile-controls { margin-top: 22px; display: flex; flex-direction: column; gap: 18px; width: 100%; }
  .np-btns { display: flex; align-items: center; justify-content: center; gap: 22px; }
  .np-extra-acts { display: flex; justify-content: center; gap: 12px; }

  .settings-page { max-width: 760px; }
  .setting-card { background: var(--surface); border: 1px solid var(--border); border-radius: 12px; padding: 18px 20px; margin-bottom: 16px; }
  .setting-card h3 { font-size: 14px; font-weight: 700; color: var(--accent); margin-bottom: 14px; }
  .eq-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  .eq-head h3 { margin-bottom: 0; }
  .eq-sliders { display: grid; grid-template-columns: repeat(5, 1fr); gap: 10px; margin-top: 10px; }
  .eq-col { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .eq-col input { width: 100%; accent-color: var(--accent); }
  .eq-db { font-size: 11.5px; color: var(--accent); font-weight: 600; }
  .eq-freq { font-size: 11.5px; color: var(--text-muted); }
  .upd-btns { display: flex; gap: 8px; flex-wrap: wrap; }

  .setting-row { display: flex; align-items: center; justify-content: space-between; padding: 10px 0; border-top: 1px solid var(--border); gap: 12px; flex-wrap: wrap; }
  .setting-row:first-of-type { border-top: none; padding-top: 0; }
  .s-label { font-weight: 500; font-size: 14px; }
  .s-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .preset-row { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; }
  .preset-chip { display: flex; align-items: center; gap: 8px; padding: 7px 12px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--border); font-size: 12.5px; }
  .preset-chip.selected { border-color: var(--accent); color: var(--accent); }
  .swatch { width: 16px; height: 16px; border-radius: 50%; border: 2px solid; display: flex; align-items: center; justify-content: center; }
  .swatch-dot { width: 6px; height: 6px; border-radius: 50%; }
  .color-inputs { display: flex; gap: 18px; }
  .color-inputs label { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--text-muted); }
  .seg-group { display: flex; background: var(--surface-2); padding: 3px; border-radius: 8px; gap: 2px; }
  .seg-btn { padding: 6px 12px; border-radius: 6px; font-size: 12.5px; color: var(--text-muted); }
  .seg-btn.active { background: var(--accent); color: #0a0b0d; font-weight: 600; }
  .toggle { width: 18px; height: 18px; accent-color: var(--accent); cursor: pointer; }

  .ctx-menu { position: fixed; z-index: 999; background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px; padding: 6px; min-width: 204px; box-shadow: 0 12px 32px rgba(0, 0, 0, 0.6); display: flex; flex-direction: column; }
  .ctx-menu button { text-align: left; padding: 8px 10px; border-radius: 6px; font-size: 13px; }
  .ctx-menu button:hover { background: var(--surface-hover); color: var(--accent); }
  .ctx-sep { height: 1px; background: var(--border); margin: 4px 0; }

  .modal-backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.65); display: flex; align-items: center; justify-content: center; z-index: 1000; }
  .modal { width: 480px; max-width: 92vw; background: var(--surface); border: 1px solid var(--border); border-radius: 14px; padding: 20px; }
  .modal-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 16px; }
  .modal-sec { margin-bottom: 16px; }
  .m-label { font-size: 12.5px; color: var(--text-muted); margin-bottom: 8px; }
  .m-row { display: flex; gap: 8px; }
  .m-row input { flex: 1; background: var(--surface-2); border: 1px solid var(--border); border-radius: 8px; padding: 9px 12px; outline: none; min-width: 0; }
  .accent-btn { background: var(--accent); color: #0a0b0d; font-weight: 700; padding: 9px 16px; border-radius: 8px; white-space: nowrap; }
  .err { color: #f87171; font-size: 12px; margin-top: 6px; }
  .qr-box { background: #fff; padding: 12px; border-radius: 12px; display: inline-block; margin-bottom: 10px; }
  .muted-state { color: var(--text-muted); padding: 24px 0; font-size: 14px; }
  .toast { position: fixed; bottom: 96px; left: 50%; transform: translateX(-50%); background: var(--surface-2); border: 1px solid var(--accent); color: var(--text); padding: 9px 18px; border-radius: 99px; font-size: 13px; z-index: 1200; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); white-space: nowrap; }

  .mobile-header {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: calc(10px + env(safe-area-inset-top, 0px)) 14px 10px;
    background: var(--bg); border-bottom: 1px solid var(--border); flex-shrink: 0;
  }
  .mh-left, .mh-right { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .mh-title { font-size: 20px; font-weight: 800; letter-spacing: -0.02em; }

  .search-hub-box {
    display: flex; align-items: center; gap: 10px;
    background: var(--surface-2); border: 1px solid var(--border); border-radius: 12px;
    padding: 0 14px; height: 46px; margin-bottom: 22px; color: var(--text-muted);
  }
  .search-hub-box:focus-within { border-color: var(--accent); color: var(--text); }
  .search-hub-box input { flex: 1; background: transparent; border: none; outline: none; font-size: 15px; color: var(--text); min-width: 0; }

  .recent-chips { display: flex; flex-wrap: wrap; gap: 8px; }
  .recent-chip { display: inline-flex; align-items: center; background: var(--surface-2); border: 1px solid var(--border); border-radius: 99px; overflow: hidden; }
  .rc-text { padding: 6px 10px 6px 14px; font-size: 13px; color: var(--text); }
  .rc-del { padding: 6px 10px 6px 4px; color: var(--text-subtle); display: flex; }
  .rc-del:hover { color: var(--text); }

  .featured-browse-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 10px; }
  .featured-tile {
    display: flex; align-items: center; gap: 14px; padding: 16px 18px; border-radius: 12px;
    background: linear-gradient(125deg, color-mix(in srgb, var(--tile-tint) 24%, var(--surface)), var(--surface));
    border: 1px solid var(--border); text-align: left; color: var(--text);
  }
  .featured-tile:hover { border-color: var(--tile-tint); }
  .ft-title { font-weight: 700; font-size: 15px; }
  .ft-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  .lib-row-item {
    display: flex; align-items: center; gap: 14px; width: 100%; padding: 8px 6px;
    border-radius: 10px; text-align: left; margin-bottom: 4px;
  }
  .lib-row-item:hover { background: var(--surface-2); }
  .lib-row-thumb { width: 56px; height: 56px; border-radius: 8px; object-fit: cover; flex-shrink: 0; }
  .add-thumb { background: var(--surface-2); border: 1px dashed var(--border); display: flex; align-items: center; justify-content: center; color: var(--accent); }
  .lib-row-meta { min-width: 0; flex: 1; }
  .lib-row-title { font-weight: 600; font-size: 15px; }
  .lib-row-sub { font-size: 12.5px; color: var(--text-muted); margin-top: 2px; }

  .mini-progress {
    position: absolute; top: 0; left: 0; height: 2px; background: var(--accent); pointer-events: none;
  }

  .mobile-nav {
    display: grid; grid-template-columns: repeat(3, 1fr); background: var(--surface);
    border-top: 1px solid var(--border); padding: 8px 4px calc(10px + env(safe-area-inset-bottom, 0px)); flex-shrink: 0;
  }
  .mobile-nav button { display: flex; flex-direction: column; align-items: center; gap: 4px; color: var(--text-muted); font-size: 11px; font-weight: 500; padding: 2px 0; }
  .mobile-nav button.active { color: var(--accent); font-weight: 700; }

  .mobile-app .page { padding: 14px 14px 28px; }
  .mobile-app .greeting, .mobile-app .page-title { font-size: 22px; }
  .mobile-app .hero { flex-direction: column; align-items: flex-start; gap: 12px; }
  .mobile-app .hero-art { width: 130px; height: 130px; }
  .mobile-app .hero-info h1 { font-size: 24px; }
  .mobile-app .card-row { grid-template-columns: repeat(auto-fill, minmax(136px, 1fr)); gap: 10px; }
  .mobile-app .track-head, .mobile-app .track-row { grid-template-columns: 26px 1fr 110px; gap: 8px; padding: 8px 6px; }
  .mobile-app .track-head span:nth-child(3), .mobile-app .row-album { display: none; }
  .mobile-app .player-bar {
    position: relative; height: auto; padding: 10px 12px; grid-template-columns: 1fr auto; gap: 10px;
    margin: 0 10px 8px; border-radius: 14px; border: 1px solid var(--border-strong);
    background: var(--surface-2); box-shadow: 0 10px 28px rgba(0, 0, 0, 0.48); overflow: hidden;
  }
  .mobile-app .pb-right, .mobile-app .progress-row { display: none; }
  .mobile-app .pb-center { align-items: flex-end; }
  .mobile-app .pb-art { width: 44px; height: 44px; border-radius: 8px; }
  .np-overlay.mobile-np { inset: 0; padding: calc(14px + env(safe-area-inset-top, 0px)) 18px calc(20px + env(safe-area-inset-bottom, 0px)); }
  .np-overlay.mobile-np .np-grid { grid-template-columns: 1fr; gap: 16px; }
  .np-overlay.mobile-np .np-art { width: 248px; height: 248px; }
  .toast.mobile-toast { bottom: 148px; }

  /* v4.0.0 Consistent Refined Elements: Connect, Visible Import, Device Name */
  .live-dot {
    width: 7px; height: 7px; border-radius: 50%; background: var(--accent);
    display: inline-block; flex-shrink: 0;
  }
  .conn-dot-mini {
    position: absolute; top: 1px; right: 1px; width: 6px; height: 6px;
    border-radius: 50%; background: var(--accent);
  }
  .connect-pill {
    display: inline-flex; align-items: center; gap: 7px; max-width: 150px;
    padding: 5px 11px; border-radius: 99px; font-size: 12px; font-weight: 600;
    background: var(--accent-dim); color: var(--accent); border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .connect-chip-sm {
    position: relative; width: 34px; height: 34px; border-radius: 99px;
    display: flex; align-items: center; justify-content: center;
    color: var(--text-muted); background: var(--surface-2); border: 1px solid var(--border);
  }
  .connect-chip-sm.online { color: var(--accent); border-color: color-mix(in srgb, var(--accent) 45%, transparent); background: var(--accent-dim); }
  .connect-chip-sm .live-dot { position: absolute; top: 5px; right: 5px; width: 6px; height: 6px; }

  .sidebar-import-btn {
    display: flex; align-items: center; justify-content: center; gap: 8px;
    width: 100%; padding: 9px 12px; margin-bottom: 12px; border-radius: 10px;
    background: var(--surface-2); border: 1px solid var(--border-strong);
    color: var(--accent); font-size: 13px; font-weight: 600; transition: background 0.14s, border-color 0.14s;
  }
  .sidebar-import-btn:hover { background: var(--accent-dim); border-color: var(--accent); }
  .sidebar-import-btn.collapsed { padding: 9px 0; }

  .mobile-import-card {
    display: flex; align-items: center; gap: 12px; width: 100%; padding: 13px 14px;
    margin-bottom: 16px; border-radius: 14px; text-align: left;
    background: linear-gradient(120deg, var(--accent-dim), var(--surface));
    border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--border));
    color: var(--text);
  }
  .mic-icon {
    width: 40px; height: 40px; border-radius: 10px; flex-shrink: 0;
    background: var(--accent); color: #0a0b0d; display: flex; align-items: center; justify-content: center;
  }
  .mic-text { flex: 1; min-width: 0; }
  .mic-title { font-weight: 700; font-size: 14px; }
  .mic-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  .pb-remote-sub { font-size: 11.5px; color: var(--accent); font-weight: 600; text-align: left; }
  .player-bar.remote-active { border-top-color: color-mix(in srgb, var(--accent) 45%, var(--border)); }
  .np-remote-pill {
    display: inline-flex; align-items: center; gap: 7px; margin-top: 10px;
    padding: 5px 12px; border-radius: 99px; font-size: 12px; font-weight: 600;
    background: var(--accent-dim); color: var(--accent);
  }
  .ghost-btn.active-pill { border-color: var(--accent); color: var(--accent); background: var(--accent-dim); }

  .device-name-input {
    background: var(--surface-2); border: 1px solid var(--border-strong); border-radius: 8px;
    padding: 7px 11px; font-size: 13px; outline: none; width: 185px;
  }
  .device-name-input:focus { border-color: var(--accent); }

  .import-modal { width: 500px; }
  .modal-tabs {
    display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px;
    background: var(--surface-2); padding: 4px; border-radius: 10px; margin-bottom: 16px;
  }
  .modal-tabs button {
    padding: 8px 10px; border-radius: 7px; font-size: 12.5px; font-weight: 500; color: var(--text-muted);
  }
  .modal-tabs button.active { background: var(--accent); color: #0a0b0d; font-weight: 700; }
  .m-hint { font-size: 12px; color: var(--text-subtle); margin-top: 8px; }
  .import-prog-box { margin-top: 12px; padding: 10px 12px; border-radius: 10px; background: var(--surface-2); border: 1px solid var(--border); }
  .ip-text { font-size: 12.5px; color: var(--text-muted); margin-bottom: 8px; }
  .ip-track { height: 5px; border-radius: 99px; background: rgba(255, 255, 255, 0.1); overflow: hidden; }
  .ip-fill { height: 100%; border-radius: 99px; background: var(--accent); transition: width 0.2s ease; }

  .profile-preview-box {
    margin-top: 14px; padding: 12px; border-radius: 12px; background: var(--surface-2);
    border: 1px solid var(--border); display: flex; flex-direction: column; gap: 10px;
  }
  .pp-head { display: flex; align-items: center; justify-content: space-between; font-size: 13px; }
  .pp-head span { color: var(--text-muted); font-size: 12px; }
  .pp-list { max-height: 210px; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }
  .pp-item {
    display: flex; align-items: center; gap: 10px; padding: 6px 8px; border-radius: 8px;
    background: rgba(255, 255, 255, 0.03); cursor: pointer;
  }
  .pp-item input { accent-color: var(--accent); width: 15px; height: 15px; flex-shrink: 0; }
  .pp-thumb { width: 36px; height: 36px; border-radius: 6px; object-fit: cover; flex-shrink: 0; background: var(--surface); }
  .pp-thumb.placeholder { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); }
  .pp-meta { min-width: 0; flex: 1; }
  .pp-title { font-size: 13px; font-weight: 600; }
  .pp-sub { font-size: 11.5px; color: var(--text-muted); }
  .full-w { width: 100%; text-align: center; }

  .connect-modal { width: 430px; }
  .mh-acts { display: flex; align-items: center; gap: 4px; }
  .conn-section-title {
    font-size: 11.5px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em;
    color: var(--text-subtle); margin: 14px 0 8px;
  }
  .conn-list { display: flex; flex-direction: column; gap: 10px; max-height: 280px; overflow-y: auto; }
  .conn-card {
    background: var(--surface-2); border: 1px solid var(--border); border-radius: 12px;
    padding: 12px 14px; display: flex; flex-direction: column; gap: 10px;
  }
  .conn-card.active-dev { border-color: color-mix(in srgb, var(--accent) 55%, var(--border)); background: color-mix(in srgb, var(--accent-dim) 45%, var(--surface-2)); }
  .conn-card-top { display: flex; align-items: center; gap: 11px; }
  .conn-dev-icon {
    width: 36px; height: 36px; border-radius: 10px; background: rgba(255, 255, 255, 0.06);
    display: flex; align-items: center; justify-content: center; color: var(--accent); flex-shrink: 0;
  }
  .conn-dev-meta { flex: 1; min-width: 0; }
  .conn-dev-name { font-size: 13.5px; font-weight: 700; display: flex; align-items: center; gap: 7px; }
  .conn-dev-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .conn-vol-row { display: flex; align-items: center; gap: 10px; color: var(--text-muted); }
  .conn-actions { display: flex; gap: 8px; flex-wrap: wrap; }
  .accent-btn.small-act { padding: 7px 13px; font-size: 12.5px; }
  .conn-stop-btn {
    padding: 7px 12px; border-radius: 8px; font-size: 12.5px; font-weight: 600;
    background: rgba(248, 113, 113, 0.14); color: #fca5a5; border: 1px solid rgba(248, 113, 113, 0.3);
  }
  .conn-stop-btn:hover { background: rgba(248, 113, 113, 0.24); }
  .conn-empty {
    padding: 16px 14px; border-radius: 12px; background: var(--surface-2); border: 1px solid var(--border);
    font-size: 13px; color: var(--text-muted); line-height: 1.5;
  }
  .conn-empty-sub { font-size: 12px; color: var(--text-subtle); margin-top: 4px; }
  .conn-footer { margin-top: 14px; border-top: 1px solid var(--border); padding-top: 10px; text-align: center; }
  .conn-help-toggle { font-size: 12px; color: var(--text-muted); padding: 4px 8px; }
  .conn-help-toggle:hover { color: var(--accent); }
  .conn-manual-box { margin-top: 10px; display: flex; flex-direction: column; gap: 12px; text-align: left; }
  .qr-mini-wrap { text-align: center; padding-top: 4px; }

  /* Local Profile & Listening Stats */
  .avatar-mini-btn {
    width: 34px; height: 34px; border-radius: 50%; overflow: hidden;
    display: flex; align-items: center; justify-content: center;
    background: var(--surface-2); border: 1px solid var(--border); color: var(--text-muted);
  }
  .avatar-mini-img { width: 100%; height: 100%; object-fit: cover; }

  .sidebar-profile-btn {
    display: flex; align-items: center; gap: 10px; width: 100%; padding: 7px 8px;
    border-radius: 10px; text-align: left; transition: background 0.12s;
  }
  .sidebar-profile-btn:hover, .sidebar-profile-btn.active { background: var(--surface-2); }
  .sidebar-profile-btn.collapsed { justify-content: center; padding: 7px 0; }
  .sp-avatar { width: 34px; height: 34px; border-radius: 50%; object-fit: cover; flex-shrink: 0; background: var(--surface-2); }
  .sp-avatar.placeholder { display: flex; align-items: center; justify-content: center; color: var(--accent); border: 1px solid var(--border-strong); }
  .sp-meta { min-width: 0; }
  .sp-name { font-size: 13px; font-weight: 600; }
  .sp-sub { font-size: 11px; color: var(--text-subtle); }

  .profile-hero { display: flex; align-items: center; gap: 20px; margin-bottom: 24px; flex-wrap: wrap; }
  .profile-avatar-btn { position: relative; width: 104px; height: 104px; border-radius: 50%; overflow: hidden; flex-shrink: 0; border: 2px solid color-mix(in srgb, var(--accent) 45%, var(--border)); }
  .profile-avatar-img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .profile-avatar-img.placeholder { background: var(--surface-2); color: var(--accent); display: flex; align-items: center; justify-content: center; }
  .avatar-edit-badge {
    position: absolute; inset: auto 0 0 0; padding: 4px 0; font-size: 11px; font-weight: 600;
    background: rgba(10, 11, 13, 0.78); color: var(--text); text-align: center;
  }
  .profile-hero-info { min-width: 0; flex: 1; }
  .profile-name-input {
    display: block; width: 100%; max-width: 340px; margin: 4px 0 6px;
    font-size: 28px; font-weight: 800; letter-spacing: -0.02em;
    background: transparent; border: none; border-bottom: 1px solid transparent; outline: none;
  }
  .profile-name-input:hover, .profile-name-input:focus { border-bottom-color: var(--accent); }
  .profile-hero-info p { font-size: 13px; color: var(--text-muted); }

  .stat-cards-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-bottom: 16px; }
  .stat-card {
    background: var(--surface); border: 1px solid var(--border); border-radius: 12px;
    padding: 16px 18px; display: flex; flex-direction: column; gap: 6px;
  }
  .stat-label { font-size: 12px; color: var(--text-muted); }
  .stat-val { font-size: 24px; font-weight: 800; color: var(--accent); letter-spacing: -0.02em; }
  .peak-hour-banner {
    display: inline-block; padding: 8px 14px; border-radius: 99px; margin-bottom: 24px;
    background: var(--surface); border: 1px solid var(--border); font-size: 13px; color: var(--text-muted);
  }
  .peak-hour-banner strong { color: var(--text); }

  .stat-list { display: flex; flex-direction: column; gap: 6px; }
  .stat-row {
    display: flex; align-items: center; gap: 12px; width: 100%; padding: 9px 12px;
    border-radius: 10px; background: var(--surface); border: 1px solid var(--border);
    text-align: left; color: var(--text); transition: background 0.12s;
  }
  .stat-row:hover { background: var(--surface-hover); }
  .stat-rank { font-size: 13px; font-weight: 700; color: var(--accent); min-width: 28px; }
  .stat-thumb { width: 42px; height: 42px; border-radius: 8px; object-fit: cover; flex-shrink: 0; background: var(--surface-2); }
  .stat-thumb.placeholder { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); }
  .stat-row-meta { min-width: 0; flex: 1; }
  .stat-row-title { font-size: 14px; font-weight: 600; }
  .stat-row-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  .mobile-app .stat-cards-grid { grid-template-columns: repeat(3, 1fr); gap: 8px; }
  .mobile-app .stat-card { padding: 12px 10px; }
  .mobile-app .stat-val { font-size: 17px; }
  .mobile-app .profile-name-input { font-size: 22px; }
</style>
