# HandaDesk

[English](README.md) | **日本語** | [简体中文](README.zh-CN.md)

**電子工作・基板設計（KiCad 等）の現場で、オフライン環境でも即座に回路定数計算と部品発注準備（BOM 突合・CSV 変換）を完結できる Windows ネイティブデスクトップアプリ。**

**Rust + GPUI 0.3.0** で構築された外部ランタイム不要の単一実行ファイル（`handadesk.exe`）です。

![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?style=flat-square)
![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20GPUI%200.3.0-orange?style=flat-square)
![Version](https://img.shields.io/badge/Version-v0.1.0-2ea44f?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-blue?style=flat-square)

---

![HandaDesk 抵抗分圧＆ライブ簡易回路図（ダークテーマ・日本語 UI）](docs/screenshots/divider-ja.png)

## 主な特徴

### 1. 回路計算 5 ツール（即時再計算・順算/逆算・SI 接頭辞対応）
`p / n / u(µ) / m / k / M / G` および電子工作の短縮記法（`4k7`, `2u2`, `100n`, `4R7`）に対応：
- **抵抗分圧 & LED 制限抵抗**: `Vin / Vout / R1 / R2` の順逆算、消費電力と推奨定格（1/16W〜10W・余裕率表示）、直列 LED 本数・最寄 E24 抵抗値と実電流を算出。
- **RC / LC フィルタ & 共振**: LPF/HPF 遮断周波数 `fc`・時定数 `τ`/`5τ`、LC 共振周波数 `f0`・特性インピーダンス `Z0`・リアクタンス `XL`/`XC` の順逆算。
- **PCB トレース幅（IPC-2221）**: 外層/内層・電流・許容温度上昇 `ΔT`・銅箔厚（`0.5oz`〜`3oz`）から必要幅（`mm`/`mil`）・導体抵抗・電圧降下・発熱を算出。
- **オペアンプ定数計算**: 非反転・反転・差動増幅のゲイン/抵抗比順逆算＋**電源レール（`V+`/`V-`）飽和チェック＆クリップ警告**。
- **E 系列最適値ファインダー（E12 / E24 / E96）**: 単体・直列 2 本・並列 2 本・分圧比・抵抗比の最良候補 Top 12 と誤差（%）を表示。他の計算ツールからワンクリック連携可能。

### 2. ライブ簡易回路図プレビュー
- 各計算ツールの回路トポロジ・定数・出力値・飽和警告・PCB 断面図を GPUI ベクタキャンバスで入力に即追従して描画。

### 3. 完全ローカル BOM 支援（KiCad / JLCPCB / 秋月電子 / LCSC）
- **BOM 取込**: KiCad BOM CSV／汎用 CSV・TSV のドラッグ＆ドロップ、`Ctrl+O`、CLI 引数起動、エクスプローラー「送る (SendTo)」連携に対応。
- **ローカル在庫・単価 DB**: `%APPDATA%\HandaDesk\inventory.json` に UTF-8 JSON で永続保存。インクリメンタル検索、`-1`/`+1`/`+10` 在庫増減、秋月通販コード・LCSC 番号・JPY/USD 単価を管理。
- **自動突合＆集計**: 基板枚数（1× / 5× / 10×）に応じた不足数・概算金額（円 / USD）・未登録行をハイライト表示。
- **発注リスト CSV 出力**: **JLCPCB PCBA**（`Comment,Designator,Footprint,LCSC Part #`）、**秋月電子**、**LCSC** 用の発注 CSV をローカル生成。

### 4. シリーズ共通 UX ＆ 安全な自己更新
- **`Ctrl+K` コマンドパレット**、初回 3 秒で試せる内蔵サンプル KiCad BOM、日本語 / 英語 UI 切替、Dark / Light テーマ切替。
- **SHA-256 検証付き自己更新（通常版）**: 起動時 1 日 1 回のバックグラウンド更新確認（設定から ON/OFF 可）＋手動確認＋GitHub Releases（`dekunocode/HandaDesk`）からの SHA-256 チェックサム検証付きワンクリック更新（失敗時ロールバック対応）。
- **完全オフラインビルド（`--features offline`）**: 更新機能・WinHTTP 通信・外部通販検索 URL をコンパイル時に完全除外（`CompanyName = "Local Tools"`）。

## スクリーンショット

| オペアンプ飽和チェック＆ライブ回路図 | E 系列最適値ファインダー（E12/E24/E96） |
|---|---|
| ![オペアンプ](docs/screenshots/opamp-clip-ja.png) | ![E系列](docs/screenshots/eseries-ja.png) |

| BOM 自動突合＆発注 CSV 出力 | 設定＆ソフトウェア更新（GitHub Releases） |
|---|---|
| ![BOM 突合](docs/screenshots/bom-matcher-ja.png) | ![設定・更新](docs/screenshots/settings-updater-ja.png) |

## ビルド・テスト

```powershell
# 単体テスト & Clippy（通常版・offline 版）
cargo test
cargo test --features offline
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features offline -- -D warnings

# リリースビルド
cargo build --release
cargo build --release --features offline
```

## ライセンス

MIT License — 詳細は [LICENSE](LICENSE) を参照してください。
