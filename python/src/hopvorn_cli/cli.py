"""Command-line interface for Hopvorn companion utilities."""

from __future__ import annotations

import argparse
import base64
import concurrent.futures
import csv
import io
import json
import socket
import sys
import time
import urllib.error
import urllib.request
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Iterable

from . import __version__

VPNGATE_API_URL = "https://www.vpngate.net/api/iphone/"
VPNGATE_MIRROR_URL = (
    "https://raw.githubusercontent.com/GeorgeXie2333/vpngate-list-mirror/main/vpngate.csv"
)
GITHUB_LATEST_RELEASE_URL = (
    "https://api.github.com/repos/jeromeprince777/Hopvorn/releases/latest"
)
UNSAFE_OVPN_DIRECTIVES = frozenset(
    {
        "up",
        "down",
        "route-up",
        "route-pre-down",
        "ipchange",
        "learn-address",
        "auth-user-pass-verify",
        "client-connect",
        "client-disconnect",
        "plugin",
        "script-security",
        "tls-verify",
    }
)


@dataclass(slots=True)
class Relay:
    """Represents a public OpenVPN relay entry."""

    hostname: str
    ip: str
    port: int
    proto: str
    country_long: str
    country_short: str
    speed_bps: int
    sessions: int
    score: int
    ovpn_config: str
    latency_ms: int | None = None

    @property
    def speed_mbps(self) -> float:
        return round(self.speed_bps / 1_000_000, 1)

    @property
    def rank_value(self) -> float:
        per_session = self.speed_bps / max(1, self.sessions + 1)
        proto_bonus = 3.0 if self.proto == "udp" else 1.0
        return per_session * proto_bonus


def sanitize_ovpn(raw_config: str) -> str:
    """Remove script-execution directives from an OpenVPN configuration."""
    cleaned: list[str] = []
    for line in raw_config.splitlines():
        stripped = line.strip()
        if not stripped:
            cleaned.append(line)
            continue
        directive = stripped.split()[0].lower()
        if directive in UNSAFE_OVPN_DIRECTIVES:
            continue
        cleaned.append(line)
    return "\n".join(cleaned) + "\n"


def _extract_remote(ovpn_text: str) -> tuple[str, int, str]:
    host = ""
    port = 443
    proto = "tcp"
    for line in ovpn_text.splitlines():
        parts = line.strip().split()
        if not parts:
            continue
        key = parts[0].lower()
        if key == "proto" and len(parts) >= 2:
            val = parts[1].lower()
            proto = "udp" if val.startswith("udp") else "tcp"
        elif key == "remote" and len(parts) >= 3:
            host = parts[1]
            try:
                port = int(parts[2])
            except ValueError:
                pass
    return host, port, proto


def parse_vpngate_csv(raw_csv: str) -> list[Relay]:
    """Parse VPN Gate CSV payload into ranked Relay records."""
    lines = [
        ln
        for ln in raw_csv.splitlines()
        if ln.strip() and not ln.startswith("*")
    ]
    if not lines:
        return []
    if lines[0].startswith("#"):
        lines[0] = lines[0][1:]

    reader = csv.DictReader(io.StringIO("\n".join(lines)))
    relays: list[Relay] = []
    for row in reader:
        b64_cfg = (row.get("OpenVPN_ConfigData_Base64") or "").strip()
        if not b64_cfg:
            continue
        try:
            decoded = base64.b64decode(b64_cfg).decode("utf-8", errors="replace")
        except Exception:
            continue
        sanitized = sanitize_ovpn(decoded)
        remote_host, port, proto = _extract_remote(sanitized)
        ip = (row.get("IP") or remote_host).strip()
        if not ip:
            continue
        try:
            speed_bps = int(row.get("Speed") or 0)
        except ValueError:
            speed_bps = 0
        try:
            sessions = int(row.get("NumVpnSessions") or 0)
        except ValueError:
            sessions = 0
        try:
            score = int(row.get("Score") or 0)
        except ValueError:
            score = 0

        relays.append(
            Relay(
                hostname=(row.get("HostName") or ip).strip(),
                ip=ip,
                port=port,
                proto=proto,
                country_long=(row.get("CountryLong") or "Unknown").strip(),
                country_short=(row.get("CountryShort") or "XX").strip().upper(),
                speed_bps=speed_bps,
                sessions=sessions,
                score=score,
                ovpn_config=sanitized,
            )
        )

    relays.sort(key=lambda r: r.rank_value, reverse=True)
    return relays


def fetch_relays(timeout: float = 10.0) -> list[Relay]:
    """Fetch public relay directory from VPN Gate with mirror fallback."""
    headers = {"User-Agent": f"hopvorn-cli/{__version__}"}
    last_err: Exception | None = None
    for url in (VPNGATE_API_URL, VPNGATE_MIRROR_URL):
        try:
            req = urllib.request.Request(url, headers=headers)
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                text = resp.read().decode("utf-8", errors="replace")
            relays = parse_vpngate_csv(text)
            if relays:
                return relays
        except Exception as exc:  # noqa: BLE001
            last_err = exc
    raise RuntimeError(f"Failed to fetch relay directory: {last_err}")


def probe_tcp(relay: Relay, timeout: float = 2.0) -> Relay:
    """Measure TCP connect latency to a relay endpoint."""
    if relay.proto != "tcp":
        return relay
    start = time.monotonic()
    try:
        with socket.create_connection((relay.ip, relay.port), timeout=timeout):
            relay.latency_ms = max(1, int((time.monotonic() - start) * 1000))
    except OSError:
        relay.latency_ms = None
    return relay


def filter_relays(
    relays: Iterable[Relay],
    country: str = "AUTO",
    proto: str = "ALL",
) -> list[Relay]:
    """Filter relays by country code and protocol."""
    cc = country.strip().upper()
    pr = proto.strip().lower()
    out: list[Relay] = []
    for relay in relays:
        if cc not in ("", "AUTO") and relay.country_short != cc:
            continue
        if pr != "all" and relay.proto != pr:
            continue
        out.append(relay)
    return out


def _print_relays(relays: list[Relay], as_json: bool) -> None:
    if as_json:
        payload = [
            {k: v for k, v in asdict(r).items() if k != "ovpn_config"}
            for r in relays
        ]
        print(json.dumps(payload, indent=2))
        return

    if not relays:
        print("No matching relays found.")
        return

    header = f"{'HOST':<20} {'COUNTRY':<6} {'PROTO':<5} {'PORT':<6} {'MBPS':>7} {'SESS':>5} {'LATENCY':>8}"
    print(header)
    print("-" * len(header))
    for r in relays:
        lat = f"{r.latency_ms}ms" if r.latency_ms is not None else "-"
        print(
            f"{r.hostname[:20]:<20} {r.country_short:<6} {r.proto.upper():<5} "
            f"{r.port:<6} {r.speed_mbps:>7.1f} {r.sessions:>5} {lat:>8}"
        )


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="hopvorn",
        description="Hopvorn companion CLI for public OpenVPN relay inspection.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_list = sub.add_parser("list", help="List available public OpenVPN relays")
    p_list.add_argument("--country", default="AUTO", help="Two-letter country code or AUTO")
    p_list.add_argument("--proto", default="all", choices=["all", "udp", "tcp"])
    p_list.add_argument("--limit", type=int, default=15)
    p_list.add_argument("--json", action="store_true", help="Output JSON")

    p_probe = sub.add_parser("probe", help="Probe TCP relays for live reachability")
    p_probe.add_argument("--country", default="AUTO", help="Two-letter country code or AUTO")
    p_probe.add_argument("--limit", type=int, default=15)
    p_probe.add_argument("--timeout", type=float, default=2.0)
    p_probe.add_argument("--json", action="store_true", help="Output JSON")

    p_export = sub.add_parser("export", help="Export a sanitized .ovpn profile")
    p_export.add_argument("--country", default="AUTO", help="Two-letter country code or AUTO")
    p_export.add_argument("--proto", default="all", choices=["all", "udp", "tcp"])
    p_export.add_argument("--out", default="hopvorn.ovpn", help="Output .ovpn file path")

    p_ver = sub.add_parser("version", help="Show CLI version and optionally check latest release")
    p_ver.add_argument("--check", action="store_true", help="Check latest GitHub release")

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.command == "version":
        print(f"hopvorn {__version__}")
        if args.check:
            try:
                req = urllib.request.Request(
                    GITHUB_LATEST_RELEASE_URL,
                    headers={"User-Agent": f"hopvorn-cli/{__version__}"},
                )
                with urllib.request.urlopen(req, timeout=8.0) as resp:
                    data = json.loads(resp.read().decode("utf-8"))
                print(f"Latest desktop release: {data.get('tag_name', 'unknown')}")
            except urllib.error.HTTPError as exc:
                print(f"No published release found yet (HTTP {exc.code}).")
            except Exception as exc:  # noqa: BLE001
                print(f"Could not check latest release: {exc}")
        return 0

    try:
        relays = fetch_relays()
    except Exception as exc:  # noqa: BLE001
        print(f"Error: {exc}", file=sys.stderr)
        return 1

    if args.command == "list":
        filtered = filter_relays(relays, country=args.country, proto=args.proto)[: args.limit]
        _print_relays(filtered, as_json=args.json)
        return 0

    if args.command == "probe":
        tcp_relays = filter_relays(relays, country=args.country, proto="tcp")[: args.limit]
        with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
            probed = list(pool.map(lambda r: probe_tcp(r, timeout=args.timeout), tcp_relays))
        probed.sort(key=lambda r: (r.latency_ms is None, r.latency_ms or 99999))
        _print_relays(probed, as_json=args.json)
        return 0

    if args.command == "export":
        filtered = filter_relays(relays, country=args.country, proto=args.proto)
        if not filtered:
            print("Error: no matching relays found to export.", file=sys.stderr)
            return 1
        chosen = filtered[0]
        out_path = Path(args.out)
        out_path.write_text(chosen.ovpn_config, encoding="utf-8")
        print(
            f"Exported {chosen.hostname} ({chosen.country_short}, {chosen.proto.upper()} {chosen.port}) "
            f"to {out_path}"
        )
        return 0

    return 1


if __name__ == "__main__":
    raise SystemExit(main())
