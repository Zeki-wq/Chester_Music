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
    Laptop,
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
    ChevronDown,
    Disc3,
    User,
    Library,
    Link2,
    Moon,
    Pencil,
  } from "lucide-svelte";
  import {
    api,
    formatBytes,
    formatListenTime,
    formatTime,
    parseLrc,
    sampleArtworkTint,
  } from "./api";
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
    TrackStat,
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
  let mainViewEl = $state<HTMLElement | undefined>(undefined);

  function scrollTopNow() {
    requestAnimationFrame(() => {
      if (mainViewEl) mainViewEl.scrollTop = 0;
    });
  }

  function navigate(next: View) {
    if (view.type === next.type && JSON.stringify(view) === JSON.stringify(next)) {
      scrollTopNow();
      return;
    }
    navBack = [...navBack.slice(-24), view];
    navForward = [];
    view = next;
    listFilter = "";
    showSuggestions = false;
    scrollTopNow();
  }

  function goBack() {
    if (navBack.length === 0) return;
    const prev = navBack[navBack.length - 1];
    navBack = navBack.slice(0, -1);
    navForward = [view, ...navForward];
    view = prev;
    listFilter = "";
    scrollTopNow();
  }

  function goForward() {
    if (navForward.length === 0) return;
    const next = navForward[0];
    navForward = navForward.slice(1);
    navBack = [...navBack, view];
    view = next;
    listFilter = "";
    scrollTopNow();
  }

  let discoverTab = $state<"top50" | "new" | "recommended">("top50");
  let searchTab = $state<"all" | "songs" | "artists" | "albums" | "playlists">("all");
  let libraryFilter = $state<"all" | "playlists" | "downloads">("all");
  let listFilter = $state("");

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
    bgColor: "#050608",
    accentColor: "#D4AF37",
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
    autoplayRadio: true,
  });

  // Local Listening Stats & Profile
  let statsPeriod = $state<"month" | "year" | "all">("month");
  let listeningStats = $state<ListeningStats | null>(null);
  let statsLoading = $state(false);
  let homeTopPlayed = $state<TrackStat[]>([]);
  let avatarInputEl = $state<HTMLInputElement | undefined>(undefined);
  let statTrack: Track | null = null;
  let statAccumSec = 0;
  let statLastTick = 0;

  let homeSections = $state<HomeSection[]>([]);
  let homeLoading = $state(true);
  let history = $state<Track[]>([]);
  let likedTracks = $state<Track[]>([]);
  let downloads = $state<DownloadedTrack[]>([]);
  let downloadingIds = $state<Set<string>>(new Set());
  let bulkDownloading = $state(false);
  let bulkProgress = $state("");
  let playlists = $state<Playlist[]>([]);

  // Search + Autocomplete + Auto-Clear Input
  let searchInputEl = $state<HTMLInputElement | undefined>(undefined);
  let searchQuery = $state("");
  let activeSearchQuery = $state("");
  let searchSuggestions = $state<string[]>([]);
  let showSuggestions = $state(false);
  let searchRes = $state<SearchResults>({
    topTrack: null,
    topArtist: null,
    tracks: [],
    artists: [],
    albums: [],
    playlists: [],
  });
  let searchLoading = $state(false);
  let suggestTimer: ReturnType<typeof setTimeout> | null = null;
  let searchSeq = 0;
  let suggestSeq = 0;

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

  // Playback + Real Fisher-Yates Shuffle Queue
  let queue = $state<Track[]>([]);
  let unshuffledQueue = $state<Track[]>([]);
  let queueIndex = $state(-1);
  let userQueuedCount = $state(0);
  let isPlaying = $state(false);
  let isBuffering = $state(false);
  let currentTime = $state(0);
  let duration = $state(0);
  let volume = $state(0.8);
  let muted = $state(false);
  let ducked = false;
  let shuffle = $state(false);
  let repeat = $state<"off" | "all" | "one">("off");

  let activePlayToken = 0;
  let streamRetryCount = 0;
  let retryingAudio = false;
  let lastGoodTime = 0;
  let pendingSeekSec = 0;
  let lastStateSyncAt = 0;
  let volumeSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let radioFetchingFor = "";

  // Sleep Timer
  let sleepEndAt = $state<number | null>(null);
  let sleepAfterTrack = $state(false);
  let sleepRemainingLabel = $state("");
  let showSleepModal = $state(false);

  let currentTrack = $derived(
    queueIndex >= 0 && queueIndex < queue.length ? queue[queueIndex] : null
  );
  let likedSet = $derived(new Set(likedTracks.map((t) => t.id)));
  let downloadedSet = $derived(new Set(downloads.map((d) => d.track.id)));
  let totalDownloadBytes = $derived(downloads.reduce((acc, d) => acc + d.fileSize, 0));

  let filteredLiked = $derived(
    !listFilter.trim()
      ? likedTracks
      : likedTracks.filter(
          (t) =>
            t.title.toLowerCase().includes(listFilter.toLowerCase()) ||
            t.artist.toLowerCase().includes(listFilter.toLowerCase())
        )
  );
  let filteredDownloads = $derived(
    !listFilter.trim()
      ? downloads
      : downloads.filter(
          (d) =>
            d.track.title.toLowerCase().includes(listFilter.toLowerCase()) ||
            d.track.artist.toLowerCase().includes(listFilter.toLowerCase())
        )
  );
  let filteredPlaylistTracks = $derived(
    !listFilter.trim()
      ? activePlaylistTracks
      : activePlaylistTracks.filter(
          (t) =>
            t.title.toLowerCase().includes(listFilter.toLowerCase()) ||
            t.artist.toLowerCase().includes(listFilter.toLowerCase())
        )
  );

  // Chester Connect
  let connectStatus = $state<ConnectStatus | null>(null);
  let connectedPeers = $derived(connectStatus?.peers.filter((p) => p.connected) ?? []);
  let activeRemotePeer = $derived(
    !isPlaying ? (connectedPeers.find((p) => p.isPlaying) ?? null) : null
  );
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

  let seekPct = $derived(
    displayDuration > 0 ? Math.min(100, (displayTime / displayDuration) * 100) : 0
  );
  let volPct = $derived(Math.min(100, Math.max(0, displayVolume * 100)));

  // Artwork Ambient Tinting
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
          : view.type === "home"
            ? displayTrack?.thumbnail
            : null;
    if (!thumb) {
      pageTint = null;
    } else {
      sampleArtworkTint(thumb).then((t) => (pageTint = t));
    }
  });

  // Lyrics + Auto-Scroll
  let lyrics = $state<LyricsResult | null>(null);
  let lyricsLoading = $state(false);
  let parsedSyncedLyrics = $derived(lyrics?.synced ? parseLrc(lyrics.synced) : []);
  let activeLyricIdx = $derived.by(() => {
    if (parsedSyncedLyrics.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < parsedSyncedLyrics.length; i++) {
      if (parsedSyncedLyrics[i].time <= displayTime + 0.25) idx = i;
      else break;
    }
    return idx;
  });

  $effect(() => {
    const idx = activeLyricIdx;
    if (idx >= 0 && (rightPanel === "lyrics" || (nowPlayingExpanded && (!isMobile || npTab === "lyrics")))) {
      requestAnimationFrame(() => {
        const el = document.querySelector(`[data-lyric-idx="${idx}"]`);
        el?.scrollIntoView({ behavior: "smooth", block: "center" });
      });
    }
  });

  // Modals & Menus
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

  let showRenameModal = $state(false);
  let renameTargetId = $state("");
  let renameValue = $state("");

  let showConnectModal = $state(false);
  let showManualConnect = $state(false);
  let manualAddress = $state("");
  let connectingManual = $state(false);

  let updateInfo = $state<UpdateCheckResult | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);

  let toast = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let ctxMenu = $state<{
    x: number;
    y: number;
    track: Track;
    playlistId?: string;
  } | null>(null);

  interface MoodDef {
    id: string;
    label: string;
    query: string;
    desc: string;
    tint: string;
    featured?: boolean;
  }

  const MOODS: MoodDef[] = [
    { id: "Tümü", label: "Tümü", query: "", desc: "", tint: "#D4AF37" },
    { id: "Türkçe Rap", label: "Türkçe Rap", query: "türkçe rap trap hit şarkılar", desc: "Güncel Türkçe Rap ve Hip-Hop sahnesi", tint: "#B45309", featured: true },
    { id: "Anadolu Rock", label: "Anadolu Rock", query: "türkçe rock anadolu rock klasikleri", desc: "Efsane ve modern Türkçe Rock seçkisi", tint: "#9A3412", featured: true },
    { id: "Gece Sürüşü", label: "Gece Sürüşü", query: "night drive türkçe gece sürüşü şarkıları", desc: "Gece yollarına yakışan ritimler", tint: "#4F46E5", featured: true },
    { id: "Türkçe Pop", label: "Türkçe Pop", query: "türkçe pop hit şarkılar", desc: "En sevilen Türkçe Pop parçalar", tint: "#CA8A04", featured: true },
    { id: "Enerjik", label: "Enerjik", query: "enerjik motivasyon hit müzik", desc: "Yüksek tempolu enerjik seçkiler", tint: "#D97706", featured: true },
    { id: "Odaklan", label: "Odaklan", query: "focus deep work instrumental lo-fi", desc: "Çalışırken dikkat dağıtmayan sesler", tint: "#0D9488", featured: true },
    { id: "Antrenman", label: "Antrenman", query: "gym workout phonk trap enerji", desc: "Spor için sert ve tempolu ritimler", tint: "#DC2626", featured: true },
    { id: "Rahatla", label: "Rahatla", query: "chill acoustic sakin rahatlatıcı müzik", desc: "Günün yorgunluğunu atan yumuşak melodiler", tint: "#059669", featured: true },
    { id: "Hüzünlü", label: "Hüzünlü", query: "türkçe duygusal slow şarkılar", desc: "Derin ve duygusal Türkçe slow parçalar", tint: "#6366F1" },
    { id: "90'lar", label: "90'lar Türkçe", query: "90lar türkçe pop nostalji klasikler", desc: "Unutulmayan 90'lar Türkçe pop klasikleri", tint: "#BE185D" },
    { id: "Arabesk", label: "Arabesk", query: "arabesk damar en sevilen şarkılar", desc: "Klasik ve modern arabesk parçalar", tint: "#7C2D12" },
    { id: "Lo-Fi", label: "Lo-Fi", query: "lofi hip hop beats chill study", desc: "Sakin Lo-Fi beat'ler", tint: "#0F766E" },
    { id: "Elektronik", label: "Elektronik", query: "electronic house phonk club mix", desc: "Elektronik, House ve Phonk seçkileri", tint: "#4338CA" },
    { id: "Yabancı Hit", label: "Yabancı Hit", query: "global top hits pop english", desc: "Dünya listelerindeki popüler parçalar", tint: "#2563EB" },
  ];

  let activeMoodDef = $derived(MOODS.find((m) => m.id === activeMood) ?? MOODS[0]);

  const THEME_PRESETS = [
    { name: "Obsidyen & Altın", bg: "#050608", accent: "#D4AF37" },
    { name: "Saf Siyah & Zümrüt", bg: "#040605", accent: "#1DB954" },
    { name: "Gece Mavisi & Buz", bg: "#060911", accent: "#38BDF8" },
    { name: "Koyu Bordo & Gül", bg: "#0C0609", accent: "#F43F5E" },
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
    toastTimer = setTimeout(() => (toast = null), 2600);
  }

  function applyTheme(s: AppSettings) {
    const root = document.documentElement;
    root.style.setProperty("--bg", s.bgColor);
    root.style.setProperty("--panel", `color-mix(in srgb, ${s.bgColor} 88%, #ffffff)`);
    root.style.setProperty("--surface", `color-mix(in srgb, ${s.bgColor} 85%, #ffffff)`);
    root.style.setProperty("--surface-2", `color-mix(in srgb, ${s.bgColor} 78%, #ffffff)`);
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

  // Fisher-Yates shuffle helper (returns new shuffled array)
  function fisherYates<T>(arr: T[]): T[] {
    const out = [...arr];
    for (let i = out.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [out[i], out[j]] = [out[j], out[i]];
    }
    return out;
  }

  function toggleShuffle() {
    shuffle = !shuffle;
    if (queue.length <= 1 || queueIndex < 0) {
      showToast(shuffle ? "Karıştırma açıldı" : "Karıştırma kapatıldı");
      saveSession();
      syncState();
      return;
    }

    const active = queue[queueIndex];
    if (shuffle) {
      // Save original linear queue before shuffling
      if (unshuffledQueue.length === 0) {
        unshuffledQueue = [...queue];
      }
      // Keep played tracks behind, active at current, manual user queue right after, Fisher-Yates shuffle the rest!
      const manualStart = queueIndex + 1;
      const manualEnd = Math.min(queue.length, manualStart + userQueuedCount);
      const manualSlice = queue.slice(manualStart, manualEnd);
      const manualIds = new Set([active.id, ...manualSlice.map((t) => t.id)]);
      const rest = queue.filter((t) => !manualIds.has(t.id));
      queue = [active, ...manualSlice, ...fisherYates(rest)];
      queueIndex = 0;
      showToast("Sıra karıştırıldı");
    } else {
      // Restore original order anchored on active track
      if (unshuffledQueue.length > 0) {
        const idx = unshuffledQueue.findIndex((t) => t.id === active.id);
        if (idx >= 0) {
          queue = [...unshuffledQueue];
          queueIndex = idx;
        }
      }
      unshuffledQueue = [];
      showToast("Karıştırma kapatıldı");
    }
    saveSession();
    syncState();
  }

  function playShuffledList(tracks: Track[]) {
    if (tracks.length === 0) return;
    unshuffledQueue = [...tracks];
    const shuffled = fisherYates(tracks);
    shuffle = true;
    playTrack(shuffled[0], shuffled, 0, false, 0, true, true);
  }

  function saveSession() {
    try {
      const payload = {
        queue: queue.slice(0, 40),
        queueIndex: Math.min(Math.max(0, queueIndex), Math.max(0, Math.min(queue.length, 40) - 1)),
        positionSec: Math.floor(currentTime || 0),
        shuffle,
        repeat,
      };
      localStorage.setItem("chester_session_v1", JSON.stringify(payload));
    } catch {}
  }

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

  async function ensureServerPort(): Promise<number> {
    if (serverPort > 0) return serverPort;
    for (let i = 0; i < 30; i++) {
      try {
        serverPort = await api.getServerPort();
        return serverPort;
      } catch {
        await new Promise((r) => setTimeout(r, 150));
      }
    }
    return 0;
  }

  function ensureRadioTail(seedTrack: Track) {
    if (settings.autoplayRadio === false) return;
    if (repeat !== "off") return;
    if (queue.length - 1 - queueIndex > 2) return;
    if (radioFetchingFor === seedTrack.id) return;
    radioFetchingFor = seedTrack.id;
    api
      .getRadioQueue(seedTrack.id, seedTrack.title)
      .then((radio) => {
        if (radio.length === 0) return;
        const existing = new Set(queue.map((t) => t.id));
        const fresh = radio.filter((t) => !existing.has(t.id)).slice(0, 15);
        if (fresh.length > 0) {
          queue = [...queue, ...fresh];
          if (unshuffledQueue.length > 0) {
            unshuffledQueue = [...unshuffledQueue, ...fresh];
          }
          saveSession();
          syncState();
        }
      })
      .catch(() => {})
      .finally(() => {
        if (radioFetchingFor === seedTrack.id) radioFetchingFor = "";
      });
  }

  async function playTrack(
    track: Track,
    newQueue?: Track[],
    startIndex = 0,
    preserveUserQueue = false,
    startAtSec = 0,
    autoPlay = true,
    alreadyShuffled = false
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
      if (shuffle && !alreadyShuffled && newQueue.length > 1) {
        unshuffledQueue = [...newQueue];
        const chosen = newQueue[startIndex] ?? track;
        const rest = newQueue.filter((_, i) => i !== startIndex);
        queue = [chosen, ...fisherYates(rest)];
        queueIndex = 0;
      } else {
        queue = [...newQueue];
        queueIndex = startIndex;
        if (!alreadyShuffled) unshuffledQueue = [];
      }
      if (!preserveUserQueue) userQueuedCount = 0;
    } else {
      // Single-track play (e.g. from Search / Quick card): start ONLY this track and load similar Radio!
      queue = [track];
      queueIndex = 0;
      unshuffledQueue = [];
      userQueuedCount = 0;
    }

    const active = queue[queueIndex];
    if (!active) return;

    const myToken = ++activePlayToken;
    flushPlayStat();
    statTrack = active;
    statAccumSec = 0;
    statLastTick = startAtSec;

    streamRetryCount = 0;
    retryingAudio = false;
    lastGoodTime = startAtSec;
    pendingSeekSec = startAtSec;

    isBuffering = autoPlay;
    currentTime = startAtSec;
    duration = active.durationSec || 0;

    const url = `http://127.0.0.1:${port}/stream/${encodeURIComponent(active.id)}?quality=${encodeURIComponent(settings.audioQuality)}`;
    audioEl.src = url;
    audioEl.load();
    audioEl.volume = muted ? 0 : ducked ? volume * 0.25 : volume;

    if (autoPlay) {
      audioEl.play().catch((err) => {
        if (myToken !== activePlayToken) return;
        if (err?.name === "AbortError") return;
        scheduleAudioRetry(myToken);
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

    // Automatically fill similar Radio tracks if queue is single-track or near the end!
    ensureRadioTail(active);

    updateMediaSession(active);
    saveSession();
    syncState();
  }

  function stopLocalPlayback() {
    activePlayToken++;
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
    unshuffledQueue = [];
    queueIndex = -1;
    userQueuedCount = 0;
    notifyAndroidMedia(true);
    saveSession();
    syncState();
  }

  function scheduleAudioRetry(token: number) {
    if (token !== activePlayToken || retryingAudio || !currentTrack || !serverPort) return;
    const trackId = currentTrack.id;
    const resumeAt = Math.max(lastGoodTime, audioEl?.currentTime || 0);

    if (streamRetryCount >= 3) {
      isBuffering = false;
      isPlaying = false;
      showToast("Bu şarkı şu an açılamıyor");
      if (queue.length > queueIndex + 1) {
        setTimeout(() => {
          if (token === activePlayToken) playNext();
        }, 700);
      }
      return;
    }

    retryingAudio = true;
    streamRetryCount += 1;
    const attempt = streamRetryCount;
    const useWebm = attempt >= 2;
    pendingSeekSec = resumeAt;
    isBuffering = true;

    setTimeout(() => {
      retryingAudio = false;
      if (token !== activePlayToken || !currentTrack || currentTrack.id !== trackId) return;
      const fmt = useWebm ? "&format=webm" : "";
      const url = `http://127.0.0.1:${serverPort}/stream/${encodeURIComponent(trackId)}?quality=${encodeURIComponent(settings.audioQuality)}${fmt}&retry=${attempt}&_t=${Date.now()}`;
      audioEl.src = url;
      audioEl.load();
      audioEl.play().catch((err) => {
        if (token !== activePlayToken || err?.name === "AbortError") return;
        scheduleAudioRetry(token);
      });
    }, 350);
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
    // If restored from saved session without src loaded yet, load and play seamlessly!
    if (!audioEl.getAttribute("src")) {
      playTrack(currentTrack, queue, queueIndex, true, currentTime, true, true);
      return;
    }
    if (audioEl.paused) {
      audioEl.play().catch(() => {
        playTrack(currentTrack!, queue, queueIndex, true, currentTime, true, true);
      });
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
    if (userQueuedCount > 0) {
      userQueuedCount = Math.max(0, userQueuedCount - 1);
    }
    let nextIdx = queueIndex + 1;
    if (nextIdx >= queue.length) {
      if (repeat === "all") nextIdx = 0;
      else return;
    }
    playTrack(queue[nextIdx], queue, nextIdx, true, 0, true, true);
  }

  function playPrev() {
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "prev" }).catch(() => {});
      return;
    }
    if (queue.length === 0) return;
    if (currentTime > 3 && audioEl.getAttribute("src")) {
      audioEl.currentTime = 0;
      currentTime = 0;
      return;
    }
    const prevIdx = queueIndex > 0 ? queueIndex - 1 : queue.length - 1;
    playTrack(queue[prevIdx], queue, prevIdx, true, 0, true, true);
  }

  function seekTo(sec: number) {
    if (controllingRemote && activeRemotePeer) {
      api.sendPeerCommand(activeRemotePeer.id, { type: "seek", value: sec }).catch(() => {});
      return;
    }
    if (!audioEl || !currentTrack) return;
    if (audioEl.getAttribute("src")) {
      audioEl.currentTime = sec;
    }
    currentTime = sec;
    lastGoodTime = sec;
    updateMediaPosition();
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
    if (audioEl) audioEl.volume = ducked ? clamped * 0.25 : clamped;
    syncState();
    if (volumeSaveTimer) clearTimeout(volumeSaveTimer);
    volumeSaveTimer = setTimeout(() => {
      api.saveSettings({ ...settings, volume: clamped }).catch(() => {});
    }, 600);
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

  // Sleep Timer helpers
  function setSleepMinutes(mins: number) {
    sleepAfterTrack = false;
    sleepEndAt = Date.now() + mins * 60 * 1000;
    showSleepModal = false;
    showToast(`Uyku zamanlayıcısı: ${mins} dakika`);
  }

  function setSleepEndOfTrack() {
    sleepEndAt = null;
    sleepAfterTrack = true;
    showSleepModal = false;
    showToast("Bu şarkı bitince durdurulacak");
  }

  function clearSleepTimer() {
    sleepEndAt = null;
    sleepAfterTrack = false;
    sleepRemainingLabel = "";
    showSleepModal = false;
    showToast("Uyku zamanlayıcısı kapatıldı");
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
    await playTrack(track, undefined, 0, false, pos, true);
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
      playTrack(track);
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
    saveSession();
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
    saveSession();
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
    saveSession();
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
    } catch {
      showToast("İndirme başarısız oldu");
    } finally {
      const next = new Set(downloadingIds);
      next.delete(track.id);
      downloadingIds = next;
    }
  }

  async function handleBulkDownload(tracks: Track[]) {
    const pending = tracks.filter((t) => !downloadedSet.has(t.id));
    if (pending.length === 0) {
      showToast("Tüm şarkılar zaten indirildi");
      return;
    }
    bulkDownloading = true;
    let done = 0;
    for (const t of pending) {
      if (!bulkDownloading) break;
      bulkProgress = `${done + 1}/${pending.length}`;
      try {
        await api.downloadTrack(t);
        done++;
      } catch {}
    }
    downloads = await api.getDownloads();
    bulkDownloading = false;
    bulkProgress = "";
    showToast(`${done} şarkı çevrimdışı kaydedildi`);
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

  function updateMediaPosition() {
    if ("mediaSession" in navigator && "setPositionState" in navigator.mediaSession) {
      try {
        if (Number.isFinite(duration) && duration > 0) {
          navigator.mediaSession.setPositionState({
            duration,
            playbackRate: isPlaying ? 1 : 0,
            position: Math.min(currentTime, duration),
          });
        }
      } catch {}
    }
  }

  function updateMediaSession(track: Track) {
    if ("mediaSession" in navigator) {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: track.title,
        artist: track.artist,
        album: track.album || "Chester Music",
        artwork: track.thumbnail ? [{ src: track.thumbnail, sizes: "256x256", type: "image/jpeg" }] : [],
      });
      navigator.mediaSession.setActionHandler("play", () => togglePlay());
      navigator.mediaSession.setActionHandler("pause", () => audioEl?.pause());
      navigator.mediaSession.setActionHandler("previoustrack", playPrev);
      navigator.mediaSession.setActionHandler("nexttrack", playNext);
      try {
        navigator.mediaSession.setActionHandler("seekto", (d) => {
          if (typeof d.seekTime === "number") seekTo(d.seekTime);
        });
      } catch {}
      updateMediaPosition();
    }
  }

  // Search with Autocomplete, Race-Condition Guard, and Auto-Clear Input on Submit!
  function saveRecentSearch(q: string) {
    const clean = q.trim();
    if (clean.length < 2) return;
    recentSearches = [
      clean,
      ...recentSearches.filter((x) => x.toLowerCase() !== clean.toLowerCase()),
    ].slice(0, 8);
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

  function onSearchType() {
    if (suggestTimer) clearTimeout(suggestTimer);
    const q = searchQuery.trim();
    if (q.length < 2) {
      searchSuggestions = [];
      showSuggestions = false;
      return;
    }
    showSuggestions = true;
    const seq = ++suggestSeq;
    suggestTimer = setTimeout(async () => {
      try {
        const list = await api.getSearchSuggestions(q);
        if (seq !== suggestSeq) return;
        searchSuggestions = list;
      } catch {
        if (seq === suggestSeq) searchSuggestions = [];
      }
    }, 180);
  }

  async function executeSearch(rawQuery: string) {
    const q = rawQuery.trim();
    if (!q) return;

    // Auto-clear search bar immediately after triggering search!
    searchQuery = "";
    searchSuggestions = [];
    showSuggestions = false;
    searchInputEl?.blur();

    activeSearchQuery = q;
    searchTab = "all";
    if (view.type !== "search") navigate({ type: "search" });
    else scrollTopNow();

    const seq = ++searchSeq;
    searchLoading = true;
    try {
      const res = await api.searchMusic(q);
      if (seq !== searchSeq) return;
      searchRes = res;
      if (res.tracks.length > 0 || res.artists.length > 0 || res.albums.length > 0) {
        saveRecentSearch(q);
      }
    } catch {
      if (seq === searchSeq) {
        searchRes = {
          topTrack: null,
          topArtist: null,
          tracks: [],
          artists: [],
          albums: [],
          playlists: [],
        };
      }
    } finally {
      if (seq === searchSeq) searchLoading = false;
    }
  }

  function clearActiveSearch() {
    activeSearchQuery = "";
    searchQuery = "";
    searchSuggestions = [];
    showSuggestions = false;
    searchRes = {
      topTrack: null,
      topArtist: null,
      tracks: [],
      artists: [],
      albums: [],
      playlists: [],
    };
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
    showToast(`${cleanName} açılıyor...`);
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
      if (homeRecommended.length > 0) {
        recommendedTracks = homeRecommended;
      } else {
        const seed = history[0] || chartTracks[0];
        if (seed) {
          recommendedTracks = await api.getRadioQueue(seed.id, seed.title).catch(() => []);
        }
      }
      discoverLoaded = true;
    } finally {
      discoverLoading = false;
    }
  }

  async function selectMood(moodId: string) {
    activeMood = moodId;
    if (view.type !== "home") navigate({ type: "home" });
    else scrollTopNow();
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

  async function handleRenamePlaylist() {
    if (!renameTargetId || !renameValue.trim()) return;
    try {
      await api.renamePlaylist(renameTargetId, renameValue.trim());
      playlists = await api.getPlaylists();
      if (view.type === "playlist" && view.id === renameTargetId) {
        view = { ...view, name: renameValue.trim() };
      }
      showRenameModal = false;
      showToast("Liste adı güncellendi");
    } catch {
      showToast("Ad değiştirilemedi");
    }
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

  function openContextMenu(e: MouseEvent, track: Track, playlistId?: string) {
    e.preventDefault();
    e.stopPropagation();
    const x = Math.max(8, Math.min(e.clientX, window.innerWidth - 236));
    const y = Math.max(8, Math.min(e.clientY, window.innerHeight - 330));
    ctxMenu = { x, y, track, playlistId };
  }

  function handleWindowAction(action: "min" | "max" | "close") {
    if (isMobile) return;
    const win = getCurrentWindow();
    if (action === "min") win.minimize();
    else if (action === "max") win.toggleMaximize();
    else win.close();
  }

  /** Build consistent personalized recommendations from multiple favorite seeds (top played + likes + history). */
  async function loadConsistentRecommendations(
    topPlayed: TrackStat[],
    liked: Track[],
    hist: Track[],
    charts: Track[]
  ) {
    const seeds: { id: string; title: string; artist: string }[] = [];
    const usedArtists = new Set<string>();

    const tryPush = (id: string, title: string, artist: string) => {
      const ak = artist.toLowerCase().split(/[,&]/)[0].trim();
      if (!id || seeds.some((s) => s.id === id)) return;
      if (ak && usedArtists.has(ak) && seeds.length > 0) return;
      if (ak) usedArtists.add(ak);
      seeds.push({ id, title, artist });
    };

    for (const s of topPlayed.slice(0, 6)) {
      if (seeds.length >= 3) break;
      tryPush(s.id, s.title, s.artist);
    }
    for (const t of liked.slice(0, 6)) {
      if (seeds.length >= 3) break;
      tryPush(t.id, t.title, t.artist);
    }
    for (const t of hist.slice(0, 6)) {
      if (seeds.length >= 3) break;
      tryPush(t.id, t.title, t.artist);
    }
    if (seeds.length === 0 && charts.length > 0) {
      tryPush(charts[0].id, charts[0].title, charts[0].artist);
    }
    if (seeds.length === 0) return;

    const lists = await Promise.all(
      seeds.map((s) => api.getRadioQueue(s.id, s.title).catch(() => [] as Track[]))
    );

    // Interleave cleanly so recommendations stay diverse & consistent!
    const merged: Track[] = [];
    const seen = new Set<string>(seeds.map((s) => s.id));
    for (let i = 0; i < 8; i++) {
      for (const l of lists) {
        const item = l[i];
        if (item && !seen.has(item.id)) {
          seen.add(item.id);
          merged.push(item);
        }
      }
    }
    homeRecommended = merged.slice(0, 14);
  }

  onMount(() => {
    const sleepInterval = setInterval(() => {
      if (!sleepEndAt) {
        sleepRemainingLabel = sleepAfterTrack ? "Şarkı sonu" : "";
        return;
      }
      const rem = sleepEndAt - Date.now();
      if (rem <= 0) {
        sleepEndAt = null;
        sleepRemainingLabel = "";
        if (audioEl && !audioEl.paused) {
          audioEl.pause();
          showToast("Uyku zamanlayıcısı: Oynatma durduruldu");
        }
      } else {
        const m = Math.ceil(rem / 60000);
        sleepRemainingLabel = `${m} dk`;
      }
    }, 1000);

    window.addEventListener("click", () => {
      ctxMenu = null;
      showSuggestions = false;
    });
    window.addEventListener("beforeunload", () => {
      flushPlayStat();
      saveSession();
    });

    // Desktop Mouse Back / Forward buttons
    window.addEventListener("mouseup", (e) => {
      if (isMobile) return;
      if (e.button === 3) {
        e.preventDefault();
        goBack();
      } else if (e.button === 4) {
        e.preventDefault();
        goForward();
      }
    });

    // Native Android System Back Button & Edge-Swipe Gesture Handler!
    (window as any).__chesterHandleBack = (): string => {
      if (ctxMenu) {
        ctxMenu = null;
        return "handled";
      }
      if (showSleepModal) {
        showSleepModal = false;
        return "handled";
      }
      if (showRenameModal) {
        showRenameModal = false;
        return "handled";
      }
      if (showImportModal && !importLoading) {
        showImportModal = false;
        return "handled";
      }
      if (showConnectModal) {
        showConnectModal = false;
        return "handled";
      }
      if (showSuggestions) {
        showSuggestions = false;
        return "handled";
      }
      if (nowPlayingExpanded) {
        nowPlayingExpanded = false;
        return "handled";
      }
      if (navBack.length > 0) {
        goBack();
        return "handled";
      }
      if (view.type !== "home") {
        view = { type: "home" };
        activeMood = "Tümü";
        scrollTopNow();
        return "handled";
      }
      if (activeMood !== "Tümü") {
        activeMood = "Tümü";
        scrollTopNow();
        return "handled";
      }
      return "exit";
    };

    // Native Android Notification, Lock Screen, Bluetooth & AudioFocus Callback
    (window as any).__chesterNativeMedia = (action: string, value?: number) => {
      if (action === "play") {
        if (currentTrack) {
          if (!audioEl?.getAttribute("src")) togglePlay();
          else audioEl.play().catch(() => {});
        }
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
      } else if (action === "duck") {
        ducked = true;
        if (audioEl && !muted) audioEl.volume = volume * (typeof value === "number" ? value : 0.25);
      } else if (action === "unduck") {
        ducked = false;
        if (audioEl && !muted) audioEl.volume = volume;
      }
    };

    window.addEventListener("keydown", (e) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (e.key === "Escape") {
        if (ctxMenu) ctxMenu = null;
        else if (showSleepModal) showSleepModal = false;
        else if (showRenameModal) showRenameModal = false;
        else if (showImportModal && !importLoading) showImportModal = false;
        else if (showConnectModal) showConnectModal = false;
        else if (showSuggestions) showSuggestions = false;
        else if (nowPlayingExpanded) nowPlayingExpanded = false;
        return;
      }
      if (e.altKey && e.key === "ArrowLeft") {
        e.preventDefault();
        goBack();
        return;
      }
      if (e.altKey && e.key === "ArrowRight") {
        e.preventDefault();
        goForward();
        return;
      }
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchInputEl?.focus();
        return;
      }
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      if (e.code === "Space") {
        e.preventDefault();
        togglePlay();
      } else if (e.key.toLowerCase() === "m") {
        toggleMute();
      } else if (e.code === "ArrowRight" && currentTrack) {
        seekTo(Math.min(duration, currentTime + 5));
      } else if (e.code === "ArrowLeft" && currentTrack) {
        seekTo(Math.max(0, currentTime - 5));
      } else if (e.code === "ArrowUp") {
        e.preventDefault();
        setVolumeLevel(volume + 0.06);
      } else if (e.code === "ArrowDown") {
        e.preventDefault();
        setVolumeLevel(volume - 0.06);
      }
    });

    // Async bootstrap
    (async () => {
      try {
        const savedRecent = localStorage.getItem("chester_recent_searches");
        if (savedRecent) recentSearches = JSON.parse(savedRecent);
      } catch {}

      try {
        const savedSession = localStorage.getItem("chester_session_v1");
        if (savedSession) {
          const s = JSON.parse(savedSession);
          if (Array.isArray(s.queue) && s.queue.length > 0) {
            queue = s.queue;
            queueIndex = Math.min(Math.max(0, s.queueIndex ?? 0), s.queue.length - 1);
            currentTime = s.positionSec ?? 0;
            duration = queue[queueIndex]?.durationSec || 0;
            shuffle = Boolean(s.shuffle);
            repeat = s.repeat === "all" || s.repeat === "one" ? s.repeat : "off";
          }
        }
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

      const [liked, hist, pls, dls, yrStats] = await Promise.all([
        api.getLikedTracks(),
        api.getHistory(),
        api.getPlaylists(),
        api.getDownloads(),
        api.getListeningStats("year").catch(() => null),
      ]);
      likedTracks = liked;
      history = hist;
      playlists = pls;
      downloads = dls;
      if (yrStats && yrStats.topTracks.length > 0) {
        homeTopPlayed = yrStats.topTracks.slice(0, 10);
      }

      api
        .getHome()
        .then((sections) => (homeSections = sections))
        .catch(() => {})
        .finally(() => (homeLoading = false));

      api
        .getCharts()
        .then(([tracks]) => {
          homeTopPreview = tracks.slice(0, 12);
          loadConsistentRecommendations(homeTopPlayed, liked, hist, tracks);
        })
        .catch(() => {
          loadConsistentRecommendations(homeTopPlayed, liked, hist, []);
        });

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
          if (currentTrack) togglePlay();
        } else if (cmd.type === "play") {
          if (currentTrack) {
            if (!audioEl?.getAttribute("src")) togglePlay();
            else audioEl.play().catch(() => {});
          }
        } else if (cmd.type === "pause") {
          if (audioEl) audioEl.pause();
        } else if (cmd.type === "stop") {
          stopLocalPlayback();
        } else if (cmd.type === "next") {
          playNext();
        } else if (cmd.type === "prev") {
          playPrev();
        } else if (cmd.type === "seek" && typeof cmd.value === "number") {
          seekTo(cmd.value);
        } else if (cmd.type === "volume" && typeof cmd.value === "number") {
          setVolumeLevel(cmd.value);
        } else if (cmd.type === "handoff" && cmd.track) {
          const qList: Track[] =
            Array.isArray(cmd.queue) && cmd.queue.length > 0 ? cmd.queue : [cmd.track];
          const idx =
            typeof cmd.queueIndex === "number" && cmd.queueIndex < qList.length ? cmd.queueIndex : 0;
          const pos = typeof cmd.positionSec === "number" ? cmd.positionSec : 0;
          if (typeof cmd.volume === "number") {
            volume = Math.max(0, Math.min(1, cmd.volume));
          }
          playTrack(cmd.track, qList, idx, false, pos, cmd.isPlaying !== false, true);
        }
      });

      if (loadedSettings.autoUpdateCheck) {
        handleCheckUpdates(false);
      }
    })();

    return () => clearInterval(sleepInterval);
  });
</script>

<!-- REUSABLE SNIPPETS: Consistent Pro Track Row & Borderless Editorial Card -->
{#snippet trackRow(
  track: Track,
  index: number,
  onPlay: () => void,
  opts?: { subCol?: string; playlistId?: string; isDownload?: boolean }
)}
  {@const active = currentTrack?.id === track.id}
  {@const isLiked = likedSet.has(track.id)}
  {@const isDl = downloadedSet.has(track.id)}
  <div
    class="track-row"
    class:playing={active}
    role="button"
    tabindex="0"
    onclick={onPlay}
    onkeydown={(e) => e.key === "Enter" && onPlay()}
    oncontextmenu={(e) => openContextMenu(e, track, opts?.playlistId)}
  >
    {#if !isMobile}
      <div class="row-idx-cell">
        {#if active}
          <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
        {:else}
          <span class="idx-num">{index + 1}</span>
          <span class="idx-play"><Play size={13} fill="currentColor" /></span>
        {/if}
      </div>
    {/if}

    <div class="track-main">
      <div class="row-art-wrap">
        <img src={track.thumbnail} alt="" class="row-art" loading="lazy" />
        {#if isMobile && active}
          <div class="mob-art-eq">
            <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
          </div>
        {/if}
      </div>
      <div class="track-text">
        <div class="truncate row-title">{track.title}</div>
        <button
          class="truncate row-artist artist-link"
          onclick={(e) => {
            e.stopPropagation();
            openArtistFromTrack(track);
          }}
        >
          {track.artist}
        </button>
      </div>
    </div>

    {#if !isMobile}
      <span class="truncate row-album">{opts?.subCol ?? (track.album || "—")}</span>
      <div class="row-actions">
        <button
          class="mini-act"
          class:always-show={isDl}
          class:done={isDl}
          onclick={(e) => {
            e.stopPropagation();
            opts?.isDownload ? handleDeleteDownload(track.id) : handleDownloadTrack(track);
          }}
          title={opts?.isDownload ? "İndirilenlerden kaldır" : isDl ? "İndirildi" : "İndir"}
        >
          {#if opts?.isDownload}
            <Trash2 size={15} />
          {:else if isDl}
            <Check size={15} />
          {:else}
            <Download size={15} />
          {/if}
        </button>
        <button
          class="mini-act"
          class:always-show={isLiked}
          class:liked={isLiked}
          onclick={(e) => {
            e.stopPropagation();
            toggleLikeTrack(track);
          }}
          title={isLiked ? "Beğeniyi kaldır" : "Beğen"}
        >
          <Heart size={15} fill={isLiked ? "currentColor" : "none"} />
        </button>
        <span class="row-dur">{formatTime(track.durationSec)}</span>
        <button
          class="mini-act"
          onclick={(e) => openContextMenu(e, track, opts?.playlistId)}
          title="Seçenekler"
        >
          <MoreHorizontal size={16} />
        </button>
      </div>
    {:else}
      <button
        class="mob-more-btn"
        onclick={(e) => openContextMenu(e, track, opts?.playlistId)}
        title="Seçenekler"
      >
        <MoreHorizontal size={20} />
      </button>
    {/if}
  </div>
{/snippet}

{#snippet mediaCard(
  title: string,
  subtitle: string,
  thumbnail: string,
  onClick: () => void,
  opts?: { round?: boolean; badge?: string; onMenu?: (e: MouseEvent) => void }
)}
  <div
    class="music-card"
    class:artist-card={opts?.round}
    role="button"
    tabindex="0"
    onclick={onClick}
    onkeydown={(e) => e.key === "Enter" && onClick()}
    oncontextmenu={(e) => opts?.onMenu?.(e)}
  >
    <div class="card-art-wrap">
      {#if thumbnail}
        <img src={thumbnail} alt="" class="card-art" class:round-art={opts?.round} loading="lazy" />
      {:else}
        <div class="card-art placeholder" class:round-art={opts?.round}><Music size={28} /></div>
      {/if}
      {#if opts?.badge}<span class="card-badge">{opts.badge}</span>{/if}
      {#if !opts?.round && !isMobile}
        <div class="card-play"><Play size={18} fill="currentColor" /></div>
      {/if}
    </div>
    <div class="truncate card-title">{title}</div>
    <div class="truncate card-sub">{subtitle}</div>
  </div>
{/snippet}

<audio
  bind:this={audioEl}
  preload="auto"
  crossorigin={settings.eqEnabled ? "anonymous" : undefined}
  onloadedmetadata={() => {
    if (pendingSeekSec > 0 && Number.isFinite(audioEl.duration) && pendingSeekSec < audioEl.duration) {
      audioEl.currentTime = pendingSeekSec;
    }
    pendingSeekSec = 0;
    if (Number.isFinite(audioEl.duration) && audioEl.duration > 0) {
      duration = audioEl.duration;
      updateMediaPosition();
    }
  }}
  onplay={() => {
    isPlaying = true;
    isBuffering = false;
    streamRetryCount = 0;
    updateMediaPosition();
    syncState();
  }}
  onpause={() => {
    isPlaying = false;
    updateMediaPosition();
    saveSession();
    syncState();
  }}
  onwaiting={() => (isBuffering = true)}
  oncanplay={() => (isBuffering = false)}
  onerror={() => scheduleAudioRetry(activePlayToken)}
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
      updateMediaPosition();
      saveSession();
      syncState();
    }
  }}
  onended={() => {
    flushPlayStat();
    if (sleepAfterTrack) {
      sleepAfterTrack = false;
      sleepRemainingLabel = "";
      isPlaying = false;
      showToast("Uyku zamanlayıcısı: Oynatma durduruldu");
      syncState();
      return;
    }
    playNext();
  }}
></audio>

<div class="shell" class:mobile-app={isMobile}>
  <!-- ==================== TOP BAR (Desktop vs Native Mobile) ==================== -->
  {#if isMobile}
    <header class="mobile-header">
      {#if view.type === "home"}
        <button class="mob-avatar-btn" onclick={openProfileView} title="Profil ve Özet">
          {#if settings.profileAvatar}
            <img src={settings.profileAvatar} alt="" class="mob-avatar-img" />
          {:else}
            <span class="mob-avatar-letter">{(settings.profileName || "C")[0].toUpperCase()}</span>
          {/if}
        </button>
        <div class="mob-header-chips no-scrollbar">
          {#each MOODS.slice(0, 8) as m}
            <button class="chip" class:active={activeMood === m.id} onclick={() => selectMood(m.id)}>
              {m.label}
            </button>
          {/each}
        </div>
        <div class="mh-right">
          <button class="icon-circle" class:online={connectedPeers.length > 0} onclick={openConnectModal} title="Cihazlar">
            {#if connectedPeers.length > 0}<span class="live-dot"></span>{/if}
            <Laptop size={17} />
          </button>
          <button class="icon-circle" onclick={() => navigate({ type: "settings" })} title="Ayarlar">
            <Settings size={17} />
          </button>
        </div>
      {:else if view.type === "search" || view.type === "library"}
        <div class="mh-left">
          <button class="mob-avatar-btn" onclick={openProfileView} title="Profil ve Özet">
            {#if settings.profileAvatar}
              <img src={settings.profileAvatar} alt="" class="mob-avatar-img" />
            {:else}
              <span class="mob-avatar-letter">{(settings.profileName || "C")[0].toUpperCase()}</span>
            {/if}
          </button>
          <span class="mh-title">{view.type === "search" ? "Ara" : "Kitaplığın"}</span>
        </div>
        <div class="mh-right">
          {#if view.type === "library"}
            <button class="icon-circle" onclick={() => openImportModal("playlist")} title="İçe Aktar">
              <Plus size={19} />
            </button>
          {/if}
          <button class="icon-circle" class:online={connectedPeers.length > 0} onclick={openConnectModal} title="Cihazlar">
            {#if connectedPeers.length > 0}<span class="live-dot"></span>{/if}
            <Laptop size={17} />
          </button>
          <button class="icon-circle" onclick={() => navigate({ type: "settings" })} title="Ayarlar">
            <Settings size={17} />
          </button>
        </div>
      {:else}
        <div class="mh-left">
          <button class="icon-circle" onclick={goBack} title="Geri">
            <ChevronLeft size={21} />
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
                        ? "Keşfet"
                        : "Ayarlar"}
          </span>
        </div>
        <div class="mh-right">
          {#if view.type !== "settings"}
            <button class="icon-circle" onclick={() => navigate({ type: "settings" })} title="Ayarlar">
              <Settings size={17} />
            </button>
          {/if}
        </div>
      {/if}
    </header>
  {:else}
    <!-- TRUE-BLACK SEAMLESS DESKTOP TOPBAR -->
    <header class="topbar" data-tauri-drag-region>
      <div class="topbar-left">
        <img src="/logo.png" alt="Chester" class="brand-logo" />
        <div class="nav-arrows">
          <button class="icon-circle" onclick={goBack} disabled={navBack.length === 0} title="Geri">
            <ChevronLeft size={18} />
          </button>
          <button class="icon-circle" onclick={goForward} disabled={navForward.length === 0} title="İleri">
            <ChevronRight size={18} />
          </button>
        </div>
      </div>

      <div class="topbar-center">
        <button
          class="home-pill"
          class:active={view.type === "home"}
          onclick={() => {
            activeMood = "Tümü";
            navigate({ type: "home" });
          }}
          title="Ana Sayfa"
        >
          <Home size={19} />
        </button>

        <div class="search-container" onclick={(e) => e.stopPropagation()}>
          <div class="search-pill">
            <Search size={16} />
            <input
              bind:this={searchInputEl}
              type="text"
              placeholder="Ne çalmak istiyorsun?"
              bind:value={searchQuery}
              oninput={onSearchType}
              onfocus={() => {
                if (searchSuggestions.length > 0) showSuggestions = true;
              }}
              onkeydown={(e) => {
                if (e.key === "Enter" && searchQuery.trim()) executeSearch(searchQuery);
              }}
            />
            {#if searchQuery}
              <button class="clear-x" onclick={() => { searchQuery = ""; searchSuggestions = []; showSuggestions = false; }}>
                <X size={14} />
              </button>
            {/if}
          </div>

          {#if showSuggestions && searchSuggestions.length > 0}
            <div class="sugg-dropdown">
              {#each searchSuggestions as s}
                <button class="sugg-item" onclick={() => executeSearch(s)}>
                  <Search size={14} />
                  <span class="truncate">{s}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
      </div>

      <div class="topbar-right">
        {#if updateInfo?.hasUpdate}
          <button class="update-pill" onclick={handleInstallUpdate} disabled={installingUpdate}>
            <Download size={13} /> {installingUpdate ? "İndiriliyor..." : `v${updateInfo.latestVersion}`}
          </button>
        {/if}
        <button
          class="top-avatar-btn"
          class:active={view.type === "profile"}
          onclick={openProfileView}
          title="Profil ve Dinleme Özeti"
        >
          {#if settings.profileAvatar}
            <img src={settings.profileAvatar} alt="" class="top-avatar-img" />
          {:else}
            <span>{(settings.profileName || "C")[0].toUpperCase()}</span>
          {/if}
        </button>
        <button class="icon-circle" class:active={view.type === "settings"} onclick={() => navigate({ type: "settings" })} title="Ayarlar">
          <Settings size={17} />
        </button>
        <div class="win-controls">
          <button class="win-btn" onclick={() => handleWindowAction("min")} title="Küçült"><Minus size={14} /></button>
          <button class="win-btn" onclick={() => handleWindowAction("max")} title="Büyüt"><Square size={11} /></button>
          <button class="win-btn close" onclick={() => handleWindowAction("close")} title="Kapat"><X size={15} /></button>
        </div>
      </div>
    </header>
  {/if}

  <!-- ==================== FLOATING WORKSPACE PANELS ==================== -->
  <div class="workspace">
    <!-- LEFT FLOATING LIBRARY PANEL (Desktop only) -->
    {#if !isMobile}
      <aside class="panel sidebar" class:collapsed={sidebarCollapsed}>
        <div class="sb-top">
          <button class="sb-lib-toggle" onclick={() => (sidebarCollapsed = !sidebarCollapsed)} title="Kitaplığı daralt / aç">
            {#if sidebarCollapsed}
              <PanelLeftOpen size={18} />
            {:else}
              <Library size={18} />
              <span>Kitaplığın</span>
            {/if}
          </button>
          {#if !sidebarCollapsed}
            <div class="sb-top-acts">
              <button class="sb-mini-pill" onclick={() => openImportModal("playlist")} title="Spotify veya YouTube'dan İçe Aktar">
                <Link2 size={13} /> İçe Aktar
              </button>
              <button class="icon-circle sm" onclick={() => openImportModal("new")} title="Yeni Çalma Listesi">
                <Plus size={16} />
              </button>
            </div>
          {/if}
        </div>

        {#if !sidebarCollapsed}
          <div class="sb-filters">
            <button class="chip sm" class:active={libraryFilter === "all"} onclick={() => (libraryFilter = "all")}>Tümü</button>
            <button class="chip sm" class:active={libraryFilter === "playlists"} onclick={() => (libraryFilter = "playlists")}>Listeler</button>
            <button class="chip sm" class:active={libraryFilter === "downloads"} onclick={() => (libraryFilter = "downloads")}>İndirilenler</button>
          </div>
        {/if}

        <div class="sb-list">
          {#if libraryFilter === "all"}
            <button class="lib-item" class:active={view.type === "liked"} onclick={() => navigate({ type: "liked" })} title="Beğenilen Şarkılar">
              <div class="lib-thumb gold-grad"><Heart size={18} fill="currentColor" /></div>
              {#if !sidebarCollapsed}
                <div class="lib-meta">
                  <div class="truncate lib-name">Beğenilen Şarkılar</div>
                  <div class="lib-sub">{likedTracks.length} şarkı</div>
                </div>
              {/if}
            </button>
          {/if}

          {#if libraryFilter === "all" || libraryFilter === "downloads"}
            <button class="lib-item" class:active={view.type === "downloads"} onclick={() => navigate({ type: "downloads" })} title="İndirilenler">
              <div class="lib-thumb soft-grad"><HardDriveDownload size={18} /></div>
              {#if !sidebarCollapsed}
                <div class="lib-meta">
                  <div class="truncate lib-name">İndirilenler</div>
                  <div class="lib-sub">{downloads.length} şarkı • Çevrimdışı</div>
                </div>
              {/if}
            </button>
          {/if}

          {#if libraryFilter === "all" || libraryFilter === "playlists"}
            {#each playlists as pl}
              <button
                class="lib-item"
                class:active={view.type === "playlist" && view.id === pl.id}
                onclick={() => openPlaylist(pl)}
                title={pl.name}
              >
                {#if pl.thumbnail}
                  <img src={pl.thumbnail} alt="" class="lib-thumb" loading="lazy" />
                {:else}
                  <div class="lib-thumb soft-grad"><Music size={17} /></div>
                {/if}
                {#if !sidebarCollapsed}
                  <div class="lib-meta">
                    <div class="truncate lib-name">{pl.name}</div>
                    <div class="lib-sub">{pl.trackCount} şarkı</div>
                  </div>
                {/if}
              </button>
            {/each}
          {/if}
        </div>
      </aside>
    {/if}

    <!-- MAIN FLOATING STAGE PANEL -->
    <main
      class="panel main-stage"
      bind:this={mainViewEl}
      style="--page-tint: {pageTint || 'var(--accent-dim)'}"
    >
      <!-- ==================== HOME ==================== -->
      {#if view.type === "home"}
        <div class="page">
          {#if !isMobile}
            <div class="home-top">
              <h1 class="greeting">{getGreeting()}</h1>
              <div class="chip-strip no-scrollbar">
                {#each MOODS as m}
                  <button class="chip" class:active={activeMood === m.id} onclick={() => selectMood(m.id)}>
                    {m.label}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if activeMood !== "Tümü"}
            <div class="mood-hero" style="--mood-tint: {activeMoodDef.tint}">
              <div>
                <span class="eyebrow">KATEGORİ</span>
                <h2>{activeMoodDef.label}</h2>
                <p>{activeMoodDef.desc}</p>
              </div>
              <div class="hero-btns">
                {#if moodTracks.length > 0}
                  <button class="btn-primary" onclick={() => playTrack(moodTracks[0], moodTracks, 0)}>
                    <Play size={17} fill="currentColor" /> Çal
                  </button>
                  <button class="btn-ghost" onclick={() => playShuffledList(moodTracks)}>
                    <Shuffle size={15} /> Karıştır
                  </button>
                {/if}
                <button class="btn-ghost" onclick={() => selectMood("Tümü")}>Tümü</button>
              </div>
            </div>

            {#if moodLoading}
              <div class="empty-msg">{activeMoodDef.label} yükleniyor...</div>
            {:else}
              {#if moodAlbums.length > 0}
                <section class="shelf">
                  <h2>Albümler</h2>
                  <div class="card-shelf no-scrollbar">
                    {#each moodAlbums as card}
                      {@render mediaCard(card.title, card.subtitle, card.thumbnail, () => openCard(card), { badge: "ALBÜM" })}
                    {/each}
                  </div>
                </section>
              {/if}

              {#if moodPlaylists.length > 0}
                <section class="shelf">
                  <h2>Çalma Listeleri</h2>
                  <div class="card-shelf no-scrollbar">
                    {#each moodPlaylists as card}
                      {@render mediaCard(card.title, card.subtitle, card.thumbnail, () => openCard(card))}
                    {/each}
                  </div>
                </section>
              {/if}

              {#if moodTracks.length > 0}
                <section class="shelf">
                  <h2>Şarkılar</h2>
                  <div class="track-list">
                    {#each moodTracks as track, i}
                      {@render trackRow(track, i, () => playTrack(track, moodTracks, i))}
                    {/each}
                  </div>
                </section>
              {/if}
            {/if}
          {:else}
            <!-- Quick Resume Grid -->
            {#if history.length > 0}
              <div class="quick-grid">
                {#each history.slice(0, 6) as track}
                  <div
                    class="quick-pill"
                    role="button"
                    tabindex="0"
                    onclick={() => playTrack(track)}
                    onkeydown={(e) => e.key === "Enter" && playTrack(track)}
                    oncontextmenu={(e) => openContextMenu(e, track)}
                  >
                    <img src={track.thumbnail} alt="" class="quick-img" loading="lazy" />
                    <div class="quick-meta">
                      <div class="truncate quick-title">{track.title}</div>
                      <div class="truncate quick-sub">{track.artist}</div>
                    </div>
                    {#if currentTrack?.id === track.id}
                      <span class="eq-bars" class:paused={!isPlaying}><span></span><span></span><span></span></span>
                    {:else if !isMobile}
                      <div class="quick-play"><Play size={15} fill="currentColor" /></div>
                    {/if}
                  </div>
                {/each}
              </div>
            {/if}

            <!-- Frequently Played (Local Personalization!) -->
            {#if homeTopPlayed.length > 0}
              <section class="shelf">
                <div class="shelf-head">
                  <h2>Sık Dinlediklerin</h2>
                  <button class="see-all" onclick={openProfileView}>Özetin →</button>
                </div>
                <div class="card-shelf no-scrollbar">
                  {#each homeTopPlayed as st}
                    {@const t: Track = { id: st.id, title: st.title, artist: st.artist, album: "", durationSec: 0, thumbnail: st.thumbnail }}
                    {@render mediaCard(st.title, `${st.artist} • ${st.playCount} dinleme`, st.thumbnail, () => playTrack(t), {
                      onMenu: (e) => openContextMenu(e, t),
                    })}
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Consistent Multi-Seed Recommendations -->
            {#if homeRecommended.length > 0}
              <section class="shelf">
                <div class="shelf-head">
                  <h2>Sana Özel Önerilenler</h2>
                  <button class="see-all" onclick={() => openDiscover("recommended")}>Tümünü gör</button>
                </div>
                <div class="card-shelf no-scrollbar">
                  {#each homeRecommended as track}
                    {@render mediaCard(track.title, track.artist, track.thumbnail, () => playTrack(track), {
                      onMenu: (e) => openContextMenu(e, track),
                    })}
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Weekly Top 50 -->
            {#if homeTopPreview.length > 0}
              <section class="shelf">
                <div class="shelf-head">
                  <h2>Haftanın Top 50'si</h2>
                  <button class="see-all" onclick={() => openDiscover("top50")}>Tümünü gör</button>
                </div>
                <div class="card-shelf no-scrollbar">
                  {#each homeTopPreview as track, i}
                    {@render mediaCard(track.title, track.artist, track.thumbnail, () => playTrack(track, homeTopPreview, i), {
                      badge: `#${i + 1}`,
                      onMenu: (e) => openContextMenu(e, track),
                    })}
                  {/each}
                </div>
              </section>
            {/if}

            {#if homeLoading}
              <div class="empty-msg">Müzikler yükleniyor...</div>
            {:else}
              {#each homeSections as section}
                <section class="shelf">
                  <h2>{section.title}</h2>
                  <div class="card-shelf no-scrollbar">
                    {#each section.items as card}
                      {@render mediaCard(card.title, card.subtitle, card.thumbnail, () => openCard(card), {
                        round: card.kind === "artist",
                        badge: card.kind === "album" ? "ALBÜM" : undefined,
                      })}
                    {/each}
                  </div>
                </section>
              {/each}
            {/if}
          {/if}
        </div>

      <!-- ==================== SEARCH & BROWSE ==================== -->
      {:else if view.type === "search"}
        <div class="page">
          {#if isMobile}
            <div class="mob-search-wrap" onclick={(e) => e.stopPropagation()}>
              <div class="mob-search-box">
                <Search size={18} />
                <input
                  bind:this={searchInputEl}
                  type="text"
                  placeholder="Şarkı, sanatçı veya albüm ara..."
                  bind:value={searchQuery}
                  oninput={onSearchType}
                  onkeydown={(e) => e.key === "Enter" && searchQuery.trim() && executeSearch(searchQuery)}
                />
                {#if searchQuery}
                  <button class="clear-x" onclick={() => { searchQuery = ""; searchSuggestions = []; showSuggestions = false; }}>
                    <X size={16} />
                  </button>
                {/if}
              </div>
              {#if showSuggestions && searchSuggestions.length > 0}
                <div class="sugg-dropdown mob">
                  {#each searchSuggestions as s}
                    <button class="sugg-item" onclick={() => executeSearch(s)}>
                      <Search size={15} />
                      <span class="truncate">{s}</span>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          {#if !activeSearchQuery}
            {#if recentSearches.length > 0}
              <section class="shelf">
                <h2>Son Aramalar</h2>
                <div class="recent-wrap">
                  {#each recentSearches as rq}
                    <div class="recent-pill">
                      <button class="rp-q" onclick={() => executeSearch(rq)}>{rq}</button>
                      <button class="rp-x" onclick={() => removeRecentSearch(rq)}><X size={13} /></button>
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <section class="shelf">
              <h2>Keşfet</h2>
              <div class="browse-featured">
                <button class="browse-card" style="--tile: #D4AF37" onclick={() => openDiscover("top50")}>
                  <TrendingUp size={22} />
                  <div>
                    <div class="bc-title">Haftanın Top 50'si</div>
                    <div class="bc-sub">En çok dinlenen güncel şarkılar</div>
                  </div>
                </button>
                <button class="browse-card" style="--tile: #10B981" onclick={() => openDiscover("new")}>
                  <Sparkles size={22} />
                  <div>
                    <div class="bc-title">Yeni Çıkanlar</div>
                    <div class="bc-sub">Yeni albümler ve tekliler</div>
                  </div>
                </button>
              </div>
            </section>

            <section class="shelf">
              <h2>Türler & Ruh Hali</h2>
              <div class="genre-grid">
                {#each MOODS.filter((m) => m.id !== "Tümü") as m}
                  <button class="genre-tile" style="--tile: {m.tint}" onclick={() => selectMood(m.id)}>
                    <span class="genre-accent"></span>
                    <div class="genre-body">
                      <div class="genre-name">{m.label}</div>
                      <div class="truncate genre-desc">{m.desc}</div>
                    </div>
                  </button>
                {/each}
              </div>
            </section>
          {:else}
            <div class="search-res-head">
              <div>
                <span class="eyebrow">ARAMA SONUÇLARI</span>
                <h1 class="page-h1">"{activeSearchQuery}"</h1>
              </div>
              <button class="btn-ghost sm" onclick={clearActiveSearch}>Temizle</button>
            </div>

            <div class="chip-strip no-scrollbar" style="margin-bottom:20px">
              <button class="chip" class:active={searchTab === "all"} onclick={() => (searchTab = "all")}>Tümü</button>
              <button class="chip" class:active={searchTab === "songs"} onclick={() => (searchTab = "songs")}>Şarkılar ({searchRes.tracks.length})</button>
              <button class="chip" class:active={searchTab === "artists"} onclick={() => (searchTab = "artists")}>Sanatçılar ({searchRes.artists.length})</button>
              <button class="chip" class:active={searchTab === "albums"} onclick={() => (searchTab = "albums")}>Albümler ({searchRes.albums.length})</button>
              <button class="chip" class:active={searchTab === "playlists"} onclick={() => (searchTab = "playlists")}>Listeler ({searchRes.playlists.length})</button>
            </div>

            {#if searchLoading}
              <div class="empty-msg">Aranıyor...</div>
            {:else if searchRes.tracks.length === 0 && searchRes.artists.length === 0 && searchRes.albums.length === 0}
              <div class="empty-msg">Sonuç bulunamadı.</div>
            {:else}
              {#if searchTab === "all" && (searchRes.topArtist || searchRes.topTrack)}
                <div class="search-split">
                  <div class="top-hit-col">
                    <h2 class="sub-h2">En İyi Sonuç</h2>
                    {#if searchRes.topArtist}
                      <div class="top-hit-card" role="button" tabindex="0" onclick={() => openArtistById(searchRes.topArtist!.id, searchRes.topArtist!.title)}>
                        <img src={searchRes.topArtist.thumbnail} alt="" class="top-hit-img round-art" />
                        <h3>{searchRes.topArtist.title}</h3>
                        <p>Sanatçı</p>
                      </div>
                    {:else if searchRes.topTrack}
                      <div class="top-hit-card" role="button" tabindex="0" onclick={() => playTrack(searchRes.topTrack!)}>
                        <img src={searchRes.topTrack.thumbnail} alt="" class="top-hit-img" />
                        <h3 class="truncate">{searchRes.topTrack.title}</h3>
                        <p class="truncate">Şarkı • {searchRes.topTrack.artist}</p>
                        <div class="top-hit-fab"><Play size={20} fill="currentColor" /></div>
                      </div>
                    {/if}
                  </div>

                  {#if searchRes.tracks.length > 0}
                    <div class="top-songs-col">
                      <h2 class="sub-h2">Şarkılar</h2>
                      <div class="track-list">
                        {#each searchRes.tracks.slice(0, 4) as track, i}
                          <!-- IMPORTANT: Single track play -> automatically starts Similar Radio instead of same-name search results! -->
                          {@render trackRow(track, i, () => playTrack(track))}
                        {/each}
                      </div>
                    </div>
                  {/if}
                </div>
              {/if}

              {#if searchTab === "songs" && searchRes.tracks.length > 0}
                <section class="shelf">
                  <div class="track-list">
                    {#each searchRes.tracks as track, i}
                      {@render trackRow(track, i, () => playTrack(track))}
                    {/each}
                  </div>
                </section>
              {/if}

              {#if (searchTab === "all" || searchTab === "artists") && searchRes.artists.length > 0}
                <section class="shelf">
                  <h2>Sanatçılar</h2>
                  <div class="card-shelf no-scrollbar">
                    {#each searchRes.artists as artist}
                      {@render mediaCard(artist.title, artist.subtitle || "Sanatçı", artist.thumbnail, () => openArtistById(artist.id, artist.title), { round: true })}
                    {/each}
                  </div>
                </section>
              {/if}

              {#if (searchTab === "all" || searchTab === "albums") && searchRes.albums.length > 0}
                <section class="shelf">
                  <h2>Albümler</h2>
                  <div class="card-shelf no-scrollbar">
                    {#each searchRes.albums as album}
                      {@render mediaCard(album.title, album.subtitle, album.thumbnail, () => openCard(album), { badge: "ALBÜM" })}
                    {/each}
                  </div>
                </section>
              {/if}

              {#if (searchTab === "all" || searchTab === "playlists") && searchRes.playlists.length > 0}
                <section class="shelf">
                  <h2>Çalma Listeleri</h2>
                  <div class="card-shelf no-scrollbar">
                    {#each searchRes.playlists as pl}
                      {@render mediaCard(pl.title, pl.subtitle, pl.thumbnail, () => openCard(pl))}
                    {/each}
                  </div>
                </section>
              {/if}

              {#if searchTab === "all" && searchRes.tracks.length > 4}
                <section class="shelf">
                  <h2>Diğer Şarkılar</h2>
                  <div class="track-list">
                    {#each searchRes.tracks.slice(4) as track, i}
                      {@render trackRow(track, i + 4, () => playTrack(track))}
                    {/each}
                  </div>
                </section>
              {/if}
            {/if}
          {/if}
        </div>

      <!-- ==================== MOBILE LIBRARY ==================== -->
      {:else if view.type === "library"}
        <div class="page">
          <button class="mob-import-banner" onclick={() => openImportModal("playlist")}>
            <div class="mib-icon"><Link2 size={18} /></div>
            <div class="mib-text">
              <div class="mib-title">Çalma Listesi İçe Aktar</div>
              <div class="mib-sub">Spotify veya YouTube linkiyle aktar</div>
            </div>
            <ChevronRight size={18} />
          </button>

          <div class="chip-strip no-scrollbar" style="margin-bottom:16px">
            <button class="chip" class:active={libraryFilter === "all"} onclick={() => (libraryFilter = "all")}>Tümü</button>
            <button class="chip" class:active={libraryFilter === "playlists"} onclick={() => (libraryFilter = "playlists")}>Listeler ({playlists.length})</button>
            <button class="chip" class:active={libraryFilter === "downloads"} onclick={() => (libraryFilter = "downloads")}>İndirilenler ({downloads.length})</button>
          </div>

          <div class="mob-lib-list">
            {#if libraryFilter === "all"}
              <button class="mob-lib-row" onclick={() => navigate({ type: "liked" })}>
                <div class="ml-thumb gold-grad"><Heart size={22} fill="currentColor" /></div>
                <div class="ml-meta">
                  <div class="ml-title">Beğenilen Şarkılar</div>
                  <div class="ml-sub">{likedTracks.length} şarkı</div>
                </div>
              </button>
            {/if}

            {#if libraryFilter === "all" || libraryFilter === "downloads"}
              <button class="mob-lib-row" onclick={() => navigate({ type: "downloads" })}>
                <div class="ml-thumb soft-grad"><HardDriveDownload size={22} /></div>
                <div class="ml-meta">
                  <div class="ml-title">İndirilenler</div>
                  <div class="ml-sub">{downloads.length} şarkı • {formatBytes(totalDownloadBytes)}</div>
                </div>
              </button>
            {/if}

            {#if libraryFilter === "all" || libraryFilter === "playlists"}
              {#each playlists as pl}
                <button class="mob-lib-row" onclick={() => openPlaylist(pl)}>
                  {#if pl.thumbnail}
                    <img src={pl.thumbnail} alt="" class="ml-thumb" loading="lazy" />
                  {:else}
                    <div class="ml-thumb soft-grad"><Music size={20} /></div>
                  {/if}
                  <div class="ml-meta">
                    <div class="truncate ml-title">{pl.name}</div>
                    <div class="ml-sub">{pl.trackCount} şarkı</div>
                  </div>
                </button>
              {/each}
              <button class="mob-lib-row" onclick={() => openImportModal("new")}>
                <div class="ml-thumb dashed-thumb"><Plus size={22} /></div>
                <div class="ml-meta">
                  <div class="ml-title">Yeni çalma listesi oluştur</div>
                  <div class="ml-sub">Boş liste başlat</div>
                </div>
              </button>
            {/if}
          </div>
        </div>

      <!-- ==================== ARTIST PROFILE ==================== -->
      {:else if view.type === "artist"}
        <div class="page">
          {#if artistLoading}
            <div class="empty-msg">Sanatçı profili yükleniyor...</div>
          {:else if artistProfile}
            <div class="hero">
              {#if artistProfile.thumbnail}
                <img src={artistProfile.thumbnail} alt="" class="hero-art round-art" />
              {:else}
                <div class="hero-art round-art gold-grad"><User size={50} /></div>
              {/if}
              <div class="hero-info">
                <span class="eyebrow">SANATÇI</span>
                <h1>{artistProfile.name}</h1>
                {#if artistProfile.subscribers}<p>{artistProfile.subscribers}</p>{/if}
                <div class="hero-btns">
                  {#if artistProfile.topTracks.length > 0}
                    <button class="btn-primary" onclick={() => playTrack(artistProfile!.topTracks[0], artistProfile!.topTracks, 0)}>
                      <Play size={17} fill="currentColor" /> Çal
                    </button>
                    <button class="btn-ghost" onclick={() => playShuffledList(artistProfile!.topTracks)}>
                      <Shuffle size={15} /> Karıştır
                    </button>
                  {/if}
                </div>
              </div>
            </div>

            {#if artistProfile.topTracks.length > 0}
              <section class="shelf">
                <h2>Popüler</h2>
                <div class="track-list">
                  {#each artistProfile.topTracks as track, i}
                    {@render trackRow(track, i, () => playTrack(track, artistProfile!.topTracks, i))}
                  {/each}
                </div>
              </section>
            {/if}

            {#if artistProfile.albums.length > 0}
              <section class="shelf">
                <h2>Albümler</h2>
                <div class="card-shelf no-scrollbar">
                  {#each artistProfile.albums as album}
                    {@render mediaCard(album.title, album.subtitle, album.thumbnail, () => openCard(album), { badge: "ALBÜM" })}
                  {/each}
                </div>
              </section>
            {/if}

            {#if artistProfile.singles.length > 0}
              <section class="shelf">
                <h2>Single'lar ve EP'ler</h2>
                <div class="card-shelf no-scrollbar">
                  {#each artistProfile.singles as single}
                    {@render mediaCard(single.title, single.subtitle, single.thumbnail, () => openCard(single))}
                  {/each}
                </div>
              </section>
            {/if}

            {#if artistProfile.relatedArtists.length > 0}
              <section class="shelf">
                <h2>Benzer Sanatçılar</h2>
                <div class="card-shelf no-scrollbar">
                  {#each artistProfile.relatedArtists as rel}
                    {@render mediaCard(rel.title, "Sanatçı", rel.thumbnail, () => openArtistById(rel.id, rel.title), { round: true })}
                  {/each}
                </div>
              </section>
            {/if}
          {:else}
            <div class="empty-msg">Sanatçı bulunamadı.</div>
          {/if}
        </div>

      <!-- ==================== DISCOVER / CHARTS ==================== -->
      {:else if view.type === "discover"}
        <div class="page">
          <div class="home-top">
            <h1 class="greeting">Keşfet</h1>
            <div class="chip-strip no-scrollbar">
              <button class="chip" class:active={discoverTab === "top50"} onclick={() => (discoverTab = "top50")}>Haftanın Top 50</button>
              <button class="chip" class:active={discoverTab === "new"} onclick={() => (discoverTab = "new")}>Yeni Çıkanlar</button>
              <button class="chip" class:active={discoverTab === "recommended"} onclick={() => (discoverTab = "recommended")}>Sana Özel</button>
            </div>
          </div>

          {#if discoverLoading}
            <div class="empty-msg">Yükleniyor...</div>
          {:else if discoverTab === "top50"}
            <div class="hero">
              <div class="hero-art gold-grad"><TrendingUp size={46} /></div>
              <div class="hero-info">
                <span class="eyebrow">LİSTE</span>
                <h1>Haftanın Top 50</h1>
                <p>{chartTracks.length} şarkı</p>
                {#if chartTracks.length > 0}
                  <div class="hero-btns">
                    <button class="btn-primary" onclick={() => playTrack(chartTracks[0], chartTracks, 0)}><Play size={17} fill="currentColor" /> Çal</button>
                    <button class="btn-ghost" onclick={() => playShuffledList(chartTracks)}><Shuffle size={15} /> Karıştır</button>
                  </div>
                {/if}
              </div>
            </div>
            <div class="track-list">
              {#each chartTracks as track, i}
                {@render trackRow(track, i, () => playTrack(track, chartTracks, i))}
              {/each}
            </div>
          {:else if discoverTab === "new"}
            {#each newReleaseSections as section}
              <section class="shelf">
                <h2>{section.title}</h2>
                <div class="card-shelf no-scrollbar">
                  {#each section.items as card}
                    {@render mediaCard(card.title, card.subtitle, card.thumbnail, () => openCard(card), { badge: card.kind === "album" ? "ALBÜM" : undefined })}
                  {/each}
                </div>
              </section>
            {/each}
          {:else}
            <div class="hero">
              <div class="hero-art gold-grad"><Sparkles size={46} /></div>
              <div class="hero-info">
                <span class="eyebrow">SENİN İÇİN</span>
                <h1>Sana Özel Önerilenler</h1>
                <p>{recommendedTracks.length} şarkı</p>
                {#if recommendedTracks.length > 0}
                  <div class="hero-btns">
                    <button class="btn-primary" onclick={() => playTrack(recommendedTracks[0], recommendedTracks, 0)}><Play size={17} fill="currentColor" /> Çal</button>
                    <button class="btn-ghost" onclick={() => playShuffledList(recommendedTracks)}><Shuffle size={15} /> Karıştır</button>
                  </div>
                {/if}
              </div>
            </div>
            <div class="track-list">
              {#each recommendedTracks as track, i}
                {@render trackRow(track, i, () => playTrack(track, recommendedTracks, i))}
              {/each}
            </div>
          {/if}
        </div>

      <!-- ==================== LIKED ==================== -->
      {:else if view.type === "liked"}
        <div class="page">
          <div class="hero">
            <div class="hero-art gold-grad"><Heart size={48} fill="currentColor" /></div>
            <div class="hero-info">
              <span class="eyebrow">KİTAPLIK</span>
              <h1>Beğenilen Şarkılar</h1>
              <p>{likedTracks.length} şarkı</p>
              {#if likedTracks.length > 0}
                <div class="hero-btns">
                  <button class="btn-primary" onclick={() => playTrack(likedTracks[0], likedTracks, 0)}><Play size={17} fill="currentColor" /> Çal</button>
                  <button class="btn-ghost" onclick={() => playShuffledList(likedTracks)}><Shuffle size={15} /> Karıştır</button>
                  <button class="btn-ghost" disabled={bulkDownloading} onclick={() => handleBulkDownload(likedTracks)}>
                    <Download size={15} /> {bulkDownloading ? bulkProgress : "Tümünü İndir"}
                  </button>
                </div>
              {/if}
            </div>
          </div>

          {#if likedTracks.length > 6}
            <div class="inline-filter">
              <Search size={15} />
              <input type="text" placeholder="Beğenilenlerde ara..." bind:value={listFilter} />
              {#if listFilter}<button class="clear-x" onclick={() => (listFilter = "")}><X size={14} /></button>{/if}
            </div>
          {/if}

          <div class="track-list">
            {#each filteredLiked as track, i}
              {@render trackRow(track, i, () => playTrack(track, filteredLiked, i))}
            {/each}
          </div>
        </div>

      <!-- ==================== DOWNLOADS ==================== -->
      {:else if view.type === "downloads"}
        <div class="page">
          <div class="hero">
            <div class="hero-art gold-grad"><HardDriveDownload size={46} /></div>
            <div class="hero-info">
              <span class="eyebrow">ÇEVRİMDIŞI</span>
              <h1>İndirilenler</h1>
              <p>{downloads.length} şarkı • {formatBytes(totalDownloadBytes)}</p>
              {#if downloads.length > 0}
                <div class="hero-btns">
                  <button class="btn-primary" onclick={() => playTrack(downloads[0].track, downloads.map((d) => d.track), 0)}>
                    <Play size={17} fill="currentColor" /> Çal
                  </button>
                  <button class="btn-ghost" onclick={() => playShuffledList(downloads.map((d) => d.track))}>
                    <Shuffle size={15} /> Karıştır
                  </button>
                </div>
              {/if}
            </div>
          </div>

          {#if downloads.length > 6}
            <div class="inline-filter">
              <Search size={15} />
              <input type="text" placeholder="İndirilenlerde ara..." bind:value={listFilter} />
              {#if listFilter}<button class="clear-x" onclick={() => (listFilter = "")}><X size={14} /></button>{/if}
            </div>
          {/if}

          {#if downloads.length === 0}
            <div class="empty-msg">Henüz çevrimdışı indirilen şarkı yok.</div>
          {:else}
            <div class="track-list">
              {#each filteredDownloads as dl, i}
                {@render trackRow(
                  dl.track,
                  i,
                  () => playTrack(dl.track, filteredDownloads.map((d) => d.track), i),
                  { subCol: formatBytes(dl.fileSize), isDownload: true }
                )}
              {/each}
            </div>
          {/if}
        </div>

      <!-- ==================== PLAYLIST / ALBUM ==================== -->
      {:else if view.type === "playlist"}
        <div class="page">
          <div class="hero">
            {#if view.thumbnail}
              <img src={view.thumbnail} alt="" class="hero-art" />
            {:else}
              <div class="hero-art gold-grad">
                {#if view.kind === "album"}<Disc3 size={46} />{:else}<Music size={44} />{/if}
              </div>
            {/if}
            <div class="hero-info">
              <span class="eyebrow">{view.kind === "album" ? "ALBÜM" : "ÇALMA LİSTESİ"}</span>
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
                  <button class="btn-primary" onclick={() => playTrack(activePlaylistTracks[0], activePlaylistTracks, 0)}>
                    <Play size={17} fill="currentColor" /> Çal
                  </button>
                  <button class="btn-ghost" onclick={() => playShuffledList(activePlaylistTracks)}>
                    <Shuffle size={15} /> Karıştır
                  </button>
                  <button class="btn-ghost" disabled={bulkDownloading} onclick={() => handleBulkDownload(activePlaylistTracks)}>
                    <Download size={15} /> {bulkDownloading ? bulkProgress : "İndir"}
                  </button>
                {/if}
                {#if view.isLocal}
                  <button
                    class="btn-ghost"
                    onclick={() => {
                      if (view.type === "playlist") {
                        renameTargetId = view.id;
                        renameValue = view.name;
                        showRenameModal = true;
                      }
                    }}
                  >
                    <Pencil size={14} /> Yeniden Adlandır
                  </button>
                  <button
                    class="btn-ghost danger"
                    onclick={async () => {
                      if (view.type === "playlist") {
                        await api.deletePlaylist(view.id);
                        playlists = await api.getPlaylists();
                        navigate({ type: isMobile ? "library" : "home" });
                        showToast("Çalma listesi silindi");
                      }
                    }}
                  >
                    <Trash2 size={14} /> Sil
                  </button>
                {/if}
              </div>
            </div>
          </div>

          {#if activePlaylistTracks.length > 6}
            <div class="inline-filter">
              <Search size={15} />
              <input type="text" placeholder="Bu listede ara..." bind:value={listFilter} />
              {#if listFilter}<button class="clear-x" onclick={() => (listFilter = "")}><X size={14} /></button>{/if}
            </div>
          {/if}

          {#if playlistLoading}
            <div class="empty-msg">Şarkılar yükleniyor...</div>
          {:else}
            <div class="track-list">
              {#each filteredPlaylistTracks as track, i}
                {@render trackRow(
                  track,
                  i,
                  () => playTrack(track, filteredPlaylistTracks, i),
                  { playlistId: view.isLocal ? view.id : undefined }
                )}
              {/each}
            </div>
          {/if}
        </div>

      <!-- ==================== PROFILE & LOCAL LISTENING STATS ==================== -->
      {:else if view.type === "profile"}
        <div class="page">
          <div class="profile-hero">
            <button class="profile-avatar-btn" onclick={() => avatarInputEl?.click()} title="Fotoğraf Değiştir">
              {#if settings.profileAvatar}
                <img src={settings.profileAvatar} alt="" class="profile-avatar-img" />
              {:else}
                <div class="profile-avatar-img placeholder"><User size={42} /></div>
              {/if}
              <span class="avatar-edit-badge">Değiştir</span>
            </button>
            <input bind:this={avatarInputEl} type="file" accept="image/*" style="display:none" onchange={handleAvatarFile} />
            <div class="profile-hero-info">
              <span class="eyebrow">PROFİL & DİNLEME ÖZETİ</span>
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

          <div class="chip-strip no-scrollbar" style="margin-bottom:20px">
            <button class="chip" class:active={statsPeriod === "month"} onclick={() => loadStats("month")}>Bu Ay</button>
            <button class="chip" class:active={statsPeriod === "year"} onclick={() => loadStats("year")}>Bu Yıl</button>
            <button class="chip" class:active={statsPeriod === "all"} onclick={() => loadStats("all")}>Tüm Zamanlar</button>
          </div>

          {#if statsLoading}
            <div class="empty-msg">Özet hazırlanıyor...</div>
          {:else if listeningStats}
            <div class="stat-cards">
              <div class="stat-card">
                <span class="stat-lbl">Dinleme Süresi</span>
                <strong class="stat-num">{formatListenTime(listeningStats.totalSec)}</strong>
              </div>
              <div class="stat-card">
                <span class="stat-lbl">Dinlenen Şarkı</span>
                <strong class="stat-num">{listeningStats.totalPlays}</strong>
              </div>
              <div class="stat-card">
                <span class="stat-lbl">Farklı Sanatçı</span>
                <strong class="stat-num">{listeningStats.uniqueArtists}</strong>
              </div>
            </div>

            {#if listeningStats.peakHour != null}
              <div class="peak-pill">
                En aktif dinleme saatin: <strong>{formatPeakHourLabel(listeningStats.peakHour)}</strong>
              </div>
            {/if}

            {#if listeningStats.totalPlays === 0}
              <div class="empty-msg">Bu dönem için henüz dinleme kaydın yok. Müzik dinledikçe özetin burada oluşacak.</div>
            {:else}
              {#if listeningStats.topArtists.length > 0}
                <section class="shelf">
                  <h2>En Çok Dinlediğin Sanatçılar</h2>
                  <div class="stat-list">
                    {#each listeningStats.topArtists as item, i}
                      <button class="stat-row" onclick={() => openArtistFromTrack({ artist: item.artist, artistId: null })}>
                        <span class="stat-rank">#{i + 1}</span>
                        {#if item.thumbnail}
                          <img src={item.thumbnail} alt="" class="stat-thumb round-art" loading="lazy" />
                        {:else}
                          <div class="stat-thumb round-art placeholder"><User size={16} /></div>
                        {/if}
                        <div class="stat-meta">
                          <div class="truncate stat-title">{item.artist}</div>
                          <div class="stat-sub">{item.playCount} dinleme • {formatListenTime(item.totalSec)}</div>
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
                        <div class="stat-meta">
                          <div class="truncate stat-title">{item.title}</div>
                          <div class="truncate stat-sub">{item.artist} • {item.playCount} dinleme • {formatListenTime(item.totalSec)}</div>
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

      <!-- ==================== SETTINGS ==================== -->
      {:else if view.type === "settings"}
        <div class="page settings-page">
          <h1 class="greeting" style="margin-bottom:20px">Ayarlar</h1>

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
              <label>Arka Plan <input type="color" value={settings.bgColor} oninput={(e) => saveSettingsNow({ ...settings, bgColor: (e.target as HTMLInputElement).value })} /></label>
              <label>Vurgu Rengi <input type="color" value={settings.accentColor} oninput={(e) => saveSettingsNow({ ...settings, accentColor: (e.target as HTMLInputElement).value })} /></label>
            </div>
          </div>

          <div class="setting-card">
            <h3>Ses ve Oynatma</h3>
            <div class="setting-row">
              <div>
                <div class="s-label">Ses Kalitesi</div>
                <div class="s-sub">Veri Tasarrufu daha az internet kullanır</div>
              </div>
              <div class="seg-group">
                {#each [
                  { id: "low", label: "Tasarruf" },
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
                <div class="s-label">Benzer Şarkılarla Otomatik Devam</div>
                <div class="s-sub">Liste bitince benzer şarkıları otomatik çalar</div>
              </div>
              <input type="checkbox" class="toggle" checked={settings.autoplayRadio !== false} onchange={(e) => saveSettingsNow({ ...settings, autoplayRadio: (e.target as HTMLInputElement).checked })} />
            </div>
            <div class="setting-row">
              <div>
                <div class="s-label">Görsel Veri Tasarrufu</div>
                <div class="s-sub">Kapak görsellerini daha hafif boyutta yükler</div>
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
                class="text-input sm"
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
                <div class="s-label">Chester Music v4.2.1</div>
                <div class="s-sub">{updateInfo?.hasUpdate ? `Yeni sürüm hazır: v${updateInfo.latestVersion}` : "Güncel"}</div>
              </div>
              <div class="upd-btns">
                <button class="btn-ghost sm" onclick={() => handleCheckUpdates(true)} disabled={checkingUpdate}>
                  <RefreshCw size={14} /> {checkingUpdate ? "Denetleniyor..." : "Denetle"}
                </button>
                {#if updateInfo?.hasUpdate}
                  <button class="btn-primary sm" onclick={handleInstallUpdate} disabled={installingUpdate}>
                    {installingUpdate ? "İndiriliyor..." : isMobile ? "İndir" : "İndir ve Kur"}
                  </button>
                {/if}
              </div>
            </div>
          </div>

          {#if !isMobile}
            <div class="setting-card">
              <h3>Discord ve Sistem</h3>
              <div class="setting-row">
                <div>
                  <div class="s-label">Bilgisayar açıldığında otomatik başlat</div>
                  <div class="s-sub">Sistem başlangıcında Chester Music'i açar</div>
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

    <!-- RIGHT FLOATING PANEL (Queue / Lyrics — Desktop only) -->
    {#if rightPanel !== "none" && !isMobile}
      <aside class="panel right-panel">
        <div class="rp-head">
          <span>{rightPanel === "queue" ? `Sıra (${queue.length})` : "Şarkı Sözleri"}</span>
          <div class="rp-acts">
            {#if rightPanel === "queue" && queue.length > 1}
              <button class="rp-clear" onclick={() => { queue = currentTrack ? [currentTrack] : []; unshuffledQueue = []; queueIndex = currentTrack ? 0 : -1; userQueuedCount = 0; }}>
                Temizle
              </button>
            {/if}
            <button class="icon-circle sm" onclick={() => (rightPanel = "none")}><X size={15} /></button>
          </div>
        </div>

        {#if rightPanel === "queue"}
          <div class="rp-list">
            {#each queue as track, i}
              <div class="rp-track" class:active={i === queueIndex}>
                <button class="rp-track-btn" onclick={() => playTrack(track, queue, i, true, 0, true, true)}>
                  <img src={track.thumbnail} alt="" class="rp-art" />
                  <div class="rp-meta">
                    <div class="truncate rp-title">{track.title}</div>
                    <div class="truncate rp-artist">{track.artist}</div>
                  </div>
                </button>
                <div class="rp-ctrl">
                  {#if i > 0}<button class="rp-mini" onclick={() => moveQueueItem(i, i - 1)}>↑</button>{/if}
                  {#if i < queue.length - 1}<button class="rp-mini" onclick={() => moveQueueItem(i, i + 1)}>↓</button>{/if}
                  <button class="rp-mini" onclick={() => removeFromQueue(i)}><X size={13} /></button>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <div class="lyrics-box">
            {#if lyricsLoading}
              <div class="empty-msg">Şarkı sözleri aranıyor...</div>
            {:else if parsedSyncedLyrics.length > 0}
              <div class="synced-list">
                {#each parsedSyncedLyrics as line, idx}
                  <button
                    data-lyric-idx={idx}
                    class="lyric-line"
                    class:active={idx === activeLyricIdx}
                    class:past={idx < activeLyricIdx}
                    onclick={() => seekTo(line.time)}
                  >
                    {line.text}
                  </button>
                {/each}
              </div>
            {:else if lyrics?.plain}
              <pre class="lyrics-plain">{lyrics.plain}</pre>
            {:else}
              <div class="empty-msg">Bu şarkı için söz bulunamadı.</div>
            {/if}
          </div>
        {/if}
      </aside>
    {/if}
  </div>

  <!-- ==================== BOTTOM PLAYER BAR (Desktop & Floating Mobile Mini-Player) ==================== -->
  <footer
    class="player-bar"
    class:has-track={Boolean(displayTrack)}
    style={isMobile && npTint ? `--mini-tint: ${npTint}` : ""}
    onclick={() => {
      if (isMobile && displayTrack) {
        nowPlayingExpanded = true;
        npTab = "cover";
        loadLyrics(displayTrack);
      }
    }}
  >
    {#if isMobile && displayTrack && displayDuration > 0}
      <div class="mini-progress-track">
        <div class="mini-progress-fill" style="width: {seekPct}%"></div>
      </div>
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
        >
          <img src={displayTrack.thumbnail} alt="" class="pb-art" />
        </button>
        <div class="pb-info">
          <div class="truncate pb-title">{displayTrack.title}</div>
          {#if controllingRemote && activeRemotePeer}
            <button class="truncate pb-remote" onclick={(e) => { e.stopPropagation(); openConnectModal(); }}>
              ● {activeRemotePeer.name}
            </button>
          {:else}
            <button class="truncate pb-artist artist-link" onclick={(e) => { e.stopPropagation(); openArtistFromTrack(displayTrack!); }}>
              {displayTrack.artist}
            </button>
          {/if}
        </div>
        {#if !isMobile}
          <button
            class="pb-heart"
            class:liked={likedSet.has(displayTrack.id)}
            onclick={(e) => { e.stopPropagation(); toggleLikeTrack(displayTrack!); }}
            title="Beğen"
          >
            <Heart size={16} fill={likedSet.has(displayTrack.id) ? "currentColor" : "none"} />
          </button>
        {/if}
      {:else}
        <div class="pb-empty">Bir şarkı seç</div>
      {/if}
    </div>

    <div class="pb-center" onclick={(e) => e.stopPropagation()}>
      <div class="pb-controls">
        {#if !isMobile}
          <button class="ctrl-btn" class:active={shuffle} onclick={toggleShuffle} title="Karıştır"><Shuffle size={16} /></button>
          <button class="ctrl-btn" onclick={playPrev} title="Önceki"><SkipBack size={18} fill="currentColor" /></button>
          <button class="play-fab" onclick={togglePlay} title="Oynat / Duraklat">
            {#if displayPlaying}<Pause size={17} fill="currentColor" />{:else}<Play size={17} fill="currentColor" />{/if}
          </button>
          <button class="ctrl-btn" onclick={playNext} title="Sonraki"><SkipForward size={18} fill="currentColor" /></button>
          <button class="ctrl-btn" class:active={repeat !== "off"} onclick={() => { repeat = repeat === "off" ? "all" : repeat === "all" ? "one" : "off"; saveSession(); }} title="Tekrarla">
            {#if repeat === "one"}<Repeat1 size={16} />{:else}<Repeat size={16} />{/if}
          </button>
        {:else if displayTrack}
          <button class="ctrl-btn" class:active={likedSet.has(displayTrack.id)} onclick={() => toggleLikeTrack(displayTrack!)}>
            <Heart size={19} fill={likedSet.has(displayTrack.id) ? "currentColor" : "none"} />
          </button>
          <button class="mob-play-btn" onclick={togglePlay}>
            {#if displayPlaying}<Pause size={22} fill="currentColor" />{:else}<Play size={22} fill="currentColor" />{/if}
          </button>
        {/if}
      </div>

      {#if !isMobile}
        <div class="scrub-row">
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
      {/if}
    </div>

    {#if !isMobile}
      <div class="pb-right" onclick={(e) => e.stopPropagation()}>
        <button class="ctrl-btn" class:active={Boolean(sleepEndAt || sleepAfterTrack)} onclick={() => (showSleepModal = true)} title="Uyku Zamanlayıcısı">
          <Moon size={16} />
          {#if sleepRemainingLabel}<span class="sleep-tag">{sleepRemainingLabel}</span>{/if}
        </button>
        <button
          class="ctrl-btn"
          class:active={rightPanel === "lyrics"}
          onclick={() => {
            rightPanel = rightPanel === "lyrics" ? "none" : "lyrics";
            if (rightPanel === "lyrics" && displayTrack) loadLyrics(displayTrack);
          }}
          title="Şarkı Sözleri"
        >
          <Mic2 size={16} />
        </button>
        <button class="ctrl-btn" class:active={rightPanel === "queue"} onclick={() => (rightPanel = rightPanel === "queue" ? "none" : "queue")} title="Sıra">
          <ListMusic size={17} />
        </button>
        <button class="ctrl-btn" class:active={connectedPeers.length > 0} onclick={openConnectModal} title="Cihazlar">
          <Smartphone size={16} />
          {#if connectedPeers.length > 0}<span class="mini-dot"></span>{/if}
        </button>
        <button class="ctrl-btn" onclick={toggleMute} title="Ses">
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
            title="Tam Ekran"
          >
            {#if nowPlayingExpanded}<Minimize2 size={15} />{:else}<Maximize2 size={15} />{/if}
          </button>
        {/if}
      </div>
    {/if}
  </footer>

  <!-- ==================== MOBILE 3-TAB BOTTOM NAV ==================== -->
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

<!-- ==================== FULL-SCREEN GRADIENT NOW PLAYING ==================== -->
{#if nowPlayingExpanded && displayTrack}
  <div class="np-sheet" class:mobile-np={isMobile} style="--np-tint: {npTint || 'var(--accent-dim)'}">
    <div class="np-top">
      <button class="icon-circle" onclick={() => (nowPlayingExpanded = false)} title="Kapat">
        {#if isMobile}<ChevronDown size={22} />{:else}<X size={19} />{/if}
      </button>
      <span class="np-heading">{npTab === "lyrics" ? "ŞARKI SÖZLERİ" : npTab === "queue" ? `SIRA (${queue.length})` : "ŞİMDİ ÇALIYOR"}</span>
      <button class="icon-circle" onclick={(e) => openContextMenu(e, displayTrack!)} title="Seçenekler">
        <MoreHorizontal size={20} />
      </button>
    </div>

    <div class="np-body" class:mobile-np={isMobile}>
      {#if !isMobile || npTab === "cover"}
        <div class="np-art-col">
          <img src={displayTrack.thumbnail} alt="" class="np-cover" class:paused={!displayPlaying} />

          <div class="np-meta-row">
            <div class="np-titles">
              <h2 class="truncate">{displayTrack.title}</h2>
              <button class="truncate np-artist artist-link" onclick={() => openArtistFromTrack(displayTrack!)}>
                {displayTrack.artist}
              </button>
            </div>
            <button class="np-like-btn" class:liked={likedSet.has(displayTrack.id)} onclick={() => toggleLikeTrack(displayTrack!)}>
              <Heart size={22} fill={likedSet.has(displayTrack.id) ? "currentColor" : "none"} />
            </button>
          </div>

          {#if controllingRemote && activeRemotePeer}
            <div class="np-remote-tag"><span class="live-dot"></span> {activeRemotePeer.name}</div>
          {/if}

          {#if isMobile}
            <div class="np-mob-transport">
              <div class="np-scrub">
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
                <div class="np-times">
                  <span>{formatTime(displayTime)}</span>
                  <span>{formatTime(displayDuration)}</span>
                </div>
              </div>

              <div class="np-main-btns">
                <button class="ctrl-btn" class:active={shuffle} onclick={toggleShuffle}><Shuffle size={21} /></button>
                <button class="ctrl-btn white" onclick={playPrev}><SkipBack size={28} fill="currentColor" /></button>
                <button class="play-fab big" onclick={togglePlay}>
                  {#if displayPlaying}<Pause size={28} fill="currentColor" />{:else}<Play size={28} fill="currentColor" />{/if}
                </button>
                <button class="ctrl-btn white" onclick={playNext}><SkipForward size={28} fill="currentColor" /></button>
                <button class="ctrl-btn" class:active={repeat !== "off"} onclick={() => { repeat = repeat === "off" ? "all" : repeat === "all" ? "one" : "off"; saveSession(); }}>
                  {#if repeat === "one"}<Repeat1 size={21} />{:else}<Repeat size={21} />{/if}
                </button>
              </div>
            </div>
          {/if}
        </div>
      {/if}

      {#if !isMobile || npTab === "lyrics"}
        <div class="np-side-col">
          {#if lyricsLoading}
            <div class="empty-msg">Şarkı sözleri aranıyor...</div>
          {:else if parsedSyncedLyrics.length > 0}
            <div class="synced-list large">
              {#each parsedSyncedLyrics as line, idx}
                <button
                  data-lyric-idx={idx}
                  class="lyric-line"
                  class:active={idx === activeLyricIdx}
                  class:past={idx < activeLyricIdx}
                  onclick={() => seekTo(line.time)}
                >
                  {line.text}
                </button>
              {/each}
            </div>
          {:else if lyrics?.plain}
            <pre class="lyrics-plain">{lyrics.plain}</pre>
          {:else}
            <div class="empty-msg">Bu şarkı için söz bulunamadı.</div>
          {/if}
        </div>
      {/if}

      {#if isMobile && npTab === "queue"}
        <div class="np-side-col">
          {#each queue as track, i}
            <div class="rp-track" class:active={i === queueIndex}>
              <button class="rp-track-btn" onclick={() => playTrack(track, queue, i, true, 0, true, true)}>
                <img src={track.thumbnail} alt="" class="rp-art" />
                <div class="rp-meta">
                  <div class="truncate rp-title">{track.title}</div>
                  <div class="truncate rp-artist">{track.artist}</div>
                </div>
              </button>
              <button class="rp-mini" onclick={() => removeFromQueue(i)}><X size={15} /></button>
            </div>
          {/each}
        </div>
      {/if}
    </div>

    {#if isMobile}
      <div class="np-mob-footer">
        <button class:active={connectedPeers.length > 0} onclick={openConnectModal}>
          <Laptop size={18} /><span>Cihazlar</span>
        </button>
        <button class:active={Boolean(sleepEndAt || sleepAfterTrack)} onclick={() => (showSleepModal = true)}>
          <Moon size={18} /><span>{sleepRemainingLabel || "Uyku"}</span>
        </button>
        <button class:active={npTab === "lyrics"} onclick={() => { npTab = npTab === "lyrics" ? "cover" : "lyrics"; if (npTab === "lyrics" && displayTrack) loadLyrics(displayTrack); }}>
          <Mic2 size={18} /><span>Sözler</span>
        </button>
        <button class:active={npTab === "queue"} onclick={() => (npTab = npTab === "queue" ? "cover" : "queue")}>
          <ListMusic size={18} /><span>Sıra</span>
        </button>
        <button class:active={downloadedSet.has(displayTrack.id)} onclick={() => handleDownloadTrack(displayTrack!)}>
          {#if downloadedSet.has(displayTrack.id)}<Check size={18} /><span>İndirildi</span>{:else}<Download size={18} /><span>İndir</span>{/if}
        </button>
      </div>
    {/if}
  </div>
{/if}

<!-- ==================== CONTEXT MENU (Desktop) / NATIVE BOTTOM SHEET (Mobile) ==================== -->
{#if ctxMenu}
  {#if isMobile}
    <div class="sheet-backdrop" onclick={() => (ctxMenu = null)}>
      <div class="bottom-sheet" onclick={(e) => e.stopPropagation()}>
        <div class="sheet-handle"></div>
        <div class="sheet-head">
          <img src={ctxMenu.track.thumbnail} alt="" class="sheet-art" />
          <div class="sheet-meta">
            <div class="truncate sheet-title">{ctxMenu.track.title}</div>
            <div class="truncate sheet-sub">{ctxMenu.track.artist}</div>
          </div>
        </div>
        <div class="sheet-actions">
          <button onclick={() => { playTrack(ctxMenu!.track); ctxMenu = null; }}><Play size={18} /> Hemen Çal</button>
          <button onclick={() => { addToQueue(ctxMenu!.track, true); ctxMenu = null; }}><SkipForward size={18} /> Sonraki Çal</button>
          <button onclick={() => { addToQueue(ctxMenu!.track, false); ctxMenu = null; }}><ListMusic size={18} /> Sıraya Ekle</button>
          <button onclick={() => { toggleLikeTrack(ctxMenu!.track); ctxMenu = null; }}>
            <Heart size={18} fill={likedSet.has(ctxMenu.track.id) ? "currentColor" : "none"} />
            {likedSet.has(ctxMenu.track.id) ? "Beğeniyi Kaldır" : "Beğenilenlere Ekle"}
          </button>
          <button onclick={() => { handleDownloadTrack(ctxMenu!.track); ctxMenu = null; }}>
            {#if downloadedSet.has(ctxMenu.track.id)}<Check size={18} /> İndirildi{:else}<Download size={18} /> Çevrimdışı İndir{/if}
          </button>
          <button onclick={() => { openArtistFromTrack(ctxMenu!.track); ctxMenu = null; }}><User size={18} /> Sanatçıya Git</button>
          {#if ctxMenu.playlistId}
            <button
              class="danger"
              onclick={async () => {
                await api.removeTrackFromPlaylist(ctxMenu!.playlistId!, ctxMenu!.track.id);
                activePlaylistTracks = await api.getPlaylistTracks(ctxMenu!.playlistId!);
                playlists = await api.getPlaylists();
                showToast("Listeden çıkarıldı");
                ctxMenu = null;
              }}
            >
              <Trash2 size={18} /> Listeden Çıkar
            </button>
          {/if}
          {#if playlists.length > 0}
            <div class="sheet-sep"></div>
            <div class="sheet-sec-lbl">Çalma Listesine Ekle</div>
            {#each playlists.slice(0, 6) as pl}
              <button
                onclick={async () => {
                  await api.addTracksToPlaylist(pl.id, [ctxMenu!.track]);
                  playlists = await api.getPlaylists();
                  showToast(`"${pl.name}" listesine eklendi`);
                  ctxMenu = null;
                }}
              >
                <Plus size={17} /> {pl.name}
              </button>
            {/each}
          {/if}
        </div>
      </div>
    </div>
  {:else}
    <div class="ctx-menu" style="left:{ctxMenu.x}px;top:{ctxMenu.y}px" onclick={(e) => e.stopPropagation()}>
      <button onclick={() => { playTrack(ctxMenu!.track); ctxMenu = null; }}>Hemen Çal</button>
      <button onclick={() => { addToQueue(ctxMenu!.track, true); ctxMenu = null; }}>Sonraki Çal</button>
      <button onclick={() => { addToQueue(ctxMenu!.track, false); ctxMenu = null; }}>Sıraya Ekle</button>
      <button onclick={() => { openArtistFromTrack(ctxMenu!.track); ctxMenu = null; }}>Sanatçıya Git</button>
      <button onclick={() => { handleDownloadTrack(ctxMenu!.track); ctxMenu = null; }}>
        {downloadedSet.has(ctxMenu.track.id) ? "İndirildi" : "Çevrimdışı İndir"}
      </button>
      <button onclick={() => { toggleLikeTrack(ctxMenu!.track); ctxMenu = null; }}>
        {likedSet.has(ctxMenu.track.id) ? "Beğeniyi Kaldır" : "Beğenilenlere Ekle"}
      </button>
      {#if ctxMenu.playlistId}
        <button
          class="danger"
          onclick={async () => {
            await api.removeTrackFromPlaylist(ctxMenu!.playlistId!, ctxMenu!.track.id);
            activePlaylistTracks = await api.getPlaylistTracks(ctxMenu!.playlistId!);
            playlists = await api.getPlaylists();
            showToast("Listeden çıkarıldı");
            ctxMenu = null;
          }}
        >
          Listeden Çıkar
        </button>
      {/if}
      {#if playlists.length > 0}
        <div class="ctx-sep"></div>
        {#each playlists.slice(0, 6) as pl}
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
{/if}

<!-- ==================== SLEEP TIMER MODAL ==================== -->
{#if showSleepModal}
  <div class="modal-backdrop" onclick={() => (showSleepModal = false)}>
    <div class="modal sm" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Uyku Zamanlayıcısı</h3>
        <button class="icon-circle sm" onclick={() => (showSleepModal = false)}><X size={16} /></button>
      </div>
      <div class="sleep-opts">
        <button onclick={() => setSleepMinutes(15)}>15 dakika</button>
        <button onclick={() => setSleepMinutes(30)}>30 dakika</button>
        <button onclick={() => setSleepMinutes(45)}>45 dakika</button>
        <button onclick={() => setSleepMinutes(60)}>1 saat</button>
        <button onclick={setSleepEndOfTrack}>Bu şarkı bitince</button>
        {#if sleepEndAt || sleepAfterTrack}
          <button class="danger" onclick={clearSleepTimer}>Zamanlayıcıyı Kapat</button>
        {/if}
      </div>
    </div>
  </div>
{/if}

<!-- ==================== RENAME PLAYLIST MODAL ==================== -->
{#if showRenameModal}
  <div class="modal-backdrop" onclick={() => (showRenameModal = false)}>
    <div class="modal sm" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Liste Adını Değiştir</h3>
        <button class="icon-circle sm" onclick={() => (showRenameModal = false)}><X size={16} /></button>
      </div>
      <div class="m-row">
        <input class="text-input" type="text" bind:value={renameValue} onkeydown={(e) => e.key === "Enter" && handleRenamePlaylist()} />
        <button class="btn-primary sm" onclick={handleRenamePlaylist}>Kaydet</button>
      </div>
    </div>
  </div>
{/if}

<!-- ==================== IMPORT / PROFILE / CREATE PLAYLIST MODAL ==================== -->
{#if showImportModal}
  <div class="modal-backdrop" onclick={() => !importLoading && (showImportModal = false)}>
    <div class="modal" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Çalma Listesi</h3>
        <button class="icon-circle sm" onclick={() => !importLoading && (showImportModal = false)}><X size={16} /></button>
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
              class="text-input"
              type="text"
              placeholder="https://open.spotify.com/playlist/... veya youtube.com/playlist?list=..."
              bind:value={importUrl}
              disabled={importLoading}
              onkeydown={(e) => e.key === "Enter" && handleImportPlaylist()}
            />
            <button class="btn-primary sm" disabled={importLoading || !importUrl.trim()} onclick={handleImportPlaylist}>
              {importLoading ? "Aktarılıyor..." : "İçe Aktar"}
            </button>
          </div>
          {#if importProgress}
            <div class="import-prog">
              <div class="ip-text">{importProgress.stage}</div>
              {#if importProgress.total > 0}
                <div class="ip-track"><div class="ip-fill" style="width: {Math.min(100, (importProgress.current / importProgress.total) * 100)}%"></div></div>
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
              class="text-input"
              type="text"
              placeholder="youtube.com/@kullanici veya open.spotify.com/user/..."
              bind:value={profileUrl}
              disabled={profileLoading || importLoading}
              onkeydown={(e) => e.key === "Enter" && handlePreviewProfile()}
            />
            <button class="btn-primary sm" disabled={profileLoading || importLoading || !profileUrl.trim()} onclick={handlePreviewProfile}>
              {profileLoading ? "Aranıyor..." : "Listeleri Bul"}
            </button>
          </div>
          <div class="m-hint">Yalnızca herkese açık çalma listeleri listelenir.</div>
          {#if importError}<div class="err">{importError}</div>{/if}

          {#if profilePreview}
            <div class="pp-box">
              <div class="pp-head"><strong>{profilePreview.profileName}</strong><span>{profilePreview.playlists.length} liste</span></div>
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
                    {#if pl.thumbnail}<img src={pl.thumbnail} alt="" class="pp-thumb" />{:else}<div class="pp-thumb placeholder"><Music size={14} /></div>{/if}
                    <div class="pp-meta">
                      <div class="truncate pp-title">{pl.title}</div>
                      {#if pl.subtitle}<div class="truncate pp-sub">{pl.subtitle}</div>{/if}
                    </div>
                  </label>
                {/each}
              </div>
              {#if importProgress}<div class="import-prog"><div class="ip-text">{importProgress.stage}</div></div>{/if}
              <button class="btn-primary full" disabled={importLoading || selectedProfileIds.size === 0} onclick={handleImportSelectedProfilePlaylists}>
                {importLoading ? "Aktarılıyor..." : `Seçilenleri İçe Aktar (${selectedProfileIds.size})`}
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <div class="modal-sec">
          <div class="m-label">Yeni çalma listesi adı</div>
          <div class="m-row">
            <input class="text-input" type="text" placeholder="Liste adı..." bind:value={newPlaylistName} onkeydown={(e) => e.key === "Enter" && handleCreatePlaylist()} />
            <button class="btn-primary sm" disabled={!newPlaylistName.trim()} onclick={handleCreatePlaylist}>Oluştur</button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<!-- ==================== CHESTER CONNECT MODAL ==================== -->
{#if showConnectModal}
  <div class="modal-backdrop" onclick={() => (showConnectModal = false)}>
    <div class="modal connect-modal" onclick={(e) => e.stopPropagation()}>
      <div class="modal-head">
        <h3>Cihazlar</h3>
        <div class="mh-acts">
          <button class="icon-circle sm" onclick={refreshConnectStatus} title="Yenile"><RefreshCw size={15} /></button>
          <button class="icon-circle sm" onclick={() => (showConnectModal = false)}><X size={16} /></button>
        </div>
      </div>

      <div class="conn-card" class:active-dev={isPlaying}>
        <div class="conn-top">
          <div class="conn-ico">{#if isMobile}<Smartphone size={18} />{:else}<Laptop size={18} />{/if}</div>
          <div class="conn-meta">
            <div class="conn-name">{connectStatus?.selfName || "Bu Cihaz"}</div>
            <div class="truncate conn-sub">{isPlaying && currentTrack ? `Çalıyor • ${currentTrack.title}` : "Bu cihaz"}</div>
          </div>
          {#if isPlaying}<button class="btn-stop" onclick={stopLocalPlayback}>Durdur</button>{/if}
        </div>
      </div>

      <div class="conn-sec-lbl">Diğer Cihazlar</div>

      {#if connectedPeers.length === 0}
        <div class="conn-empty">
          <p>Aynı Wi-Fi ağındaki diğer Chester Music cihazları burada otomatik görünür.</p>
          <p class="sub">Beğenilerin, listelerin ve çalan müziğin otomatik eşitlenir.</p>
        </div>
      {:else}
        <div class="conn-list">
          {#each connectedPeers as peer}
            <div class="conn-card" class:active-dev={peer.isPlaying}>
              <div class="conn-top">
                <div class="conn-ico">
                  {#if peer.platform === "android" || peer.platform === "ios"}<Smartphone size={18} />{:else}<Laptop size={18} />{/if}
                </div>
                <div class="conn-meta">
                  <div class="conn-name"><span class="live-dot"></span> {peer.name}</div>
                  <div class="truncate conn-sub">{peer.isPlaying && peer.currentTrack ? `Çalıyor • ${peer.currentTrack.title}` : "Bağlı"}</div>
                </div>
              </div>
              <div class="conn-vol">
                <Volume2 size={14} />
                <input
                  type="range"
                  class="cm-range always-thumb"
                  style="flex:1; --pct: {Math.round(peer.volume * 100)}%"
                  min="0"
                  max="1"
                  step="0.02"
                  value={peer.volume}
                  oninput={(e) => api.sendPeerCommand(peer.id, { type: "volume", value: parseFloat((e.target as HTMLInputElement).value) }).catch(() => {})}
                />
              </div>
              <div class="conn-acts">
                {#if peer.isPlaying && peer.currentTrack}
                  <button class="btn-primary sm" onclick={() => pullPlaybackHere(peer)}>Bu Cihazda Çal</button>
                  <button class="btn-stop" onclick={() => stopRemoteDevice(peer)}>Durdur</button>
                {:else if currentTrack}
                  <button class="btn-primary sm" onclick={() => handoffToPeer(peer)}>Burada Çal</button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}

      <div class="conn-foot">
        <button class="conn-help" onclick={() => (showManualConnect = !showManualConnect)}>
          {showManualConnect ? "Gizle" : "Cihaz görünmüyor mu?"}
        </button>
        {#if showManualConnect}
          <div class="conn-manual">
            <div class="m-row">
              <input class="text-input" type="text" placeholder="Diğer cihazın adresi (ör. 192.168.1.15)" bind:value={manualAddress} onkeydown={(e) => e.key === "Enter" && handleManualConnect()} />
              <button class="btn-ghost sm" disabled={connectingManual || !manualAddress.trim()} onclick={handleManualConnect}>Bağlan</button>
            </div>
            {#if !isMobile && connectStatus?.qrSvg}
              <div class="qr-wrap">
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
  /* ==================== TRUE-BLACK FLOATING PANEL SHELL ==================== */
  .shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background: var(--bg);
    padding: 0 8px;
    gap: 8px;
  }
  .shell.mobile-app {
    padding: 0;
    gap: 0;
  }

  .panel {
    background: var(--panel);
    border-radius: 12px;
    overflow: hidden;
  }

  /* ==================== DESKTOP TOPBAR ==================== */
  .topbar {
    height: 54px;
    display: grid;
    grid-template-columns: 1fr minmax(300px, 520px) 1fr;
    align-items: center;
    padding: 4px 4px 0;
    gap: 12px;
    flex-shrink: 0;
  }
  .topbar-left { display: flex; align-items: center; gap: 10px; }
  .brand-logo { width: 28px; height: 28px; object-fit: contain; flex-shrink: 0; }
  .nav-arrows { display: flex; align-items: center; gap: 6px; }

  .topbar-center { display: flex; align-items: center; gap: 8px; width: 100%; }
  .home-pill {
    width: 40px; height: 40px; border-radius: 50%; flex-shrink: 0;
    background: var(--surface-2); color: var(--text-muted);
    display: flex; align-items: center; justify-content: center;
    transition: background 0.14s, color 0.14s, transform 0.14s;
  }
  .home-pill:hover { background: var(--surface-hover); color: var(--text); transform: scale(1.04); }
  .home-pill.active { color: var(--text); background: rgba(255, 255, 255, 0.12); }

  .search-container { flex: 1; position: relative; min-width: 0; }
  .search-pill {
    height: 40px; border-radius: 99px; background: var(--surface-2);
    padding: 0 14px; display: flex; align-items: center; gap: 10px;
    color: var(--text-muted); border: 1px solid transparent;
    transition: background 0.14s, border-color 0.14s;
  }
  .search-pill:hover { background: rgba(255, 255, 255, 0.09); }
  .search-pill:focus-within { border-color: rgba(255, 255, 255, 0.25); color: var(--text); }
  .search-pill input { flex: 1; background: transparent; border: none; outline: none; font-size: 13.5px; color: var(--text); min-width: 0; }
  .clear-x { color: var(--text-muted); display: flex; padding: 2px; }
  .clear-x:hover { color: var(--text); }

  .sugg-dropdown {
    position: absolute; left: 0; right: 0; top: 46px; z-index: 900;
    background: #181b23; border: 1px solid var(--border-strong); border-radius: 12px;
    padding: 6px; box-shadow: 0 18px 44px rgba(0, 0, 0, 0.65);
    display: flex; flex-direction: column; gap: 2px;
  }
  .sugg-dropdown.mob { top: 52px; }
  .sugg-item {
    display: flex; align-items: center; gap: 10px; padding: 9px 12px;
    border-radius: 8px; text-align: left; font-size: 13.5px; color: var(--text);
  }
  .sugg-item:hover { background: var(--surface-hover); }

  .topbar-right { display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
  .icon-circle {
    position: relative; width: 34px; height: 34px; border-radius: 50%;
    display: flex; align-items: center; justify-content: center;
    background: rgba(255, 255, 255, 0.06); color: var(--text-muted);
    transition: background 0.14s, color 0.14s; flex-shrink: 0;
  }
  .icon-circle.sm { width: 30px; height: 30px; background: transparent; }
  .icon-circle:disabled { opacity: 0.3; cursor: default; }
  .icon-circle:not(:disabled):hover, .icon-circle.active { background: rgba(255, 255, 255, 0.13); color: var(--text); }
  .icon-circle.online { color: var(--accent); background: var(--accent-dim); }
  .icon-circle .live-dot { position: absolute; top: 5px; right: 5px; width: 6px; height: 6px; }

  .top-avatar-btn {
    width: 34px; height: 34px; border-radius: 50%; overflow: hidden; flex-shrink: 0;
    background: linear-gradient(135deg, var(--accent), #4a3a10); color: #08090b;
    font-weight: 800; font-size: 13px; display: flex; align-items: center; justify-content: center;
    border: 2px solid transparent; transition: transform 0.14s, border-color 0.14s;
  }
  .top-avatar-btn:hover { transform: scale(1.06); }
  .top-avatar-btn.active { border-color: var(--text); }
  .top-avatar-img { width: 100%; height: 100%; object-fit: cover; }

  .update-pill {
    display: inline-flex; align-items: center; gap: 5px; background: var(--accent);
    color: #08090b; padding: 5px 12px; border-radius: 99px; font-size: 12px; font-weight: 700;
  }

  .win-controls { display: flex; align-items: center; gap: 2px; margin-left: 6px; padding-left: 8px; border-left: 1px solid var(--border); }
  .win-btn { width: 32px; height: 30px; border-radius: 6px; display: flex; align-items: center; justify-content: center; color: var(--text-muted); }
  .win-btn:hover { background: var(--surface-hover); color: var(--text); }
  .win-btn.close:hover { background: #dc2626; color: #fff; }

  /* ==================== WORKSPACE ==================== */
  .workspace { flex: 1; display: flex; gap: 8px; min-height: 0; }
  .mobile-app .workspace { gap: 0; }

  /* LEFT FLOATING SIDEBAR (Kitaplığın) */
  .sidebar {
    width: 268px; flex-shrink: 0; display: flex; flex-direction: column;
    padding: 12px 10px; gap: 10px; transition: width 0.16s ease;
  }
  .sidebar.collapsed { width: 72px; align-items: center; padding: 12px 8px; }
  .sb-top { display: flex; align-items: center; justify-content: space-between; padding: 2px 6px; width: 100%; }
  .sidebar.collapsed .sb-top { justify-content: center; }
  .sb-lib-toggle { display: flex; align-items: center; gap: 10px; color: var(--text-muted); font-weight: 700; font-size: 14px; }
  .sb-lib-toggle:hover { color: var(--text); }
  .sb-top-acts { display: flex; align-items: center; gap: 4px; }
  .sb-mini-pill {
    display: inline-flex; align-items: center; gap: 5px; padding: 5px 10px; border-radius: 99px;
    background: rgba(255, 255, 255, 0.07); color: var(--text); font-size: 12px; font-weight: 600;
  }
  .sb-mini-pill:hover { background: rgba(255, 255, 255, 0.14); }
  .sb-filters { display: flex; gap: 6px; padding: 0 4px; }

  .sb-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; width: 100%; }
  .lib-item {
    display: flex; align-items: center; gap: 11px; padding: 7px 8px;
    border-radius: 8px; text-align: left; width: 100%; transition: background 0.12s;
  }
  .sidebar.collapsed .lib-item { justify-content: center; padding: 7px 0; }
  .lib-item:hover { background: rgba(255, 255, 255, 0.05); }
  .lib-item.active { background: rgba(255, 255, 255, 0.1); }
  .lib-thumb { width: 44px; height: 44px; border-radius: 6px; object-fit: cover; flex-shrink: 0; display: flex; align-items: center; justify-content: center; }
  .gold-grad { background: linear-gradient(135deg, var(--accent), #3d2e0b); color: #08090b; }
  .soft-grad { background: rgba(255, 255, 255, 0.07); color: var(--accent); }
  .lib-meta { min-width: 0; flex: 1; }
  .lib-name { font-size: 13.5px; font-weight: 600; }
  .lib-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  /* MAIN STAGE */
  .main-stage {
    flex: 1; min-width: 0; overflow-y: auto;
    background-color: var(--panel);
    background-image: linear-gradient(180deg, var(--page-tint, var(--accent-dim)) 0%, transparent 280px);
  }
  .mobile-app .main-stage {
    border-radius: 0;
    background-color: var(--bg);
    background-image: linear-gradient(180deg, var(--page-tint, var(--accent-dim)) 0%, transparent 230px);
    scrollbar-width: none;
  }
  .mobile-app .main-stage::-webkit-scrollbar { display: none; }
  .page { padding: 24px 28px 48px; max-width: 1400px; min-height: 100%; }

  .home-top { display: flex; flex-direction: column; gap: 14px; margin-bottom: 22px; }
  .greeting { font-size: 28px; font-weight: 800; letter-spacing: -0.025em; }
  .page-h1 { font-size: 26px; font-weight: 800; letter-spacing: -0.02em; }
  .eyebrow { font-size: 11px; font-weight: 700; letter-spacing: 0.09em; color: var(--accent); text-transform: uppercase; }

  .chip-strip { display: flex; gap: 8px; overflow-x: auto; padding-bottom: 2px; }
  .chip {
    padding: 7px 14px; border-radius: 99px; font-size: 12.5px; font-weight: 500;
    background: rgba(255, 255, 255, 0.08); color: var(--text); white-space: nowrap; flex-shrink: 0;
    transition: background 0.12s, color 0.12s;
  }
  .chip.sm { padding: 5px 11px; font-size: 12px; }
  .chip:hover { background: rgba(255, 255, 255, 0.15); }
  .chip.active { background: var(--text); color: #08090b; font-weight: 700; }

  /* QUICK RESUME PILLS */
  .quick-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(245px, 1fr)); gap: 10px; margin-bottom: 28px; }
  .quick-pill {
    display: flex; align-items: center; gap: 12px; padding-right: 12px;
    border-radius: 8px; overflow: hidden; background: rgba(255, 255, 255, 0.07);
    cursor: pointer; transition: background 0.14s;
  }
  .quick-pill:hover { background: rgba(255, 255, 255, 0.14); }
  .quick-img { width: 52px; height: 52px; object-fit: cover; flex-shrink: 0; }
  .quick-meta { flex: 1; min-width: 0; }
  .quick-title { font-weight: 700; font-size: 13.5px; }
  .quick-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .quick-play {
    width: 34px; height: 34px; border-radius: 50%; background: var(--accent); color: #08090b;
    display: flex; align-items: center; justify-content: center; opacity: 0; transition: opacity 0.14s;
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.45);
  }
  .quick-pill:hover .quick-play { opacity: 1; }

  /* BORDERLESS EDITORIAL SHELVES & CARDS */
  .shelf { margin-bottom: 32px; }
  .shelf h2, .sub-h2 { font-size: 20px; font-weight: 800; letter-spacing: -0.02em; margin-bottom: 14px; }
  .sub-h2 { font-size: 17px; }
  .shelf-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 14px; gap: 10px; }
  .shelf-head h2 { margin-bottom: 0; }
  .see-all { font-size: 12.5px; font-weight: 700; color: var(--text-muted); }
  .see-all:hover { color: var(--text); text-decoration: underline; }

  .card-shelf { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 14px; }
  .music-card {
    padding: 12px; border-radius: 10px; cursor: pointer;
    background: rgba(255, 255, 255, 0.025); transition: background 0.16s;
  }
  .music-card:hover { background: rgba(255, 255, 255, 0.085); }
  .artist-card { text-align: center; }
  .card-art-wrap { position: relative; margin-bottom: 11px; }
  .card-art {
    width: 100%; aspect-ratio: 1; border-radius: 8px; object-fit: cover; display: block;
    background: var(--surface-2); box-shadow: 0 8px 24px rgba(0, 0, 0, 0.42);
  }
  .card-art.placeholder { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); }
  .round-art { border-radius: 50% !important; }
  .card-badge {
    position: absolute; left: 8px; top: 8px; background: rgba(8, 9, 12, 0.82);
    color: var(--accent); font-size: 10.5px; font-weight: 800; padding: 2px 7px; border-radius: 6px;
  }
  .card-play {
    position: absolute; right: 8px; bottom: 8px; width: 42px; height: 42px; border-radius: 50%;
    background: var(--accent); color: #08090b; display: flex; align-items: center; justify-content: center;
    opacity: 0; transform: translateY(8px); transition: opacity 0.16s, transform 0.16s;
    box-shadow: 0 10px 22px rgba(0, 0, 0, 0.55);
  }
  .music-card:hover .card-play { opacity: 1; transform: translateY(0); }
  .card-title { font-weight: 600; font-size: 13.5px; margin-bottom: 3px; }
  .card-sub { font-size: 12px; color: var(--text-muted); }

  /* CLEAN HOVER-REVEAL TRACK ROWS */
  .track-list { display: flex; flex-direction: column; gap: 2px; }
  .track-row {
    display: grid; grid-template-columns: 32px 1fr minmax(120px, 220px) 136px;
    align-items: center; gap: 12px; padding: 7px 12px; border-radius: 8px;
    cursor: pointer; transition: background 0.1s;
  }
  .track-row:hover { background: rgba(255, 255, 255, 0.07); }
  .track-row.playing { background: rgba(255, 255, 255, 0.06); }
  .track-row.playing .row-title { color: var(--accent); }

  .row-idx-cell { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); font-size: 13px; }
  .idx-play { display: none; color: var(--text); }
  .track-row:hover .idx-num { display: none; }
  .track-row:hover .idx-play { display: inline-flex; }

  .track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .row-art-wrap { position: relative; flex-shrink: 0; }
  .row-art { width: 42px; height: 42px; border-radius: 6px; object-fit: cover; display: block; background: var(--surface-2); }
  .mob-art-eq {
    position: absolute; inset: 0; border-radius: 6px; background: rgba(0, 0, 0, 0.55);
    display: flex; align-items: center; justify-content: center;
  }
  .track-text { min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .row-title { font-weight: 500; font-size: 14px; max-width: 100%; }
  .row-artist { font-size: 12.5px; color: var(--text-muted); }
  .row-album { font-size: 12.5px; color: var(--text-muted); }

  .row-actions { display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
  .row-dur { font-size: 12.5px; color: var(--text-subtle); font-variant-numeric: tabular-nums; min-width: 36px; text-align: right; }
  .mini-act {
    color: var(--text-muted); display: flex; align-items: center; padding: 4px; border-radius: 6px;
    opacity: 0; transition: opacity 0.12s, color 0.12s;
  }
  .track-row:hover .mini-act, .mini-act.always-show { opacity: 1; }
  .mini-act:hover { color: var(--text); }
  .mini-act.liked, .mini-act.done { color: var(--accent); }

  .artist-link { color: var(--text-muted); text-align: left; max-width: 100%; display: inline-block; }
  .artist-link:hover { color: var(--text); text-decoration: underline; }
  .strong-artist { color: var(--text); font-weight: 700; }

  /* HERO HEADERS & BUTTONS */
  .hero { display: flex; align-items: flex-end; gap: 24px; margin-bottom: 26px; }
  .hero-art {
    width: 184px; height: 184px; border-radius: 10px; object-fit: cover; flex-shrink: 0;
    display: flex; align-items: center; justify-content: center;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.55);
  }
  .hero-info h1 { font-size: 38px; font-weight: 900; margin: 4px 0 8px; letter-spacing: -0.03em; line-height: 1.08; }
  .hero-info p { color: var(--text-muted); margin-bottom: 16px; font-size: 13.5px; }
  .hero-meta-row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .hero-btns { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }

  .btn-primary {
    display: inline-flex; align-items: center; justify-content: center; gap: 7px;
    background: var(--accent); color: #08090b; font-weight: 700; font-size: 13.5px;
    padding: 10px 24px; border-radius: 99px; transition: transform 0.12s, filter 0.12s; white-space: nowrap;
  }
  .btn-primary:hover:not(:disabled) { transform: scale(1.03); filter: brightness(1.06); }
  .btn-primary:disabled { opacity: 0.45; cursor: default; }
  .btn-primary.sm { padding: 8px 16px; font-size: 12.5px; }
  .btn-primary.full { width: 100%; }

  .btn-ghost {
    display: inline-flex; align-items: center; justify-content: center; gap: 6px;
    background: rgba(255, 255, 255, 0.09); color: var(--text); font-weight: 600; font-size: 13px;
    padding: 9px 16px; border-radius: 99px; transition: background 0.12s; white-space: nowrap;
  }
  .btn-ghost:hover:not(:disabled) { background: rgba(255, 255, 255, 0.16); }
  .btn-ghost.sm { padding: 7px 14px; font-size: 12.5px; }
  .btn-ghost.danger { color: #fca5a5; }
  .btn-ghost.danger:hover { background: rgba(248, 113, 113, 0.18); }

  .inline-filter {
    display: flex; align-items: center; gap: 8px; max-width: 300px; height: 36px;
    background: rgba(255, 255, 255, 0.06); border-radius: 99px; padding: 0 13px;
    margin-bottom: 16px; color: var(--text-muted);
  }
  .inline-filter input { flex: 1; background: transparent; border: none; outline: none; font-size: 13px; color: var(--text); min-width: 0; }

  .mood-hero {
    display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap;
    padding: 22px 24px; border-radius: 12px; margin-bottom: 24px;
    background: linear-gradient(120deg, color-mix(in srgb, var(--mood-tint) 28%, transparent), rgba(255, 255, 255, 0.03));
  }
  .mood-hero h2 { font-size: 28px; font-weight: 800; margin: 4px 0; }
  .mood-hero p { font-size: 13.5px; color: var(--text-muted); }

  /* SEARCH PAGE */
  .search-res-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; margin-bottom: 14px; }
  .search-split { display: grid; grid-template-columns: 340px 1fr; gap: 22px; margin-bottom: 28px; align-items: start; }
  .top-hit-card {
    position: relative; padding: 20px; border-radius: 12px; background: rgba(255, 255, 255, 0.045);
    cursor: pointer; transition: background 0.16s;
  }
  .top-hit-card:hover { background: rgba(255, 255, 255, 0.09); }
  .top-hit-img { width: 96px; height: 96px; border-radius: 8px; object-fit: cover; margin-bottom: 14px; box-shadow: 0 10px 26px rgba(0, 0, 0, 0.5); }
  .top-hit-card h3 { font-size: 24px; font-weight: 800; letter-spacing: -0.02em; margin-bottom: 4px; }
  .top-hit-card p { font-size: 13px; color: var(--text-muted); }
  .top-hit-fab {
    position: absolute; right: 18px; bottom: 18px; width: 46px; height: 46px; border-radius: 50%;
    background: var(--accent); color: #08090b; display: flex; align-items: center; justify-content: center;
    opacity: 0; transform: translateY(6px); transition: opacity 0.16s, transform 0.16s;
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.55);
  }
  .top-hit-card:hover .top-hit-fab { opacity: 1; transform: translateY(0); }

  .recent-wrap { display: flex; flex-wrap: wrap; gap: 8px; }
  .recent-pill { display: inline-flex; align-items: center; background: rgba(255, 255, 255, 0.07); border-radius: 99px; overflow: hidden; }
  .rp-q { padding: 7px 10px 7px 14px; font-size: 13px; }
  .rp-x { padding: 7px 10px 7px 4px; color: var(--text-muted); display: flex; }
  .rp-x:hover { color: var(--text); }

  .browse-featured { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 12px; }
  .browse-card {
    display: flex; align-items: center; gap: 14px; padding: 18px; border-radius: 12px; text-align: left;
    background: linear-gradient(125deg, color-mix(in srgb, var(--tile) 28%, rgba(255, 255, 255, 0.04)), rgba(255, 255, 255, 0.03));
    transition: transform 0.14s, filter 0.14s;
  }
  .browse-card:hover { transform: translateY(-2px); filter: brightness(1.08); }
  .bc-title { font-weight: 700; font-size: 15px; }
  .bc-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  .genre-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px; }
  .genre-tile {
    display: flex; align-items: stretch; border-radius: 10px; overflow: hidden; text-align: left;
    background: rgba(255, 255, 255, 0.045); transition: background 0.14s, transform 0.14s;
  }
  .genre-tile:hover { background: rgba(255, 255, 255, 0.09); transform: translateY(-1px); }
  .genre-accent { width: 5px; background: var(--tile); flex-shrink: 0; }
  .genre-body { padding: 12px 14px; min-width: 0; }
  .genre-name { font-weight: 700; font-size: 14px; }
  .genre-desc { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  /* RIGHT FLOATING PANEL */
  .right-panel { width: 312px; flex-shrink: 0; display: flex; flex-direction: column; }
  .rp-head { display: flex; align-items: center; justify-content: space-between; padding: 14px 16px; font-weight: 700; font-size: 14px; }
  .rp-acts { display: flex; align-items: center; gap: 6px; }
  .rp-clear { font-size: 12px; color: var(--text-muted); padding: 4px 8px; border-radius: 6px; }
  .rp-clear:hover { color: var(--text); background: var(--surface-hover); }
  .rp-list { flex: 1; overflow-y: auto; padding: 0 8px 12px; display: flex; flex-direction: column; gap: 2px; }
  .rp-track { display: flex; align-items: center; border-radius: 8px; padding-right: 4px; }
  .rp-track:hover { background: rgba(255, 255, 255, 0.06); }
  .rp-track.active { background: var(--accent-dim); }
  .rp-track-btn { flex: 1; display: flex; align-items: center; gap: 10px; padding: 7px 8px; text-align: left; min-width: 0; }
  .rp-art { width: 38px; height: 38px; border-radius: 6px; object-fit: cover; flex-shrink: 0; }
  .rp-meta { min-width: 0; }
  .rp-title { font-size: 13px; font-weight: 600; }
  .rp-artist { font-size: 11.5px; color: var(--text-muted); }
  .rp-ctrl { display: flex; align-items: center; gap: 2px; }
  .rp-mini { color: var(--text-subtle); padding: 4px; border-radius: 4px; font-size: 12px; }
  .rp-mini:hover { color: var(--text); }

  .lyrics-box { flex: 1; overflow-y: auto; padding: 12px 18px 28px; }
  .lyrics-plain { white-space: pre-wrap; font-family: inherit; font-size: 14.5px; line-height: 1.8; color: var(--text); }
  .synced-list { display: flex; flex-direction: column; gap: 12px; }
  .synced-list.large .lyric-line { font-size: 22px; }
  .lyric-line { text-align: left; font-size: 15.5px; line-height: 1.45; color: rgba(255, 255, 255, 0.35); transition: color 0.18s, transform 0.18s; }
  .lyric-line.past { color: rgba(255, 255, 255, 0.58); }
  .lyric-line.active { color: var(--text); font-weight: 800; transform: scale(1.02); transform-origin: left; }

  /* ==================== SEAMLESS BOTTOM PLAYER BAR ==================== */
  .player-bar {
    height: 82px; display: grid; grid-template-columns: 1fr 1.4fr 1fr;
    align-items: center; padding: 0 8px 6px; gap: 16px; flex-shrink: 0;
  }
  .pb-left { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .pb-art-btn { display: flex; border-radius: 6px; overflow: hidden; flex-shrink: 0; box-shadow: 0 6px 18px rgba(0, 0, 0, 0.5); }
  .pb-art { width: 54px; height: 54px; object-fit: cover; display: block; }
  .pb-info { min-width: 0; display: flex; flex-direction: column; align-items: flex-start; }
  .pb-title { font-weight: 600; font-size: 13.5px; max-width: 100%; }
  .pb-artist { font-size: 12px; }
  .pb-remote { font-size: 11.5px; color: var(--accent); font-weight: 600; }
  .pb-heart { color: var(--text-muted); padding: 4px; display: flex; }
  .pb-heart:hover, .pb-heart.liked { color: var(--accent); }
  .pb-empty { font-size: 13px; color: var(--text-subtle); padding-left: 4px; }

  .pb-center { display: flex; flex-direction: column; align-items: center; gap: 7px; }
  .pb-controls { display: flex; align-items: center; gap: 16px; }
  .ctrl-btn {
    position: relative; color: var(--text-muted); display: flex; align-items: center; gap: 4px;
    padding: 4px; transition: color 0.12s, transform 0.12s;
  }
  .ctrl-btn:hover { color: var(--text); }
  .ctrl-btn.active { color: var(--accent); }
  .ctrl-btn.white { color: var(--text); }
  .mini-dot { position: absolute; top: 1px; right: 0; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }
  .sleep-tag { font-size: 10.5px; font-weight: 700; color: var(--accent); }

  .play-fab {
    width: 36px; height: 36px; border-radius: 50%; background: var(--text); color: #08090b;
    display: flex; align-items: center; justify-content: center;
    transition: transform 0.12s;
  }
  .play-fab:hover { transform: scale(1.07); }
  .play-fab.big { width: 62px; height: 62px; box-shadow: 0 12px 30px rgba(0, 0, 0, 0.45); }

  .scrub-row { display: flex; align-items: center; gap: 10px; width: 100%; max-width: 540px; }
  .time { font-size: 11px; color: var(--text-subtle); font-variant-numeric: tabular-nums; min-width: 34px; text-align: center; }
  .seek-bar { flex: 1; }
  .vol-bar { width: 92px; }
  .pb-right { display: flex; align-items: center; justify-content: flex-end; gap: 11px; }

  /* ==================== FULL-SCREEN GRADIENT NOW PLAYING ==================== */
  .np-sheet {
    position: fixed; inset: 0 0 82px 0; z-index: 700;
    background-color: #090a0d;
    background-image: linear-gradient(180deg, var(--np-tint, var(--accent-dim)) 0%, rgba(9, 10, 13, 0) 58%);
    display: flex; flex-direction: column; padding: 20px 36px 24px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
  }
  .np-sheet.mobile-np {
    inset: 0;
    border-bottom: none;
  }
  .np-top { display: flex; align-items: center; justify-content: space-between; margin-bottom: 16px; }
  .np-heading { font-size: 11.5px; font-weight: 700; letter-spacing: 0.1em; color: rgba(255, 255, 255, 0.72); }
  .np-body { flex: 1; display: grid; grid-template-columns: 360px 1fr; gap: 56px; max-width: 1080px; width: 100%; margin: 0 auto; min-height: 0; align-items: center; }
  .np-art-col { display: flex; flex-direction: column; align-items: center; width: 100%; }
  .np-cover {
    width: 310px; height: 310px; border-radius: 16px; object-fit: cover;
    box-shadow: 0 26px 64px rgba(0, 0, 0, 0.65); margin-bottom: 22px;
    transition: transform 0.28s ease;
  }
  .np-cover.paused { transform: scale(0.94); }
  .np-meta-row { width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .np-titles { min-width: 0; flex: 1; text-align: left; }
  .np-titles h2 { font-size: 22px; font-weight: 800; letter-spacing: -0.02em; }
  .np-artist { font-size: 14.5px; margin-top: 3px; }
  .np-like-btn { color: var(--text-muted); padding: 6px; flex-shrink: 0; }
  .np-like-btn.liked { color: var(--accent); }
  .np-remote-tag { align-self: flex-start; display: inline-flex; align-items: center; gap: 6px; margin-top: 8px; font-size: 12px; font-weight: 600; color: var(--accent); }
  .np-side-col { height: 100%; overflow-y: auto; padding: 12px 4px; }

  /* ==================== PROFILE, STATS & SETTINGS ==================== */
  .profile-hero { display: flex; align-items: center; gap: 20px; margin-bottom: 24px; flex-wrap: wrap; }
  .profile-avatar-btn { position: relative; width: 104px; height: 104px; border-radius: 50%; overflow: hidden; flex-shrink: 0; box-shadow: 0 12px 30px rgba(0, 0, 0, 0.45); }
  .profile-avatar-img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .profile-avatar-img.placeholder { background: rgba(255, 255, 255, 0.08); color: var(--accent); display: flex; align-items: center; justify-content: center; }
  .avatar-edit-badge { position: absolute; inset: auto 0 0 0; padding: 4px 0; font-size: 11px; font-weight: 600; background: rgba(5, 6, 8, 0.78); text-align: center; }
  .profile-hero-info { min-width: 0; flex: 1; }
  .profile-name-input {
    display: block; width: 100%; max-width: 340px; margin: 4px 0 6px;
    font-size: 30px; font-weight: 800; letter-spacing: -0.025em;
    background: transparent; border: none; border-bottom: 1px solid transparent; outline: none;
  }
  .profile-name-input:focus { border-bottom-color: var(--accent); }
  .profile-hero-info p { font-size: 13px; color: var(--text-muted); }

  .stat-cards { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-bottom: 16px; }
  .stat-card { background: rgba(255, 255, 255, 0.045); border-radius: 12px; padding: 16px 18px; display: flex; flex-direction: column; gap: 4px; }
  .stat-lbl { font-size: 12px; color: var(--text-muted); }
  .stat-num { font-size: 24px; font-weight: 800; color: var(--accent); letter-spacing: -0.02em; }
  .peak-pill { display: inline-block; padding: 8px 14px; border-radius: 99px; margin-bottom: 24px; background: rgba(255, 255, 255, 0.05); font-size: 13px; color: var(--text-muted); }
  .peak-pill strong { color: var(--text); }

  .stat-list { display: flex; flex-direction: column; gap: 6px; }
  .stat-row {
    display: flex; align-items: center; gap: 12px; width: 100%; padding: 9px 12px;
    border-radius: 10px; background: rgba(255, 255, 255, 0.035); text-align: left;
  }
  .stat-row:hover { background: rgba(255, 255, 255, 0.08); }
  .stat-rank { font-size: 13px; font-weight: 700; color: var(--accent); min-width: 28px; }
  .stat-thumb { width: 42px; height: 42px; border-radius: 8px; object-fit: cover; flex-shrink: 0; background: var(--surface-2); }
  .stat-thumb.placeholder { display: flex; align-items: center; justify-content: center; color: var(--text-subtle); }
  .stat-meta { min-width: 0; flex: 1; }
  .stat-title { font-size: 14px; font-weight: 600; }
  .stat-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  .settings-page { max-width: 740px; }
  .setting-card { background: rgba(255, 255, 255, 0.035); border-radius: 12px; padding: 18px 20px; margin-bottom: 14px; }
  .setting-card h3 { font-size: 13.5px; font-weight: 700; color: var(--accent); margin-bottom: 14px; }
  .setting-row { display: flex; align-items: center; justify-content: space-between; padding: 10px 0; border-top: 1px solid var(--border); gap: 12px; flex-wrap: wrap; }
  .setting-row:first-of-type { border-top: none; padding-top: 0; }
  .s-label { font-weight: 600; font-size: 13.5px; }
  .s-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .preset-row { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; }
  .preset-chip { display: flex; align-items: center; gap: 8px; padding: 7px 13px; border-radius: 99px; background: rgba(255, 255, 255, 0.06); font-size: 12.5px; border: 1px solid transparent; }
  .preset-chip.selected { border-color: var(--accent); color: var(--accent); }
  .swatch { width: 15px; height: 15px; border-radius: 50%; border: 2px solid; display: flex; align-items: center; justify-content: center; }
  .swatch-dot { width: 5px; height: 5px; border-radius: 50%; }
  .color-inputs { display: flex; gap: 18px; }
  .color-inputs label { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--text-muted); }
  .seg-group { display: flex; background: rgba(255, 255, 255, 0.06); padding: 3px; border-radius: 8px; gap: 2px; }
  .seg-btn { padding: 6px 12px; border-radius: 6px; font-size: 12.5px; color: var(--text-muted); }
  .seg-btn.active { background: var(--accent); color: #08090b; font-weight: 700; }
  .toggle { width: 18px; height: 18px; accent-color: var(--accent); cursor: pointer; }
  .eq-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  .eq-head h3 { margin-bottom: 0; }
  .eq-sliders { display: grid; grid-template-columns: repeat(5, 1fr); gap: 10px; margin-top: 10px; }
  .eq-col { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .eq-col input { width: 100%; accent-color: var(--accent); }
  .eq-db { font-size: 11.5px; color: var(--accent); font-weight: 600; }
  .eq-freq { font-size: 11.5px; color: var(--text-muted); }
  .upd-btns { display: flex; gap: 8px; flex-wrap: wrap; }

  /* ==================== MODALS, MENUS & SHEETS ==================== */
  .text-input {
    flex: 1; background: rgba(255, 255, 255, 0.07); border: 1px solid var(--border);
    border-radius: 10px; padding: 9px 12px; outline: none; font-size: 13.5px; min-width: 0;
  }
  .text-input:focus { border-color: var(--accent); }
  .text-input.sm { flex: none; width: 185px; padding: 7px 11px; font-size: 13px; }

  .ctx-menu {
    position: fixed; z-index: 999; background: #191c24; border: 1px solid var(--border-strong);
    border-radius: 10px; padding: 6px; min-width: 210px; box-shadow: 0 16px 40px rgba(0, 0, 0, 0.7);
    display: flex; flex-direction: column;
  }
  .ctx-menu button { text-align: left; padding: 9px 11px; border-radius: 6px; font-size: 13px; }
  .ctx-menu button:hover { background: var(--surface-hover); color: var(--accent); }
  .ctx-menu button.danger { color: #fca5a5; }
  .ctx-sep { height: 1px; background: var(--border); margin: 4px 0; }

  .sheet-backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.65); z-index: 1000; display: flex; align-items: flex-end; }
  .bottom-sheet {
    width: 100%; max-height: 78vh; overflow-y: auto; background: #15171e;
    border-radius: 22px 22px 0 0; padding: 10px 18px calc(22px + env(safe-area-inset-bottom, 0px));
  }
  .sheet-handle { width: 38px; height: 4px; border-radius: 99px; background: rgba(255, 255, 255, 0.22); margin: 0 auto 14px; }
  .sheet-head { display: flex; align-items: center; gap: 12px; padding-bottom: 14px; border-bottom: 1px solid var(--border); margin-bottom: 8px; }
  .sheet-art { width: 48px; height: 48px; border-radius: 8px; object-fit: cover; flex-shrink: 0; }
  .sheet-meta { min-width: 0; }
  .sheet-title { font-size: 15px; font-weight: 700; }
  .sheet-sub { font-size: 12.5px; color: var(--text-muted); margin-top: 2px; }
  .sheet-actions { display: flex; flex-direction: column; gap: 2px; }
  .sheet-actions button {
    display: flex; align-items: center; gap: 14px; width: 100%; padding: 13px 8px;
    border-radius: 10px; font-size: 14.5px; font-weight: 500; text-align: left;
  }
  .sheet-actions button:active { background: var(--surface-hover); }
  .sheet-actions button.danger { color: #fca5a5; }
  .sheet-sep { height: 1px; background: var(--border); margin: 6px 0; }
  .sheet-sec-lbl { font-size: 11.5px; font-weight: 700; color: var(--text-subtle); padding: 6px 8px 2px; text-transform: uppercase; letter-spacing: 0.06em; }

  .modal-backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.68); display: flex; align-items: center; justify-content: center; z-index: 1000; padding: 16px; }
  .modal { width: 490px; max-width: 100%; background: #14171e; border: 1px solid var(--border-strong); border-radius: 16px; padding: 20px; }
  .modal.sm { width: 360px; }
  .connect-modal { width: 430px; }
  .modal-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 16px; }
  .modal-head h3 { font-size: 16px; font-weight: 800; }
  .mh-acts { display: flex; gap: 4px; }
  .modal-tabs { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; background: rgba(255, 255, 255, 0.06); padding: 4px; border-radius: 10px; margin-bottom: 16px; }
  .modal-tabs button { padding: 8px; border-radius: 7px; font-size: 12.5px; font-weight: 600; color: var(--text-muted); }
  .modal-tabs button.active { background: var(--accent); color: #08090b; }
  .modal-sec { display: flex; flex-direction: column; gap: 8px; }
  .m-label { font-size: 12.5px; color: var(--text-muted); }
  .m-row { display: flex; gap: 8px; }
  .m-hint { font-size: 12px; color: var(--text-subtle); }
  .err { color: #f87171; font-size: 12.5px; }

  .import-prog { padding: 10px 12px; border-radius: 10px; background: rgba(255, 255, 255, 0.05); }
  .ip-text { font-size: 12.5px; color: var(--text-muted); margin-bottom: 6px; }
  .ip-track { height: 5px; border-radius: 99px; background: rgba(255, 255, 255, 0.1); overflow: hidden; }
  .ip-fill { height: 100%; border-radius: 99px; background: var(--accent); transition: width 0.2s; }

  .pp-box { margin-top: 6px; padding: 12px; border-radius: 12px; background: rgba(255, 255, 255, 0.04); display: flex; flex-direction: column; gap: 10px; }
  .pp-head { display: flex; justify-content: space-between; font-size: 13px; }
  .pp-head span { color: var(--text-muted); font-size: 12px; }
  .pp-list { max-height: 200px; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }
  .pp-item { display: flex; align-items: center; gap: 10px; padding: 6px 8px; border-radius: 8px; background: rgba(255, 255, 255, 0.03); cursor: pointer; }
  .pp-item input { accent-color: var(--accent); width: 15px; height: 15px; }
  .pp-thumb { width: 36px; height: 36px; border-radius: 6px; object-fit: cover; flex-shrink: 0; }
  .pp-thumb.placeholder { display: flex; align-items: center; justify-content: center; background: var(--surface-2); color: var(--text-subtle); }
  .pp-meta { min-width: 0; flex: 1; }
  .pp-title { font-size: 13px; font-weight: 600; }
  .pp-sub { font-size: 11.5px; color: var(--text-muted); }

  .sleep-opts { display: flex; flex-direction: column; gap: 4px; }
  .sleep-opts button { text-align: left; padding: 11px 12px; border-radius: 10px; font-size: 14px; font-weight: 500; }
  .sleep-opts button:hover { background: var(--surface-hover); color: var(--accent); }
  .sleep-opts button.danger { color: #fca5a5; }

  .live-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--accent); display: inline-block; flex-shrink: 0; }
  .conn-sec-lbl { font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.08em; color: var(--text-subtle); margin: 14px 0 8px; }
  .conn-list { display: flex; flex-direction: column; gap: 8px; max-height: 260px; overflow-y: auto; }
  .conn-card { background: rgba(255, 255, 255, 0.045); border-radius: 12px; padding: 12px 14px; display: flex; flex-direction: column; gap: 10px; border: 1px solid transparent; }
  .conn-card.active-dev { border-color: color-mix(in srgb, var(--accent) 55%, transparent); background: color-mix(in srgb, var(--accent-dim) 45%, rgba(255, 255, 255, 0.04)); }
  .conn-top { display: flex; align-items: center; gap: 11px; }
  .conn-ico { width: 36px; height: 36px; border-radius: 10px; background: rgba(255, 255, 255, 0.07); color: var(--accent); display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
  .conn-meta { flex: 1; min-width: 0; }
  .conn-name { font-size: 13.5px; font-weight: 700; display: flex; align-items: center; gap: 7px; }
  .conn-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }
  .conn-vol { display: flex; align-items: center; gap: 10px; color: var(--text-muted); }
  .conn-acts { display: flex; gap: 8px; flex-wrap: wrap; }
  .btn-stop { padding: 7px 13px; border-radius: 99px; font-size: 12px; font-weight: 600; background: rgba(248, 113, 113, 0.16); color: #fca5a5; }
  .conn-empty { padding: 14px; border-radius: 12px; background: rgba(255, 255, 255, 0.04); font-size: 13px; color: var(--text-muted); line-height: 1.5; }
  .conn-empty .sub { font-size: 12px; color: var(--text-subtle); margin-top: 4px; }
  .conn-foot { margin-top: 14px; border-top: 1px solid var(--border); padding-top: 10px; text-align: center; }
  .conn-help { font-size: 12px; color: var(--text-muted); padding: 4px 8px; }
  .conn-help:hover { color: var(--accent); }
  .conn-manual { margin-top: 10px; display: flex; flex-direction: column; gap: 12px; text-align: left; }
  .qr-wrap { text-align: center; }
  .qr-box { background: #fff; padding: 10px; border-radius: 12px; display: inline-block; margin-bottom: 6px; }

  .empty-msg { color: var(--text-muted); padding: 28px 0; font-size: 14px; }
  .toast {
    position: fixed; bottom: 96px; left: 50%; transform: translateX(-50%);
    background: #1c2029; border: 1px solid var(--border-strong); color: var(--text);
    padding: 9px 18px; border-radius: 99px; font-size: 13px; font-weight: 500;
    z-index: 1200; box-shadow: 0 12px 30px rgba(0, 0, 0, 0.65); white-space: nowrap;
  }

  /* ==================== NATIVE MOBILE STYLES ==================== */
  .mobile-header {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: calc(10px + env(safe-area-inset-top, 0px)) 14px 10px;
    background: var(--bg); flex-shrink: 0;
  }
  .mh-left, .mh-right { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .mh-title { font-size: 20px; font-weight: 800; letter-spacing: -0.02em; }
  .mob-avatar-btn {
    width: 34px; height: 34px; border-radius: 50%; overflow: hidden; flex-shrink: 0;
    background: linear-gradient(135deg, var(--accent), #4a3a10); color: #08090b;
    display: flex; align-items: center; justify-content: center; font-weight: 800; font-size: 14px;
  }
  .mob-avatar-img { width: 100%; height: 100%; object-fit: cover; }
  .mob-header-chips { flex: 1; display: flex; gap: 7px; overflow-x: auto; min-width: 0; }

  .mob-search-wrap { position: relative; margin-bottom: 20px; }
  .mob-search-box {
    height: 46px; border-radius: 12px; background: rgba(255, 255, 255, 0.09);
    padding: 0 14px; display: flex; align-items: center; gap: 10px; color: var(--text-muted);
  }
  .mob-search-box input { flex: 1; background: transparent; border: none; outline: none; font-size: 15px; color: var(--text); min-width: 0; }

  .mob-import-banner {
    display: flex; align-items: center; gap: 12px; width: 100%; padding: 13px 14px;
    margin-bottom: 16px; border-radius: 14px; text-align: left;
    background: linear-gradient(120deg, var(--accent-dim), rgba(255, 255, 255, 0.04));
  }
  .mib-icon { width: 40px; height: 40px; border-radius: 10px; background: var(--accent); color: #08090b; display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
  .mib-text { flex: 1; min-width: 0; }
  .mib-title { font-weight: 700; font-size: 14px; }
  .mib-sub { font-size: 12px; color: var(--text-muted); margin-top: 2px; }

  .mob-lib-list { display: flex; flex-direction: column; gap: 6px; }
  .mob-lib-row { display: flex; align-items: center; gap: 13px; width: 100%; padding: 6px 4px; border-radius: 10px; text-align: left; }
  .ml-thumb { width: 56px; height: 56px; border-radius: 8px; object-fit: cover; flex-shrink: 0; display: flex; align-items: center; justify-content: center; }
  .dashed-thumb { background: rgba(255, 255, 255, 0.05); border: 1px dashed var(--border-strong); color: var(--accent); }
  .ml-meta { min-width: 0; flex: 1; }
  .ml-title { font-size: 15px; font-weight: 600; }
  .ml-sub { font-size: 12.5px; color: var(--text-muted); margin-top: 2px; }

  .mob-more-btn { width: 42px; height: 42px; border-radius: 50%; display: flex; align-items: center; justify-content: center; color: var(--text-muted); flex-shrink: 0; }
  .mob-play-btn { width: 40px; height: 40px; display: flex; align-items: center; justify-content: center; color: var(--text); }

  .mini-progress-track { position: absolute; left: 10px; right: 10px; bottom: 0; height: 2px; background: rgba(255, 255, 255, 0.16); border-radius: 99px; overflow: hidden; }
  .mini-progress-fill { height: 100%; background: var(--text); border-radius: 99px; }

  .mobile-nav {
    display: grid; grid-template-columns: repeat(3, 1fr);
    background: rgba(10, 11, 14, 0.94); backdrop-filter: blur(16px);
    border-top: 1px solid rgba(255, 255, 255, 0.06);
    padding: 8px 4px calc(10px + env(safe-area-inset-bottom, 0px)); flex-shrink: 0;
  }
  .mobile-nav button { display: flex; flex-direction: column; align-items: center; gap: 3px; color: var(--text-muted); font-size: 11px; font-weight: 500; padding: 2px 0; }
  .mobile-nav button.active { color: var(--text); font-weight: 700; }

  .mobile-app .page { padding: 10px 14px 28px; }
  .mobile-app .greeting, .mobile-app .page-h1 { font-size: 22px; }
  .mobile-app .shelf { margin-bottom: 24px; }
  .mobile-app .shelf h2 { font-size: 18px; margin-bottom: 12px; }
  .mobile-app .quick-grid { grid-template-columns: repeat(2, 1fr); gap: 8px; margin-bottom: 22px; }
  .mobile-app .quick-img { width: 48px; height: 48px; }
  .mobile-app .quick-title { font-size: 12.5px; }
  .mobile-app .quick-sub { display: none; }

  /* Horizontal Swipeable Carousels on Mobile! */
  .mobile-app .card-shelf {
    display: flex; overflow-x: auto; scroll-snap-type: x mandatory; gap: 12px; padding-bottom: 4px;
  }
  .mobile-app .music-card { width: 138px; flex-shrink: 0; scroll-snap-align: start; padding: 0; background: transparent; }
  .mobile-app .card-art-wrap { margin-bottom: 8px; }
  .mobile-app .card-title { font-size: 13px; }

  .mobile-app .track-row { grid-template-columns: 1fr 42px; gap: 8px; padding: 6px 2px; }
  .mobile-app .row-art { width: 48px; height: 48px; border-radius: 8px; }
  .mobile-app .search-split { grid-template-columns: 1fr; gap: 18px; }
  .mobile-app .hero { flex-direction: column; align-items: flex-start; gap: 14px; }
  .mobile-app .hero-art { width: 148px; height: 148px; }
  .mobile-app .hero-info h1 { font-size: 26px; }
  .mobile-app .stat-cards { gap: 8px; }
  .mobile-app .stat-card { padding: 12px 10px; }
  .mobile-app .stat-num { font-size: 17px; }
  .mobile-app .profile-name-input { font-size: 22px; }

  /* Floating Artwork-Tinted Mobile Mini Player */
  .mobile-app .player-bar {
    position: relative; height: auto; padding: 8px 10px 10px;
    grid-template-columns: 1fr auto; gap: 8px;
    margin: 0 8px 6px; border-radius: 12px; overflow: hidden;
    background-color: #181a21;
    background-image: linear-gradient(95deg, color-mix(in srgb, var(--mini-tint, var(--accent-dim)) 80%, #1b1d24), #181a21);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.55);
  }
  .mobile-app .player-bar:not(.has-track) { display: none; }
  .mobile-app .pb-art { width: 42px; height: 42px; border-radius: 6px; }
  .mobile-app .pb-controls { gap: 4px; }

  .np-sheet.mobile-np {
    padding: calc(12px + env(safe-area-inset-top, 0px)) 20px calc(16px + env(safe-area-inset-bottom, 0px));
    justify-content: space-between;
  }
  .np-body.mobile-np { grid-template-columns: 1fr; gap: 12px; align-items: stretch; }
  .np-body.mobile-np .np-art-col { margin: auto 0; }
  .np-body.mobile-np .np-side-col { scrollbar-width: none; padding: 4px 0; }
  .np-body.mobile-np .np-side-col::-webkit-scrollbar { display: none; }
  .np-sheet.mobile-np .np-cover { width: min(82vw, 310px); height: min(82vw, 310px); border-radius: 18px; margin-bottom: 24px; }
  .np-mob-transport { width: 100%; margin-top: 22px; display: flex; flex-direction: column; gap: 20px; }
  .np-scrub { display: flex; flex-direction: column; gap: 6px; }
  .np-times { display: flex; justify-content: space-between; font-size: 11.5px; color: rgba(255, 255, 255, 0.6); font-variant-numeric: tabular-nums; }
  .np-main-btns { display: flex; align-items: center; justify-content: space-between; padding: 0 4px; }
  .np-mob-footer {
    display: grid; grid-template-columns: repeat(5, 1fr); gap: 4px; padding-top: 14px;
    border-top: 1px solid rgba(255, 255, 255, 0.08); flex-shrink: 0;
  }
  .np-mob-footer button { display: flex; flex-direction: column; align-items: center; gap: 4px; font-size: 11px; color: rgba(255, 255, 255, 0.65); }
  .np-mob-footer button.active { color: var(--accent); }
  .toast.mobile-toast { bottom: 136px; }
</style>
