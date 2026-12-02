# Development

Contributor notes: stack, build, verification, and release targets.

## Tech Stack

| Layer | Technology |
| :--- | :--- |
| Language | Rust (Edition 2021) |
| Async Runtime | Tokio + Futures |
| Terminal UI | Ratatui 0.26 + Crossterm 0.27 |
| Embedded PTY | `portable-pty` 0.9 + `vt100` 0.16 |
| Self Updater | `self_update` 0.39 (rustls) |
| Clipboard & PNG | `arboard` + `image` |
| Serialization | `serde` + `toml` + `serde_json` |
| HTTP / TLS | `reqwest` (rustls) |

## Build and Run

Prerequisite: Rust toolchain (`rustc` and `cargo`).

```powershell
.\project_details\playbooks\build_binaries.ps1 -Profile all
.\target\release\code-spog.exe
# or launch via the short binary alias:
.\target\release\spog.exe
# or open any directory directly:
spog .
```

## Verify Hygiene, Tests, and Dual Binary Parity

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
.\project_details\playbooks\verify_binaries.ps1 -Profile all
```

## Release Targets (5 Target Matrix)

Aligned with `code-scaffold`, GitHub Actions compiles both `code-spog` and `spog` binaries plus an OTA update payload across all five target platforms:

| Platform | Target Triple | Archive Asset | OTA Payload |
| :--- | :--- | :--- | :--- |
| Windows x64 | `x86_64-pc-windows-msvc` | `code-spog-windows-x64.zip` | `ota-payload-windows-x64.zip` |
| Windows ARM64 | `aarch64-pc-windows-msvc` | `code-spog-windows-arm64.zip` | `ota-payload-windows-arm64.zip` |
| macOS Apple Silicon | `aarch64-apple-darwin` | `code-spog-macos-arm64.tar.gz` | `ota-payload-macos-arm64.tar.gz` |
| Linux x64 | `x86_64-unknown-linux-gnu` | `code-spog-linux-x64.tar.gz` | `ota-payload-linux-x64.tar.gz` |
| Linux ARM64 | `aarch64-unknown-linux-gnu` | `code-spog-linux-arm64.tar.gz` | `ota-payload-linux-arm64.tar.gz` |

## Installed Agent Skills

* `a2a`
* `a2ui`
* `braille-animations`
* `changelog-plus`
* `github`
* `mcp-generator`
* `open-design`
* `playwright`
* `privacy-policy`
* `ratatui`
* `seo-geo-aeo-auditor`
* `skeleton`
* `tasty`
* `telegram`
* `trackio`
* `tui-tools`
* `website-deploy-linux`
