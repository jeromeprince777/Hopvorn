# Contributing to Hopvorn

Contributions to Hopvorn are welcome.

## Development Setup

1. Install **Rust** (`stable`), **Node.js 20+**, and **7-Zip**.
2. Clone the repository and fetch the verified OpenVPN, TAP-Windows6, and WinTun runtime binaries:
   ```powershell
   .\scripts\setup.ps1
   ```
3. Install frontend dependencies:
   ```powershell
   npm ci
   ```

## Running Checks Locally

- **Frontend:** `npx tsc --noEmit` and `npm run build`
- **Rust:** `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- **Python companion CLI:** `cd python && pip install -e ".[dev]" && pytest -v`

## Pull Request Process

1. Open or reference a GitHub issue describing the change.
2. Create a dedicated feature or fix branch from `main`.
3. Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `ci:`, `chore:`).
4. Ensure all CI and security checks pass before requesting merge.
