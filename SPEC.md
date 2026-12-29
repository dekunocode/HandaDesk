# 電子工作オフライン設計コンパニオン（HandaDesk）SPEC

## 1. 目的・対象ユーザー
- **目的**: 電子工作・基板設計（KiCad 10 等）の現場で、オフライン環境でも即座に回路定数計算と部品発注準備（BOM 突合・変換）を完結できる Windows デスクトップアプリを提供する。
- **対象ユーザー**: 電子工作・回路設計を行う個人開発者・ハードウェアエンジニア（公開配布前提）。
- **位置づけ**: 既存シリーズ（`WireBench` / `KasaneDiff` / `MieruTok` 等）に連なる独立単一 exe アプリ。正式名称は `HandaDesk`（バイナリ名 `handadesk.exe`、GitHub Releases: `dekunocode/HandaDesk`）。

## 2. MVP スコープ（v0.1 でやること）
### A. 回路計算 5 ツール（即時再計算・順算/逆算・共通 SI 接頭辞 `p/n/u/m/k/M/G` 対応）
1. **抵抗分圧 & LED 制限抵抗**: `Vin/Vout/R1/R2` の順算・逆算、消費電力と定格余裕（1/8W・1/4W 等）表示、LED `Vf/If` からの制限抵抗・電力算出。
2. **RC / LC フィルタ & 共振**: LPF/HPF 遮断周波数 `fc`・時定数 `τ`、LC 共振周波数 `f0`・リアクタンス `XL/XC`、目標周波数からの定数逆算。
3. **PCB トレース幅（IPC-2221）**: 電流・温度上昇・銅箔厚（1oz/2oz 等）・外層/内層から必要幅（mm/mil）・導体抵抗・電圧降下・発熱を算出。
4. **オペアンプ定数計算**: 非反転増幅・反転増幅・差動増幅のゲイン／抵抗比の順算・逆算（電源電圧に対する飽和チェック付き）。
5. **E 系列最適値ファインダー（E12 / E24 / E96）**: 目標抵抗値・目標比に対する単体・直列 2 本・並列 2 本の最良組合せ Top N と誤差（%）を一覧表示。各計算ツールからワンクリックで連携可能。

### B. ライブ簡易回路図プレビュー
- 各計算ツールの回路トポロジと現在の定数・計算値を GPUI Canvas/SVG でリアルタイム描画（入力変更に即追従）。

### C. 完全ローカル BOM 支援（秋月電子 / LCSC / JLCPCB）
- **BOM 取込**: KiCad BOM CSV／汎用 CSV のドラッグ＆ドロップまたはファイル選択取込（Designator・Value・Footprint・Qty・型番を自動マッピング）。
- **ローカル在庫・単価 DB**: 手持ち在庫数・単価・秋月通販コード・LCSC 番号（`Cxxxxx`）・メモをローカル JSON に保存・検索・編集。
- **自動突合＆集計**: 取込 BOM と在庫 DB を照合し、不足数・概算合計金額（円/USD）・型番未登録行をハイライト表示。
- **発注リスト出力**: JLCPCB PCBA 形式 CSV（`Comment,Designator,Footprint,LCSC Part #`）および秋月・LCSC 発注用 CSV を出力。通販検索 URL コピー対応（`offline` ビルドでは外部 URL 生成を除外）。

### D. シリーズ共通 UX・配布要件
- `deku-ux-kit` 準拠（`C:\Users\makab\OneDrive\ドキュメント\Program\Oripix\docs\deku-ux-kit-spec.md` 参照）：`Ctrl+K` コマンドパレット、初回 3 秒サンプル試用（代表回路プリセット＋サンプル KiCad BOM 内蔵）、BOM CSV の引数起動・SendTo 登録対応。
- 日本語／英語 UI 切替、ライト／ダークテーマ、計算結果のワンクリックコピー。
- `--features offline`（完全オフライン・ステルスビルド：`CompanyName = "Local Tools"`、外部 URL・更新チェック関連をコンパイル除外）に対応。

## 3. Non-Goals（v0.1 でやらないこと）
- `AkizukiPartsBuilder` の YAML → KiCad 10 Symbol/Footprint/STEP 生成 GUI（v0.2 以降で別タブまたは連携検討）。
- インターネット通信による秋月電子・LCSC からの価格・在庫スクレイピングや外部 API 取得。
- SPICE 過渡解析・本格ボード線図シミュレーション。
- GitHub 公開リポジトリ作成・リリース・自動更新の本番エンドポイント確定（正式名決定後に実施）。

## 4. UI / UX・主要フロー
- **レイアウト**: 左サイドバー（計算 5 ツール / BOM 突合・出力 / ローカル在庫 DB）＋右メイン領域（入力フォーム・計算結果カード・E 系列候補表・簡易回路図プレビュー）。
- **主要フロー**:
  1. 起動 → サイドバーまたは `Ctrl+K` でツール選択 → 数値またはプリセット入力 → 即時計算＆簡易回路図更新 → E 系列最適値を選んでコピー。
  2. BOM 画面へ KiCad CSV をドロップ（またはサンプル読込）→ 在庫 DB と自動突合 → 不足部品確認 → JLCPCB / 秋月 / LCSC 用 CSV を出力。

## 5. 技術方針・制約
- **スタック**: Rust + GPUI 0.3.0（単一 exe・外部ランタイム不要・完全オフライン動作）。
- **配置パス**: `C:\Users\makab\OneDrive\ドキュメント\Program\HandaDesk`（`src/app_meta.rs` にアプリ名・メタデータを集約）。
- **設計制約**:
  - `gpui-windows-dev` 規約を厳守（`rfd::AsyncFileDialog`、UTF-8 `.rc`、RefCell 再入防止、`.occlude()` モーダル保護）。
  - 回路計算エンジン・SI パーサ・E 系列探索・BOM パーサ/突合は UI 非依存の純粋 Rust モジュールに分離し、高い単体テスト網羅率を確保。
  - ローカル設定・在庫 DB は `%APPDATA%\HandaDesk\` に UTF-8 JSON で保存（通常版のみ GitHub Releases 更新チェック対応、`--features offline` では完全オフライン・ネットワーク処理コンパイル除外）。

## 6. 完了条件（Acceptance Criteria）
- `cargo test`：回路計算 5 種・SI パーサ・E 系列探索・BOM CSV 突合/出力のユニットテスト全通過。
- `cargo clippy --all-targets` 警告ゼロ、通常リリースビルドおよび `cargo build --release --features offline` の両方が成功。
- `windows-app-qa` 実機 QA 完了：`VS_VERSION_INFO` 文字化けなし、`offline` 版の `CompanyName = "Local Tools"` 確認、実機 GUI での全 5 計算ツール・簡易回路図・BOM サンプル読込・CSV 出力・`Ctrl+K` 動作・スクリーンショット目視確認。
- `ponytail-review` 基準で冗長設計・デッドコードがないことを確認済み。
- リポジトリ直下に本 `SPEC.md` を配置し、ローカル Git 初期コミットまで完了（`git push`・GitHub 作成は行わない）。
