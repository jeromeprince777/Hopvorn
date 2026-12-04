# Hopvorn Companion CLI

Companion Python CLI for inspecting free public OpenVPN relays, probing reachability, exporting sanitized `.ovpn` configurations, and checking Hopvorn desktop releases.

## Installation

```bash
pip install hopvorn
```

## Commands

```bash
hopvorn list --country JP --limit 10
hopvorn probe --country US --limit 10
hopvorn export --country AUTO --out ./hopvorn.ovpn
hopvorn version --check
```
