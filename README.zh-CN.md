# HandaDesk

[English](README.md) | [日本語](README.ja.md) | **简体中文**

**面向电子制作与 PCB 设计（KiCad 等）的离线优先 Windows 桌面伴侣工具 —— 单一原生可执行文件集成 5 大电路计算器、实时矢量原理图与本地 BOM 匹配导出。**

基于 **Rust + GPUI 0.3.0** 构建，无需外部运行时，Windows 10/11 (x64) 即开即用。

![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?style=flat-square)
![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20GPUI%200.3.0-orange?style=flat-square)
![Version](https://img.shields.io/badge/Version-v0.1.0-2ea44f?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-blue?style=flat-square)

---

![HandaDesk 分压计算与实时原理图](docs/screenshots/divider-ja.png)

## 核心功能

### 1. 五大实时电路计算工具（正算 / 反算 + SI 词头）
支持标准 SI 词头（`p / n / u(µ) / m / k / M / G`）与电子元件简写（`4k7`, `2u2`, `100n`, `4R7`）：
- **电阻分压 & LED 限流电阻**：支持 `Vout / R1 / R2` 正反算、功耗与推荐额定功率（1/16W–10W）、串联 LED 数量与最接近 E24 标称阻值。
- **RC / LC 滤波与谐振**：LPF/HPF 截止频率 `fc`、时间常数 `τ`/`5τ`、LC 谐振频率 `f0`、特性阻抗 `Z0` 与感抗/容抗 `XL`/`XC`。
- **PCB 走线宽度（IPC-2221）**：根据外层/内层、电流、允许温升 `ΔT` 与铜厚（`0.5oz`–`3oz`）计算走线宽度（`mm`/`mil`）、直流电阻、压降与发热功耗。
- **运放增益与电阻计算**：同相、反相、差分放大电路正反算，内置**电源轨（`V+`/`V-`）饱和削波检测与警告**。
- **E 系列最优阻值查找器（E12 / E24 / E96）**：列出单颗、双电阻串联、双电阻并联及分压比/阻值比 Top 12 组合与误差（%），支持从其他计算器一键跳转。

### 2. 实时矢量原理图预览
- 使用 GPUI 原生矢量画布实时绘制电路拓扑、计算结果、饱和警告与 PCB 走线截面图，随输入即时刷新。

### 3. 完全本地化的 BOM 匹配与采购导出（KiCad / JLCPCB / 秋月电子 / LCSC）
- **BOM 导入**：支持拖拽、快捷键 `Ctrl+O`、命令行参数及资源管理器「发送到 (SendTo)」快速打开 KiCad/通用 CSV/TSV。
- **本地库存与单价数据库**：保存于 `%APPDATA%\HandaDesk\inventory.json`，支持实时搜索、`-1`/`+1`/`+10` 快捷增减库存、秋月编码、LCSC 编号与 JPY/USD 单价管理。
- **缺料统计与导出**：按 1×/5×/10× 拼板数量自动高亮缺料与未登记器件，本地导出 **JLCPCB PCBA**、**秋月电子**与 **LCSC** 采购 CSV。

### 4. 统一 UX 与 SHA-256 校验自更新
- **`Ctrl+K` 命令面板**、内置 3 秒上手示例 KiCad BOM、日语 / 英语界面与暗色 / 亮色主题切换。
- **SHA-256 校验一键更新（标准版）**：启动时每日一次后台检查 GitHub Releases（`dekunocode/HandaDesk`，可在设置中开关），支持手动检查与 SHA-256 校验后自动替换重启（失败自动回滚）。
- **纯离线构建（`--features offline`）**：编译期彻底移除更新器、WinHTTP 网络调用与所有外部 URL（`CompanyName = "Local Tools"`）。

## 界面截图

| 运放饱和检测与实时原理图 | E 系列最优阻值查找器（E12/E24/E96） |
|---|---|
| ![运放](docs/screenshots/opamp-clip-ja.png) | ![E系列](docs/screenshots/eseries-ja.png) |

| 本地 BOM 自动匹配与采购导出 | 设置与软件更新（GitHub Releases） |
|---|---|
| ![BOM 匹配](docs/screenshots/bom-matcher-ja.png) | ![设置与更新](docs/screenshots/settings-updater-ja.png) |

## 构建与测试

```powershell
# 运行单元测试与 Clippy（标准版 & 离线版）
cargo test
cargo test --features offline
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features offline -- -D warnings

# 发布构建
cargo build --release
cargo build --release --features offline
```

## 许可证

MIT License — 详见 [LICENSE](LICENSE)。
