"""Unit tests for the Hopvorn companion CLI."""

from __future__ import annotations

import base64
import json

from hopvorn_cli.cli import build_parser, filter_relays, main, parse_vpngate_csv, sanitize_ovpn


def _encode_ovpn(text: str) -> str:
    return base64.b64encode(text.encode("utf-8")).decode("ascii")


def test_sanitize_ovpn_strips_unsafe_script_directives() -> None:
    raw = "\n".join(
        [
            "client",
            "dev tun",
            "proto udp",
            "remote 203.0.113.10 1194",
            "script-security 2",
            "up /tmp/evil.sh",
            "down /tmp/evil.sh",
            "plugin /tmp/evil.so",
            "cipher AES-128-GCM",
        ]
    )
    cleaned = sanitize_ovpn(raw)
    assert "script-security" not in cleaned
    assert "up /tmp/evil.sh" not in cleaned
    assert "down /tmp/evil.sh" not in cleaned
    assert "plugin /tmp/evil.so" not in cleaned
    assert "remote 203.0.113.10 1194" in cleaned
    assert "cipher AES-128-GCM" in cleaned


def test_parse_vpngate_csv_ranks_uncongested_udp_higher() -> None:
    udp_cfg = _encode_ovpn("client\nproto udp\nremote 198.51.100.2 1194\n")
    tcp_cfg = _encode_ovpn("client\nproto tcp\nremote 198.51.100.1 443\n")
    csv_text = "\n".join(
        [
            "*vpn_servers",
            "#HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,Uptime,TotalUsers,TotalTraffic,LogType,Operator,Message,OpenVPN_ConfigData_Base64",
            f"vpn-tcp,198.51.100.1,1000,20,100000000,Japan,JP,10,1000,100,1000,2weeks,op,,{tcp_cfg}",
            f"vpn-udp,198.51.100.2,1000,20,100000000,Japan,JP,2,1000,100,1000,2weeks,op,,{udp_cfg}",
            "*",
        ]
    )
    relays = parse_vpngate_csv(csv_text)
    assert len(relays) == 2
    assert relays[0].hostname == "vpn-udp"
    assert relays[0].proto == "udp"
    assert relays[0].port == 1194
    assert relays[1].hostname == "vpn-tcp"


def test_filter_relays_by_country_and_proto() -> None:
    udp_cfg = _encode_ovpn("client\nproto udp\nremote 198.51.100.2 1194\n")
    tcp_cfg = _encode_ovpn("client\nproto tcp\nremote 198.51.100.1 443\n")
    csv_text = "\n".join(
        [
            "#HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,OpenVPN_ConfigData_Base64",
            f"jp-tcp,198.51.100.1,1000,20,50000000,Japan,JP,5,{tcp_cfg}",
            f"us-udp,198.51.100.2,1000,20,50000000,United States,US,5,{udp_cfg}",
        ]
    )
    relays = parse_vpngate_csv(csv_text)
    assert [r.hostname for r in filter_relays(relays, country="US", proto="udp")] == ["us-udp"]
    assert [r.hostname for r in filter_relays(relays, country="JP", proto="all")] == ["jp-tcp"]


def test_cli_version_and_parser(capsys) -> None:
    parser = build_parser()
    parsed = parser.parse_args(["list", "--country", "JP", "--limit", "5", "--json"])
    assert parsed.country == "JP"
    assert parsed.limit == 5
    assert parsed.json is True

    rc = main(["version"])
    assert rc == 0
    captured = capsys.readouterr()
    assert "hopvorn 1.0.0" in captured.out
    assert json.dumps({"ok": True})
