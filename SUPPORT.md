# Support

## Getting Help

- **Bug Reports & Feature Requests:** Open an issue using the [Issue Tracker](https://github.com/jeromeprince777/Hopvorn/issues/new/choose).
- **Windows Troubleshooting:**
  - Hopvorn requires Administrator privileges on Windows to provision the TAP-Windows6 adapter and configure system routes.
  - Run `hopvorn-cli diagnostics` or open the **Diagnostics** tab in the desktop app to verify OpenVPN and TAP-Windows6 readiness.
  - If an ISP or firewall blocks UDP OpenVPN traffic, enable **Port 443 TCP fallback** in **Settings**.
