export type ConnectionState =
  | "disconnected"
  | "probing"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "disconnecting"
  | "error";

export interface VpnServer {
  id: string;
  provider: string;
  hostname: string;
  ip: string;
  port: number;
  proto: string;
  countryCode: string;
  countryName: string;
  score: number;
  pingMs: number | null;
  tcpLatencyMs: number | null;
  probeAttempted?: boolean;
  speedBps: number;
  numSessions: number;
  operator: string;
  logType: string;
  ovpnConfig: string;
  requiresCredentials: boolean;
  isVolunteerRelay: boolean;
}

export interface CountrySummary {
  countryCode: string;
  countryName: string;
  serverCount: number;
  bestLatencyMs: number | null;
}

export interface ConnectionStatus {
  state: ConnectionState;
  activeServer: VpnServer | null;
  connectedSinceEpochMs: number | null;
  durationSecs: number;
  publicIp: string | null;
  publicCountry: string | null;
  lastError: string | null;
  reconnectAttempts: number;
  dnsProtectionActive: boolean;
  killSwitchActive: boolean;
  tunnelMode: string;
  isElevated: boolean;
  openvpnAvailable: boolean;
  wintunAvailable: boolean;
}

export interface AppSettings {
  theme: "light" | "dark";
  autoReconnect: boolean;
  dnsLeakProtection: boolean;
  killSwitch: boolean;
  startWithWindows: boolean;
  preferTcp443: boolean;
  selectedCountry: string;
  settingsVersion?: number;
}

export interface CustomProfile {
  id: string;
  name: string;
  remoteHost: string;
  remotePort: number;
  proto: string;
  ovpnConfig: string;
  hasCredentials: boolean;
  createdAt: string;
}

export interface DiagnosticCheck {
  name: string;
  passed: boolean;
  detail: string;
}

export interface DiagnosticsReport {
  timestamp: string;
  isElevated: boolean;
  openvpnPath: string | null;
  openvpnVersion: string | null;
  wintunPath: string | null;
  publicIp: string | null;
  publicCountry: string | null;
  activeDnsServers: string[];
  checks: DiagnosticCheck[];
  logs: string[];
}
