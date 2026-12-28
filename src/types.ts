export interface Track {
  id: string;
  title: string;
  artist: string;
  album: string;
  durationSec: number;
  thumbnail: string;
  artistId?: string | null;
  albumId?: string | null;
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
  kind: "track" | "playlist" | "album" | "artist" | string;
}

export interface HomeSection {
  title: string;
  items: HomeCard[];
}

export interface SearchResults {
  topTrack?: Track | null;
  topArtist?: HomeCard | null;
  tracks: Track[];
  artists: HomeCard[];
  albums: HomeCard[];
  playlists: HomeCard[];
}

export interface ArtistProfile {
  id: string;
  name: string;
  description: string;
  subscribers: string;
  thumbnail: string;
  topTracks: Track[];
  albums: HomeCard[];
  singles: HomeCard[];
  relatedArtists: HomeCard[];
}

export interface RemoteCollection {
  id: string;
  title: string;
  subtitle: string;
  year: string;
  thumbnail: string;
  kind: "album" | "playlist" | string;
  artistName?: string | null;
  artistId?: string | null;
  tracks: Track[];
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
  deviceName?: string;
  profileName?: string;
  profileAvatar?: string;
  autoplayRadio?: boolean;
}

export interface DeviceLinkInfo {
  url: string;
  ip: string;
  port: number;
  qrSvg: string;
  connectedClients: number;
}

export interface ConnectDevice {
  id: string;
  name: string;
  platform: string;
  ip: string;
  port: number;
  connected: boolean;
  isPlaying: boolean;
  currentTrack: Track | null;
  positionSec: number;
  durationSec: number;
  volume: number;
  lastSeen: number;
}

export interface ConnectStatus {
  selfId: string;
  selfName: string;
  selfPlatform: string;
  selfIp: string;
  selfPort: number;
  qrSvg: string;
  peers: ConnectDevice[];
}

export interface ProfilePlaylistPreview {
  id: string;
  title: string;
  subtitle: string;
  thumbnail: string;
  url: string;
  trackCount?: number | null;
}

export interface ProfileImportPreview {
  source: "youtube" | "spotify" | string;
  profileName: string;
  playlists: ProfilePlaylistPreview[];
}

export interface ImportProgress {
  current: number;
  total: number;
  stage: string;
}

export interface ArtistStat {
  artist: string;
  playCount: number;
  totalSec: number;
  thumbnail: string;
}

export interface TrackStat {
  id: string;
  title: string;
  artist: string;
  thumbnail: string;
  playCount: number;
  totalSec: number;
}

export interface ListeningStats {
  period: "month" | "year" | "all" | string;
  totalSec: number;
  totalPlays: number;
  uniqueArtists: number;
  uniqueTracks: number;
  peakHour?: number | null;
  topArtists: ArtistStat[];
  topTracks: TrackStat[];
}

export interface UpdateCheckResult {
  hasUpdate: boolean;
  currentVersion: string;
  latestVersion: string;
  releaseUrl: string;
  downloadUrl?: string | null;
  notes: string;
}
