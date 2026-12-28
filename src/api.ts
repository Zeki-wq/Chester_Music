import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  ArtistProfile,
  ConnectStatus,
  DeviceLinkInfo,
  DownloadedTrack,
  HomeSection,
  ListeningStats,
  LyricsResult,
  Playlist,
  ProfileImportPreview,
  RemoteCollection,
  SearchResults,
  Track,
  UpdateCheckResult,
} from "./types";

export const api = {
  getServerPort: () => invoke<number>("get_server_port"),
  getPlatform: () => invoke<string>("get_platform"),
  searchMusic: (query: string) => invoke<SearchResults>("search_music", { query }),
  getSearchSuggestions: (input: string) => invoke<string[]>("get_search_suggestions", { input }),
  getHome: () => invoke<HomeSection[]>("get_home"),
  getCharts: () => invoke<[Track[], HomeSection[]]>("get_charts"),
  getNewReleases: () => invoke<HomeSection[]>("get_new_releases"),
  getArtist: (artistId: string) => invoke<ArtistProfile>("get_artist", { artistId }),
  findArtistId: (name: string) => invoke<string>("find_artist_id", { name }),
  getCollection: (collectionId: string) =>
    invoke<RemoteCollection>("get_collection", { collectionId }),
  getRemotePlaylist: (playlistId: string) =>
    invoke<[string, string, Track[]]>("get_remote_playlist", { playlistId }),
  getRadioQueue: (videoId: string, seedTitle?: string) =>
    invoke<Track[]>("get_radio_queue", { videoId, seedTitle: seedTitle ?? null }),
  getLyrics: (title: string, artist: string, durationSec: number) =>
    invoke<LyricsResult>("get_lyrics", { title, artist, durationSec }),

  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<void>("save_settings", { settings }),

  getLikedTracks: () => invoke<Track[]>("get_liked_tracks"),
  toggleLike: (track: Track) => invoke<boolean>("toggle_like", { track }),
  getHistory: () => invoke<Track[]>("get_history"),
  recordHistory: (track: Track) => invoke<void>("record_history", { track }),
  recordPlayStat: (track: Track, listenedSec: number) =>
    invoke<void>("record_play_stat", { track, listenedSec }),
  getListeningStats: (period: string) =>
    invoke<ListeningStats>("get_listening_stats", { period }),

  getPlaylists: () => invoke<Playlist[]>("get_playlists"),
  createPlaylist: (name: string) => invoke<Playlist>("create_playlist", { name }),
  renamePlaylist: (playlistId: string, name: string) =>
    invoke<void>("rename_playlist", { playlistId, name }),
  deletePlaylist: (playlistId: string) => invoke<void>("delete_playlist", { playlistId }),
  getPlaylistTracks: (playlistId: string) =>
    invoke<Track[]>("get_playlist_tracks", { playlistId }),
  addTracksToPlaylist: (playlistId: string, tracks: Track[]) =>
    invoke<number>("add_tracks_to_playlist", { playlistId, tracks }),
  removeTrackFromPlaylist: (playlistId: string, trackId: string) =>
    invoke<void>("remove_track_from_playlist", { playlistId, trackId }),
  importPlaylistUrl: (url: string) => invoke<Playlist>("import_playlist_url", { url }),
  previewProfileUrl: (url: string) => invoke<ProfileImportPreview>("preview_profile_url", { url }),

  getDownloads: () => invoke<DownloadedTrack[]>("get_downloads"),
  downloadTrack: (track: Track) => invoke<DownloadedTrack>("download_track", { track }),
  deleteDownload: (videoId: string) => invoke<void>("delete_download", { videoId }),

  syncPlayerState: (playerState: unknown) => invoke<void>("sync_player_state", { playerState }),
  getDeviceLinkInfo: () => invoke<DeviceLinkInfo>("get_device_link_info"),
  getConnectStatus: () => invoke<ConnectStatus>("get_connect_status"),
  connectPeerAddress: (address: string) => invoke<void>("connect_peer_address", { address }),
  sendPeerCommand: (peerId: string, cmd: Record<string, unknown>) =>
    invoke<void>("send_peer_command", { peerId, cmd }),

  checkUpdates: () => invoke<UpdateCheckResult>("check_updates"),
  downloadAndInstallUpdate: (url: string) => invoke<void>("download_and_install_update", { url }),
};

export function formatTime(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return "0:00";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${s < 10 ? "0" : ""}${s}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatListenTime(sec: number): string {
  if (!Number.isFinite(sec) || sec <= 0) return "0 dk";
  const totalMin = Math.floor(sec / 60);
  if (totalMin < 1) return "< 1 dk";
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  if (hours === 0) return `${mins} dk`;
  return mins > 0 ? `${hours} sa ${mins} dk` : `${hours} sa`;
}

export interface LyricLine {
  time: number;
  text: string;
}

export function parseLrc(lrc: string): LyricLine[] {
  const lines: LyricLine[] = [];
  for (const raw of lrc.split("\n")) {
    const m = raw.match(/^\[(\d+):(\d+(?:\.\d+)?)\]\s*(.*)$/);
    if (m) {
      const time = parseInt(m[1], 10) * 60 + parseFloat(m[2]);
      const text = m[3].trim();
      if (text) lines.push({ time, text });
    }
  }
  return lines;
}

/** Lightweight artwork dominant-color sampler (<2ms, zero deps) for subtle ambient page tinting. */
export function sampleArtworkTint(url: string | undefined | null): Promise<string | null> {
  return new Promise((resolve) => {
    if (!url) return resolve(null);
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = 12;
        canvas.height = 12;
        const ctx = canvas.getContext("2d");
        if (!ctx) return resolve(null);
        ctx.drawImage(img, 0, 0, 12, 12);
        const data = ctx.getImageData(0, 0, 12, 12).data;
        let r = 0;
        let g = 0;
        let b = 0;
        let count = 0;
        for (let i = 0; i < data.length; i += 4) {
          const lum = data[i] * 0.299 + data[i + 1] * 0.587 + data[i + 2] * 0.114;
          if (lum > 24 && lum < 230) {
            r += data[i];
            g += data[i + 1];
            b += data[i + 2];
            count++;
          }
        }
        if (count === 0) return resolve(null);
        resolve(`rgba(${Math.round(r / count)}, ${Math.round(g / count)}, ${Math.round(b / count)}, 0.24)`);
      } catch {
        resolve(null);
      }
    };
    img.onerror = () => resolve(null);
    img.src = url;
  });
}
