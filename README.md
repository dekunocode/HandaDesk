# CircuitBench

**CircuitBench** は、電子工作・基板設計（KiCad 10 等）の現場でオフライン環境でも即座に回路定数計算と部品発注準備（BOM 突合・変換）を完結できる、Rust + GPUI 0.3.0 製の Windows 単一実行ファイル（`.exe`）デスクトップアプリです。

## 主な機能（v0.1 MVP）

1. **回路計算 5 ツール**（即時再計算・順算/逆算・SI 接頭辞 `p/n/u/m/k/M/G` および `4k7` / `2u2` 短縮記法対応）
   - **抵抗分圧 & LED 制限抵抗**: `Vin/Vout/R1/R2` 順逆算、消費電力・推奨定格（1/16W〜10W）、LED `Vf/If` 制限抵抗＋最寄 E24 提示
   - **RC / LC フィルタ & 共振**: LPF/HPF 遮断周波数 `fc`・時定数 `τ`、LC 共振周波数 `f0`・`Z0`・`XL/XC`
   - **PCB トレース幅（IPC-2221）**: 外層/内層・電流・温度上昇・銅箔厚（oz）から必要幅（mm/mil）・導体抵抗・電圧降下・発熱を算出
   - **オペアンプ定数計算**: 非反転・反転・差動増幅のゲイン/抵抗比順逆算、電源レール（`V+`/`V-`）飽和チェック
   - **E 系列最適値ファインダー（E12 / E24 / E96）**: 単体・直列 2 本・並列 2 本・分圧比/抵抗比の Top 12 候補＆誤差表示（各計算ツールからワンクリック連携）
2. **ライブ簡易回路図プレビュー**: 入力に即追従する GPUI ベクタ回路図
3. **完全ローカル BOM 支援**:
   - KiCad / 汎用 BOM CSV のドラッグ＆ドロップ・ファイル選択・引数起動・SendTo 対応
   - ローカル在庫・単価 DB（`%APPDATA%\CircuitBench\inventory.json`）との自動突合、不足数・概算金額（JPY/USD）・未登録行ハイライト
   - JLCPCB PCBA / 秋月電子 / LCSC 発注用 CSV 出力
4. **シリーズ共通 UX (`deku-ux-kit`)**:
   - `Ctrl+K` コマンドパレット、初回 3 秒サンプル KiCad BOM 試用、Explorer「送る (SendTo)」登録、JA/EN・Dark/Light 切替、`--features offline` ステルスビルド対応

## ビルド・テスト

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
cargo build --release --features offline
```
