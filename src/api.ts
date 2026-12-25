import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  ArtistProfile,
  DeviceLinkInfo,
  DownloadedTrack,
  HomeSection,
  LyricsResult,
  Playlist,
  RemoteCollection,
  SearchResults,
  Track,
  UpdateCheckResult,
} from "./types";

export const api = {
  getServerPort: () => invoke<number>("get_server_port"),
  getPlatform: () => invoke<string>("get_platform"),
  searchMusic: (query: string) => invoke<SearchResults>("search_music", { query }),
  getHome: () => invoke<HomeSection[]>("get_home"),
  getCharts: () => invoke<[Track[], HomeSection[]]>("get_charts"),
  getNewReleases: () => invoke<HomeSection[]>("get_new_releases"),
  getArtist: (artistId: string) => invoke<ArtistProfile>("get_artist", { artistId }),
  findArtistId: (name: string) => invoke<string>("find_artist_id", { name }),
  getCollection: (collectionId: string) =>
    invoke<RemoteCollection>("get_collection", { collectionId }),
  getRemotePlaylist: (playlistId: string) =>
    invoke<[string, string, Track[]]>("get_remote_playlist", { playlistId }),
  getRadioQueue: (videoId: string) => invoke<Track[]>("get_radio_queue", { videoId }),
  getLyrics: (title: string, artist: string, durationSec: number) =>
    invoke<LyricsResult>("get_lyrics", { title, artist, durationSec }),

  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<void>("save_settings", { settings }),

  getLikedTracks: () => invoke<Track[]>("get_liked_tracks"),
  toggleLike: (track: Track) => invoke<boolean>("toggle_like", { track }),
  getHistory: () => invoke<Track[]>("get_history"),
  recordHistory: (track: Track) => invoke<void>("record_history", { track }),

  getPlaylists: () => invoke<Playlist[]>("get_playlists"),
  createPlaylist: (name: string) => invoke<Playlist>("create_playlist", { name }),
  deletePlaylist: (playlistId: string) => invoke<void>("delete_playlist", { playlistId }),
  getPlaylistTracks: (playlistId: string) =>
    invoke<Track[]>("get_playlist_tracks", { playlistId }),
  addTracksToPlaylist: (playlistId: string, tracks: Track[]) =>
    invoke<number>("add_tracks_to_playlist", { playlistId, tracks }),
  removeTrackFromPlaylist: (playlistId: string, trackId: string) =>
    invoke<void>("remove_track_from_playlist", { playlistId, trackId }),
  importPlaylistUrl: (url: string) => invoke<Playlist>("import_playlist_url", { url }),

  getDownloads: () => invoke<DownloadedTrack[]>("get_downloads"),
  downloadTrack: (track: Track) => invoke<DownloadedTrack>("download_track", { track }),
  deleteDownload: (videoId: string) => invoke<void>("delete_download", { videoId }),

  syncPlayerState: (playerState: unknown) => invoke<void>("sync_player_state", { playerState }),
  getDeviceLinkInfo: () => invoke<DeviceLinkInfo>("get_device_link_info"),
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
