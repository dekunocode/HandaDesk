# HandaDesk

**English** | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

**Offline-first Windows electronics design companion — circuit calculators, live vector schematics, and local KiCad BOM matching in a single native executable.**

Built with **Rust + GPUI 0.3.0**. No external runtime, no cloud account, and instant startup on Windows 10/11 (x64).

![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?style=flat-square)
![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20GPUI%200.3.0-orange?style=flat-square)
![Version](https://img.shields.io/badge/Version-v0.1.0-2ea44f?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-blue?style=flat-square)

---

![HandaDesk Voltage Divider & Live Schematic](docs/screenshots/divider-ja.png)

## Key Features

### 1. Five Instant Circuit Calculators (Forward & Reverse + SI Prefixes)
Supports SI prefixes (`p`, `n`, `u`/`µ`, `m`, `k`, `M`, `G`) and component shorthand (`4k7`, `2u2`, `100n`, `4R7`) with real-time recalculation:
- **Voltage Divider & LED Current-Limiting Resistor**: Solve `Vout`, `R1`, or `R2` with current, power dissipation, recommended wattage rating (`1/16W`–`10W` at 50% derating), LED series count, and nearest E24 standard resistor.
- **RC / LC Filter & Resonance**: RC Low-Pass / High-Pass cutoff `fc`, time constant `τ` / `5τ`, LC resonance `f0`, characteristic impedance `Z0`, and `XL`/`XC` reactance with reverse solve.
- **PCB Trace Width (IPC-2221)**: External & internal layer trace width (`mm` / `mil`), copper weight (`0.5oz`–`3oz`), trace resistance, voltage drop, and heat dissipation.
- **Op-Amp Gain & Resistor Calculator**: Non-inverting, inverting, and differential topologies with forward/reverse solve and **supply rail (`V+`/`V-`) saturation clipping check**.
- **E-Series Optimal Value Finder (E12 / E24 / E96)**: Top 12 single, 2-resistor series, 2-resistor parallel, divider ratio, and direct ratio candidates with `%` error — one-click handoff from calculators 1–4.

### 2. Live Vector Schematic Preview
- Every calculator renders a real-time schematic diagram (component topology, calculated values, saturation alert, PCB trace cross-section) via native GPUI vector canvas.

### 3. 100% Local BOM Matching & Order Export (KiCad / JLCPCB / Akizuki / LCSC)
- **Import**: Drag & drop, `Ctrl+O`, CLI argument launch, or Explorer **"Send to"** (`SendTo`) integration for KiCad and generic BOM CSV/TSV files.
- **Local Inventory & Price DB**: Persisted in `%APPDATA%\HandaDesk\inventory.json` with instant search, inline `-1`/`+1`/`+10` stock adjustments, Akizuki codes, LCSC `#`, and JPY/USD unit prices.
- **Shortage & Cost Summary**: Highlights shortages and unregistered parts with JPY/USD estimates for 1×/5×/10× board builds.
- **Order CSV Export**: Export **JLCPCB PCBA** (`Comment,Designator,Footprint,LCSC Part #`), **Akizuki Denshi**, and **LCSC** order sheets locally.

### 4. Ergonomic UX & Safe Updates
- **`Ctrl+K` Command Palette**, built-in 3-second sample KiCad BOM, Japanese / English UI, Dark / Light themes.
- **SHA-256 Verified Self-Update** (standard build): Once-per-day background check against GitHub Releases (`dekunocode/HandaDesk`, toggleable in Settings), manual check, and one-click SHA-256 verified update with automatic rollback.
- **Strict Offline Build (`--features offline`)**: Compiles out all WinHTTP / updater / external URL code (`CompanyName = "Local Tools"`).

## Screenshots

| Op-Amp Saturation Check & Live Schematic | E-Series Optimal Finder (E12/E24/E96) |
|---|---|
| ![Op-Amp](docs/screenshots/opamp-clip-ja.png) | ![E-Series](docs/screenshots/eseries-ja.png) |

| Local BOM Matcher & Order Export | Settings & GitHub Releases Updater |
|---|---|
| ![BOM Matcher](docs/screenshots/bom-matcher-ja.png) | ![Settings](docs/screenshots/settings-updater-ja.png) |

## Build & Test

```powershell
# Run unit tests & clippy (standard + offline)
cargo test
cargo test --features offline
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features offline -- -D warnings

# Release builds
cargo build --release
cargo build --release --features offline
```

## License

MIT License — see [LICENSE](LICENSE).
