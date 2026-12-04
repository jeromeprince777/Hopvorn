# Hopvorn Design Direction

- **Identity:** Precision Windows Network Instrument — calm, legible, native-feeling utility.
- **Palette (Max 3 cores + 1 accent):**
  - Light: `#F7F8FA` base, `#FFFFFF` surface, `#111827` primary ink, `#E2E6EC` border.
  - Dark: `#0F141B` base, `#171E27` surface, `#F1F5F9` primary ink, `#263140` border.
  - Accent: `#0E9F6E` (Light) / `#10B981` (Dark) exclusively for active connection status and primary connect action; `#D97706` for connecting/warnings; `#DC2626` for errors/disconnect.
- **Typography:** Native Windows `Segoe UI Variable` / `Segoe UI` for UI copy; `Consolas` / monospace strictly for IP addresses, latency ms, and diagnostic logs.
- **Layout & Density:** ENERGY 2 / RHYTHM 2 / MOTION 1 (crisp transitions on state changes, zero idle loops or decorative glow).
- **Accessibility:** Keyboard navigable (`Tab`, `Enter`, `Space`, `Escape`), visible focus rings, WCAG AA contrast in both Light and Dark themes.
