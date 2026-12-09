# fastshot

高效率截图 / 录屏工具集，包含两个**零第三方依赖**的独立实现：

| | [fastshot](fastshot/) (Python) | [fastshot-rs](fastshot-rs/) (Rust) |
|---|---|---|
| 依赖 | 纯标准库，无 pip 包 | 无外部 crate，离线可编译成独立 exe |
| 截图 | GDI 抓屏 + tkinter 框选 | GDI / PrintWindow + 窗口锁定 + 最小化窗口截图 |
| 录屏 | 无 | 有（`record` 命令，H.264/MP4） |
| 分发 | Python 源码 | 单个 `.exe` |

两者都自己手写 PNG 编码器（zlib / DEFLATE），抓屏只用一次位图拷贝，主打秒开、低开销。**仅支持 Windows**（GDI + DWM）。

> 截图主功能两个版本都零依赖；**只有 Rust 版的录屏命令依赖 ffmpeg**（可自动查找或用 `--ffmpeg` 指定）。

## 快速开始

### Rust 版（推荐，功能最全）

```bash
cd fastshot-rs
cargo build --release          # 产出 target/release/fastshot-rs.exe
fastshot-rs.exe screen                      # 全屏截图
fastshot-rs.exe lock --title "文件资源管理器"  # 锁定窗口
fastshot-rs.exe window -o a.png             # 截锁定窗口（最小化也能截）
fastshot-rs.exe record screen --fps 30 -o screen.mp4   # 录屏，按 Q/Esc 停
fastshot-rs.exe bench 20                 # 性能基准（多分辨率、分阶段计时）
```

### Python 版

```bash
cd fastshot
PYTHONPATH=src python -m fastshot.cli screen
```

## 能力一览

- **全屏 / 区域 / 窗口 / 框选**截图，支持多显示器、剪贴板（CF_DIB）、DPI 感知
- **窗口锁定**：按标题或 HWND 锁定，程序重启后按标题自动重连
- **最小化窗口截图**：对 GPU/DWM 窗口（Edge、资源管理器等）也能抓到真实内容
- **录屏（仅 Rust 版）**：全屏 / 区域 / 窗口三种范围，定时或按 Q/Esc 停止，最小化窗口也能录

## 文档

- [fastshot README](fastshot/README.md) — Python 版完整用法
- [fastshot-rs README](fastshot-rs/README.md) — Rust 版命令、录屏、窗口锁定与实现细节

## 平台

仅 Windows（依赖 user32 / gdi32 / DWM）。非 Windows 平台无法编译运行。
