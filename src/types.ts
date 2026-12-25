export interface Track {
  id: string;
  title: string;
  artist: string;
  album: string;
  durationSec: number;
  thumbnail: string;
}

export interface DownloadedTrack {
  track: Track;
  filePath: string;
  fileSize: number;
  downloadedAt: number;
}

export interface Playlist {
  id: string;
  name: string;
  description: string;
  thumbnail: string;
  trackCount: number;
  isLocal: boolean;
  sourceUrl?: string | null;
}

export interface HomeCard {
  id: string;
  title: string;
  subtitle: string;
  thumbnail: string;
  kind: "track" | "playlist" | "album" | string;
}

export interface HomeSection {
  title: string;
  items: HomeCard[];
}

export interface SearchResults {
  tracks: Track[];
  playlists: HomeCard[];
}

export interface LyricsResult {
  synced: string | null;
  plain: string | null;
  source: string;
}

export interface AppSettings {
  bgColor: string;
  accentColor: string;
  audioQuality: "low" | "normal" | "high" | string;
  dataSaver: boolean;
  discordRpc: boolean;
  minimizeToTray: boolean;
  autoStart: boolean;
  autoUpdateCheck: boolean;
  volume: number;
  eqEnabled: boolean;
  eqPreset: string;
  eqBands: number[];
}

export interface DeviceLinkInfo {
  url: string;
  ip: string;
  port: number;
  qrSvg: string;
  connectedClients: number;
}

export interface UpdateCheckResult {
  hasUpdate: boolean;
  currentVersion: string;
  latestVersion: string;
  releaseUrl: string;
  downloadUrl?: string | null;
  notes: string;
}
