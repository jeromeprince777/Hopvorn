import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  ConnectionStatus,
  CountrySummary,
  CustomProfile,
  DiagnosticsReport,
  VpnServer,
} from "./types";

type TabId = "connect" | "servers" | "diagnostics" | "settings";

function formatDuration(totalSecs: number): string {
  const h = Math.floor(totalSecs / 3600);
  const m = Math.floor((totalSecs % 3600) / 60);
  const s = totalSecs % 60;
  return [h, m, s].map((v) => String(v).padStart(2, "0")).join(":");
}

function formatMbps(bps: number): string {
  if (!bps || bps <= 0) return "n/a";
  return `${(bps / 1_000_000).toFixed(1)} Mbps`;
}

export function App() {
  const [tab, setTab] = useState<TabId>("connect");
  const [status, setStatus] = useState<ConnectionStatus | null>(null);
  const [settings, setSettings] = useState<AppSettings>({
    theme: "dark",
    autoReconnect: true,
    dnsLeakProtection: true,
    killSwitch: false,
    startWithWindows: false,
    preferTcp443: true,
    selectedCountry: "AUTO",
  });
  const [servers, setServers] = useState<VpnServer[]>([]);
  const [countries, setCountries] = useState<CountrySummary[]>([]);
  const [customProfiles, setCustomProfiles] = useState<CustomProfile[]>([]);
  const [diagnostics, setDiagnostics] = useState<DiagnosticsReport | null>(null);
  const [loadingServers, setLoadingServers] = useState(false);
  const [probing, setProbing] = useState(false);
  const [busyAction, setBusyAction] = useState(false);
  const [serverError, setServerError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [countryFilter, setCountryFilter] = useState("ALL");

  // Custom OVPN import form state
  const [importName, setImportName] = useState("");
  const [importConfig, setImportConfig] = useState("");
  const [importUser, setImportUser] = useState("");
  const [importPass, setImportPass] = useState("");
  const [importMsg, setImportMsg] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
  }, [settings.theme]);

  const refreshStatus = useCallback(async () => {
    try {
      const s = await invoke<ConnectionStatus>("get_status");
      setStatus(s);
    } catch (e) {
      console.error("get_status failed", e);
    }
  }, []);

  const loadServers = useCallback(async (probeTop = true) => {
    setLoadingServers(true);
    setServerError(null);
    try {
      const list = await invoke<VpnServer[]>("refresh_servers", { probeTop });
      setServers(list);
      const c = await invoke<CountrySummary[]>("list_countries");
      setCountries(c);
      const profiles = await invoke<CustomProfile[]>("list_custom_profiles");
      setCustomProfiles(profiles);
    } catch (e) {
      setServerError(String(e));
    } finally {
      setLoadingServers(false);
    }
  }, []);

  const loadDiagnostics = useCallback(async () => {
    try {
      const report = await invoke<DiagnosticsReport>("run_app_diagnostics");
      setDiagnostics(report);
    } catch (e) {
      setActionError(String(e));
    }
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const cfg = await invoke<AppSettings>("get_settings");
        setSettings(cfg);
      } catch (e) {
        console.error(e);
      }
      await refreshStatus();
      await loadServers(true);
    })();
  }, [refreshStatus, loadServers]);

  useEffect(() => {
    const id = setInterval(() => {
      refreshStatus();
    }, 1000);
    return () => clearInterval(id);
  }, [refreshStatus]);

  const handleSaveSettings = async (patch: Partial<AppSettings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);
    setActionError(null);
    try {
      const saved = await invoke<AppSettings>("update_settings", { settings: next });
      setSettings(saved);
    } catch (e) {
      setActionError(String(e));
    }
  };

  const handlePrimaryToggle = async () => {
    setBusyAction(true);
    setActionError(null);
    try {
      if (status?.state === "connected" || status?.state === "connecting" || status?.state === "reconnecting") {
        const next = await invoke<ConnectionStatus>("disconnect");
        setStatus(next);
      } else {
        const next = await invoke<ConnectionStatus>("connect_auto", {
          countryCode: settings.selectedCountry,
        });
        setStatus(next);
      }
    } catch (e) {
      setActionError(String(e));
    } finally {
      setBusyAction(false);
      await refreshStatus();
    }
  };

  const handleConnectSpecific = async (serverId: string) => {
    setBusyAction(true);
    setActionError(null);
    try {
      const next = await invoke<ConnectionStatus>("connect_server", { serverId });
      setStatus(next);
      setTab("connect");
    } catch (e) {
      setActionError(String(e));
    } finally {
      setBusyAction(false);
      await refreshStatus();
    }
  };

  const handleProbeLatencies = async () => {
    setProbing(true);
    try {
      const updated = await invoke<VpnServer[]>("probe_latencies", { maxCount: 36 });
      setServers(updated);
      const c = await invoke<CountrySummary[]>("list_countries");
      setCountries(c);
    } catch (e) {
      setServerError(String(e));
    } finally {
      setProbing(false);
    }
  };

  const handleImportProfile = async (e: React.FormEvent) => {
    e.preventDefault();
    setImportMsg(null);
    try {
      const created = await invoke<CustomProfile>("import_ovpn_profile", {
        name: importName,
        ovpnContent: importConfig,
        username: importUser || null,
        password: importPass || null,
      });
      setImportName("");
      setImportConfig("");
      setImportUser("");
      setImportPass("");
      setImportMsg(`Imported profile "${created.name}" (${created.remoteHost}:${created.remotePort}).`);
      await loadServers(false);
    } catch (err) {
      setImportMsg(`Import failed: ${String(err)}`);
    }
  };

  const handleFileUpload = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    if (!importName) {
      setImportName(file.name.replace(/\.ovpn$/i, ""));
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setImportConfig(reader.result);
      }
    };
    reader.readAsText(file);
  };

  const filteredServers = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return servers
      .filter((s) => {
        if (countryFilter !== "ALL" && s.countryCode !== countryFilter) return false;
        if (!q) return true;
        return (
          s.countryName.toLowerCase().includes(q) ||
          s.countryCode.toLowerCase().includes(q) ||
          s.ip.toLowerCase().includes(q) ||
          s.hostname.toLowerCase().includes(q)
        );
      })
      .sort((a, b) => {
        const aReach = a.tcpLatencyMs !== null ? 0 : !a.probeAttempted ? 1 : 2;
        const bReach = b.tcpLatencyMs !== null ? 0 : !b.probeAttempted ? 1 : 2;
        if (aReach !== bReach) return aReach - bReach;
        if (settings.preferTcp443) {
          const aPort = a.proto === "tcp" && a.port === 443 ? 0 : 1;
          const bPort = b.proto === "tcp" && b.port === 443 ? 0 : 1;
          if (aPort !== bPort) return aPort - bPort;
          const aLat = a.tcpLatencyMs ?? a.pingMs ?? 9999;
          const bLat = b.tcpLatencyMs ?? b.pingMs ?? 9999;
          return aLat - bLat || b.speedBps - a.speedBps;
        }
        const eff = (s: VpnServer) => {
          const perUserKbps = Math.max(50, (s.speedBps / 1000) / Math.max(1, s.numSessions + 1));
          const protoBoost = s.proto.toLowerCase() === "udp" ? 3 : 1;
          const lat = Math.max(20, s.tcpLatencyMs ?? s.pingMs ?? 250);
          return (perUserKbps * protoBoost * 200) / (lat + 80);
        };
        return eff(b) - eff(a);
      });
  }, [servers, countryFilter, searchQuery, settings.preferTcp443]);

  const isConnected = status?.state === "connected";
  const isBusy =
    busyAction ||
    status?.state === "connecting" ||
    status?.state === "probing" ||
    status?.state === "disconnecting";

  return (
    <div className="app-shell">
      <aside className="sidebar" aria-label="Primary Navigation">
        <div className="brand">
          <div className="brand-mark" aria-hidden="true">
            HV
          </div>
          <div>
            <div className="brand-name">Hopvorn</div>
            <div className="brand-sub">Full-Device OpenVPN</div>
          </div>
        </div>

        <nav className="nav-list">
          <button
            type="button"
            className={`nav-btn ${tab === "connect" ? "active" : ""}`}
            onClick={() => setTab("connect")}
          >
            <span>Connect</span>
            <span className="tag">{isConnected ? "ON" : "OFF"}</span>
          </button>
          <button
            type="button"
            className={`nav-btn ${tab === "servers" ? "active" : ""}`}
            onClick={() => setTab("servers")}
          >
            <span>Servers</span>
            <span className="tag">{servers.length}</span>
          </button>
          <button
            type="button"
            className={`nav-btn ${tab === "diagnostics" ? "active" : ""}`}
            onClick={() => {
              setTab("diagnostics");
              loadDiagnostics();
            }}
          >
            <span>Diagnostics</span>
          </button>
          <button
            type="button"
            className={`nav-btn ${tab === "settings" ? "active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <span>Settings</span>
          </button>
        </nav>

        <div className="sidebar-footer">
          <button
            type="button"
            className="btn"
            onClick={() =>
              handleSaveSettings({
                theme: settings.theme === "dark" ? "light" : "dark",
              })
            }
          >
            Theme: {settings.theme === "dark" ? "Dark" : "Light"}
          </button>
        </div>
      </aside>

      <main className="main-area">
        {status && !status.isElevated && (
          <div className="banner banner-warn" role="status">
            <div>
              <strong>Standard user session:</strong> Full-device VPN routing on Windows requires
              Administrator privileges.
            </div>
            <button
              type="button"
              className="btn"
              onClick={() =>
                invoke("relaunch_as_admin").catch((e) => setActionError(String(e)))
              }
            >
              Relaunch as Admin
            </button>
          </div>
        )}

        {(actionError || status?.lastError) && (
          <div className="banner banner-danger" role="alert">
            <span>{actionError || status?.lastError}</span>
            <button type="button" className="btn" onClick={() => setActionError(null)}>
              Dismiss
            </button>
          </div>
        )}

        {tab === "connect" && (
          <>
            <header className="page-header">
              <div>
                <h1 className="page-title">Tunnel Control</h1>
                <p className="page-subtitle">
                  {status?.tunnelMode ?? "Full-Device Layer-3 VPN (OpenVPN 2.6 + TAP-Windows6)"}
                </p>
              </div>
              <button
                type="button"
                className="btn"
                onClick={() => invoke("refresh_public_ip").then(refreshStatus)}
              >
                Refresh Public IP
              </button>
            </header>

            <section className="card connect-hero" aria-label="Connection status">
              <div>
                <div className="status-row">
                  <span
                    className={`status-indicator ${
                      isConnected
                        ? "connected"
                        : isBusy
                        ? "connecting"
                        : status?.state === "error"
                        ? "error"
                        : ""
                    }`}
                  />
                  <span className="status-label">
                    {status ? status.state.toUpperCase() : "LOADING"}
                  </span>
                  {status?.dnsProtectionActive && (
                    <span className="tag tag-ok">DNS Guard Active</span>
                  )}
                  {status?.killSwitchActive && (
                    <span className="tag tag-warn">Kill Switch Active</span>
                  )}
                </div>
                <p className="page-subtitle">
                  {status?.activeServer
                    ? `Endpoint: ${status.activeServer.hostname} (${status.activeServer.ip}:${status.activeServer.port} / ${status.activeServer.proto.toUpperCase()})`
                    : "Select a country or Auto-Best to establish an encrypted OpenVPN tunnel."}
                </p>
              </div>

              <div>
                <button
                  type="button"
                  className={isConnected || isBusy ? "btn btn-danger" : "btn btn-primary"}
                  disabled={busyAction && !isConnected}
                  onClick={handlePrimaryToggle}
                >
                  {isConnected
                    ? "Disconnect"
                    : isBusy
                    ? "Cancel / Reset"
                    : "Connect"}
                </button>
              </div>
            </section>

            <section className="telemetry-strip" aria-label="Live connection metrics">
              <div className="metric-box">
                <div className="metric-label">Public IP</div>
                <div className="metric-val mono">{status?.publicIp ?? "Checking..."}</div>
              </div>
              <div className="metric-box">
                <div className="metric-label">Exit Country</div>
                <div className="metric-val">
                  {status?.activeServer?.countryName ?? status?.publicCountry ?? "Direct"}
                </div>
              </div>
              <div className="metric-box">
                <div className="metric-label">Duration</div>
                <div className="metric-val mono">
                  {formatDuration(status?.durationSecs ?? 0)}
                </div>
              </div>
              <div className="metric-box">
                <div className="metric-label">Engine Ready</div>
                <div className="metric-val">
                  {status?.openvpnAvailable && status?.wintunAvailable
                    ? "OpenVPN 2.6 + TAP6"
                    : status?.openvpnAvailable
                    ? "OpenVPN 2.6"
                    : "Missing"}
                </div>
              </div>
            </section>

            <section className="card">
              <div className="controls-grid">
                <div className="field">
                  <label htmlFor="country-select">Target Country / Auto Selection</label>
                  <select
                    id="country-select"
                    className="select"
                    value={settings.selectedCountry}
                    onChange={(e) =>
                      handleSaveSettings({ selectedCountry: e.target.value })
                    }
                  >
                    <option value="AUTO">Automatic (Fastest Reachable Server)</option>
                    {countries.map((c) => (
                      <option key={c.countryCode} value={c.countryCode}>
                        {c.countryName} ({c.countryCode}) - {c.serverCount} relays
                        {c.bestLatencyMs ? ` (~${c.bestLatencyMs} ms)` : ""}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="field">
                  <label>Quick Directory Actions</label>
                  <div style={{ display: "flex", gap: "8px" }}>
                    <button
                      type="button"
                      className="btn"
                      disabled={loadingServers}
                      onClick={() => loadServers(true)}
                    >
                      {loadingServers ? "Refreshing..." : "Refresh Directory"}
                    </button>
                    <button
                      type="button"
                      className="btn"
                      disabled={probing || servers.length === 0}
                      onClick={handleProbeLatencies}
                    >
                      {probing ? "Probing..." : "Test Latency"}
                    </button>
                  </div>
                </div>
              </div>
            </section>

            <div className="banner banner-info">
              <div>
                <strong>Volunteer Relay Notice:</strong> Public relays from VPN Gate are
                operated by independent academic volunteers and commonly retain connection logs
                (typically 2 weeks). Do not treat volunteer servers as zero-log infrastructure.
              </div>
            </div>
          </>
        )}

        {tab === "servers" && (
          <>
            <header className="page-header">
              <div>
                <h1 className="page-title">Server Directory & Custom Profiles</h1>
                <p className="page-subtitle">
                  Public VPN Gate relays plus user-imported OpenVPN (.ovpn) configurations
                </p>
              </div>
              <div style={{ display: "flex", gap: "8px" }}>
                <button
                  type="button"
                  className="btn"
                  disabled={probing}
                  onClick={handleProbeLatencies}
                >
                  {probing ? "Testing..." : "Test Latencies"}
                </button>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={loadingServers}
                  onClick={() => loadServers(true)}
                >
                  {loadingServers ? "Loading..." : "Reload List"}
                </button>
              </div>
            </header>

            {serverError && (
              <div className="banner banner-danger" role="alert">
                <span>Failed to load server directory: {serverError}</span>
              </div>
            )}

            <section className="card">
              <div className="controls-grid" style={{ marginBottom: "14px" }}>
                <div className="field">
                  <label htmlFor="srv-search">Search IP, hostname, or country</label>
                  <input
                    id="srv-search"
                    className="input"
                    placeholder="e.g. JP, 219.100, Korea"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                  />
                </div>
                <div className="field">
                  <label htmlFor="srv-country">Filter by country</label>
                  <select
                    id="srv-country"
                    className="select"
                    value={countryFilter}
                    onChange={(e) => setCountryFilter(e.target.value)}
                  >
                    <option value="ALL">All Countries ({servers.length})</option>
                    {countries.map((c) => (
                      <option key={c.countryCode} value={c.countryCode}>
                        {c.countryName} ({c.serverCount})
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {loadingServers && servers.length === 0 ? (
                <p className="page-subtitle">Fetching public OpenVPN server directory...</p>
              ) : filteredServers.length === 0 ? (
                <p className="page-subtitle">
                  No matching servers found. Clear filters or click Reload List.
                </p>
              ) : (
                <div className="table-wrap">
                  <table>
                    <thead>
                      <tr>
                        <th>Country</th>
                        <th>Endpoint</th>
                        <th>Live Probe</th>
                        <th>Capacity / Load</th>
                        <th>Log Policy</th>
                        <th>Action</th>
                      </tr>
                    </thead>
                    <tbody>
                      {filteredServers.slice(0, 60).map((srv) => (
                        <tr key={srv.id}>
                          <td>
                            <strong>{srv.countryCode}</strong> {srv.countryName}
                          </td>
                          <td className="mono">
                            {srv.ip}:{srv.port} ({srv.proto.toUpperCase()})
                          </td>
                          <td className="mono">
                            {srv.tcpLatencyMs !== null ? (
                              <span className="tag tag-ok">{srv.tcpLatencyMs} ms</span>
                            ) : srv.pingMs !== null ? (
                              <span>~{srv.pingMs} ms</span>
                            ) : (
                              <span className="page-subtitle">unprobed</span>
                            )}
                          </td>
                          <td>
                            {formatMbps(srv.speedBps)} ({srv.numSessions}u)
                          </td>
                          <td>{srv.logType || "n/a"}</td>
                          <td>
                            <button
                              type="button"
                              className="btn"
                              disabled={busyAction}
                              onClick={() => handleConnectSpecific(srv.id)}
                            >
                              Connect
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </section>

            <section className="card">
              <h2 style={{ marginTop: 0, fontSize: "16px" }}>Import Custom .ovpn Profile</h2>
              <form onSubmit={handleImportProfile} style={{ display: "grid", gap: "10px" }}>
                <div className="controls-grid">
                  <div className="field">
                    <label htmlFor="prof-name">Profile Name</label>
                    <input
                      id="prof-name"
                      className="input"
                      placeholder="My OpenVPN Server"
                      value={importName}
                      onChange={(e) => setImportName(e.target.value)}
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="prof-file">Load .ovpn File</label>
                    <input
                      id="prof-file"
                      type="file"
                      accept=".ovpn,.conf,.txt"
                      onChange={handleFileUpload}
                    />
                  </div>
                </div>

                <div className="controls-grid">
                  <div className="field">
                    <label htmlFor="prof-user">Username (optional, stored via DPAPI)</label>
                    <input
                      id="prof-user"
                      className="input"
                      value={importUser}
                      onChange={(e) => setImportUser(e.target.value)}
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="prof-pass">Password (optional, stored via DPAPI)</label>
                    <input
                      id="prof-pass"
                      type="password"
                      className="input"
                      value={importPass}
                      onChange={(e) => setImportPass(e.target.value)}
                    />
                  </div>
                </div>

                <div className="field">
                  <label htmlFor="prof-cfg">OpenVPN Config Text</label>
                  <textarea
                    id="prof-cfg"
                    className="textarea mono"
                    rows={4}
                    placeholder="client&#10;dev tun&#10;proto tcp&#10;remote example.org 443"
                    value={importConfig}
                    onChange={(e) => setImportConfig(e.target.value)}
                    required
                  />
                </div>

                <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
                  <button type="submit" className="btn btn-primary">
                    Import & Sanitize Profile
                  </button>
                  {importMsg && <span className="page-subtitle">{importMsg}</span>}
                </div>
              </form>

              {customProfiles.length > 0 && (
                <div style={{ marginTop: "14px" }}>
                  <strong>Saved Custom Profiles</strong>
                  <ul>
                    {customProfiles.map((p) => (
                      <li key={p.id} style={{ marginTop: "6px" }}>
                        {p.name} (<span className="mono">{p.remoteHost}:{p.remotePort}</span>){" "}
                        <button
                          type="button"
                          className="btn"
                          onClick={() => handleConnectSpecific(p.id)}
                        >
                          Connect
                        </button>{" "}
                        <button
                          type="button"
                          className="btn"
                          onClick={() =>
                            invoke("remove_ovpn_profile", { profileId: p.id }).then(() =>
                              loadServers(false)
                            )
                          }
                        >
                          Remove
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </section>
          </>
        )}

        {tab === "diagnostics" && (
          <>
            <header className="page-header">
              <div>
                <h1 className="page-title">Connection Diagnostics & Recovery</h1>
                <p className="page-subtitle">
                  Engine health, DNS configuration, reachability checks, and live logs
                </p>
              </div>
              <div style={{ display: "flex", gap: "8px" }}>
                <button
                  type="button"
                  className="btn"
                  onClick={() =>
                    invoke<ConnectionStatus>("cleanup_network_state")
                      .then(setStatus)
                      .then(loadDiagnostics)
                  }
                >
                  Restore Windows Network
                </button>
                <button type="button" className="btn btn-primary" onClick={loadDiagnostics}>
                  Run Diagnostics
                </button>
              </div>
            </header>

            {!diagnostics ? (
              <section className="card">
                <p className="page-subtitle">Running system and network checks...</p>
              </section>
            ) : (
              <>
                <section className="card">
                  <table>
                    <thead>
                      <tr>
                        <th>Check</th>
                        <th>Status</th>
                        <th>Observed Detail</th>
                      </tr>
                    </thead>
                    <tbody>
                      {diagnostics.checks.map((chk) => (
                        <tr key={chk.name}>
                          <td>{chk.name}</td>
                          <td>
                            <span className={`tag ${chk.passed ? "tag-ok" : "tag-warn"}`}>
                              {chk.passed ? "PASS" : "ATTENTION"}
                            </span>
                          </td>
                          <td className="mono">{chk.detail}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </section>

                <section className="card">
                  <strong>Active Adapter DNS Servers</strong>
                  {diagnostics.activeDnsServers.length === 0 ? (
                    <p className="page-subtitle">No non-loopback IPv4 DNS entries detected.</p>
                  ) : (
                    <ul>
                      {diagnostics.activeDnsServers.map((d, i) => (
                        <li key={i} className="mono">
                          {d}
                        </li>
                      ))}
                    </ul>
                  )}
                </section>

                <section className="card">
                  <strong>Runtime Log</strong>
                  <div className="log-box" style={{ marginTop: "8px" }}>
                    {diagnostics.logs.length > 0
                      ? diagnostics.logs.join("\n")
                      : "No tunnel events logged yet in this session."}
                  </div>
                </section>
              </>
            )}
          </>
        )}

        {tab === "settings" && (
          <>
            <header className="page-header">
              <div>
                <h1 className="page-title">Settings</h1>
                <p className="page-subtitle">
                  Tunnel safeguards, firewall kill switch, and startup integration
                </p>
              </div>
            </header>

            <section className="card">
              <div className="toggle-row">
                <div>
                  <strong>DNS Leak Protection</strong>
                  <div className="page-subtitle">
                    Enforces OpenVPN --block-outside-dns WFP rules and restores original adapter
                    DNS on disconnect.
                  </div>
                </div>
                <input
                  type="checkbox"
                  aria-label="DNS Leak Protection"
                  checked={settings.dnsLeakProtection}
                  onChange={(e) =>
                    handleSaveSettings({ dnsLeakProtection: e.target.checked })
                  }
                />
              </div>

              <div className="toggle-row">
                <div>
                  <strong>Kill Switch (Windows Firewall)</strong>
                  <div className="page-subtitle">
                    Blocks public internet egress outside the tunnel while active. Requires
                    Administrator privileges.
                  </div>
                </div>
                <input
                  type="checkbox"
                  aria-label="Kill Switch"
                  checked={settings.killSwitch}
                  onChange={(e) => handleSaveSettings({ killSwitch: e.target.checked })}
                />
              </div>

              <div className="toggle-row">
                <div>
                  <strong>Automatic Reconnection</strong>
                  <div className="page-subtitle">
                    Retries the tunnel automatically (up to 3 attempts) if the connection drops
                    unexpectedly.
                  </div>
                </div>
                <input
                  type="checkbox"
                  aria-label="Automatic Reconnection"
                  checked={settings.autoReconnect}
                  onChange={(e) => handleSaveSettings({ autoReconnect: e.target.checked })}
                />
              </div>

              <div className="toggle-row">
                <div>
                  <strong>Firewall Bypass Mode (Prefer TCP Port 443)</strong>
                  <div className="page-subtitle">
                    Only enable on restrictive networks blocking UDP; leaving off uses much faster
                    UDP tunnels.
                  </div>
                </div>
                <input
                  type="checkbox"
                  aria-label="Prefer TCP 443"
                  checked={settings.preferTcp443}
                  onChange={(e) => handleSaveSettings({ preferTcp443: e.target.checked })}
                />
              </div>

              <div className="toggle-row">
                <div>
                  <strong>Start with Windows</strong>
                  <div className="page-subtitle">
                    Registers Hopvorn in HKCU Run so it launches minimized in the system tray.
                  </div>
                </div>
                <input
                  type="checkbox"
                  aria-label="Start with Windows"
                  checked={settings.startWithWindows}
                  onChange={(e) =>
                    handleSaveSettings({ startWithWindows: e.target.checked })
                  }
                />
              </div>

              <div className="toggle-row">
                <div>
                  <strong>Appearance Theme</strong>
                  <div className="page-subtitle">Switch between Light and Dark themes.</div>
                </div>
                <select
                  className="select"
                  style={{ width: "160px" }}
                  aria-label="Theme"
                  value={settings.theme}
                  onChange={(e) =>
                    handleSaveSettings({
                      theme: e.target.value === "light" ? "light" : "dark",
                    })
                  }
                >
                  <option value="dark">Dark</option>
                  <option value="light">Light</option>
                </select>
              </div>
            </section>
          </>
        )}
      </main>
    </div>
  );
}
export default App;
