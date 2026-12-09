# fastshot-rs

Rust 版截图工具——**零外部 crate**（只用 std + 手写 Win32 FFI），离线可编译成独立 exe。

相比 Python 版新增的核心能力：
- **窗口锁定**：锁定目标窗口后，`window` 命令无需每次指定；窗口关闭重开后按标题自动重连
- **最小化也能截图**：最小化/被遮挡的窗口照样抓到真实内容，截完自动回到最小化
- **录屏**：`record` 命令录 MP4（H.264），支持全屏 / 区域 / 窗口，最小化窗口也能录（见下）

> 截图主功能仍然零依赖、独立 exe。**只有录屏命令依赖 ffmpeg**（自动查找，或用 `--ffmpeg` 指定）。

## 编译

```bash
cd fastshot-rs
cargo build --release          # 产出 target/release/fastshot-rs.exe
cargo test --release           # 14 个测试（6 单测 + 5 smoke + 3 性能回归）
```

无需联网、无需 `cargo fetch`——`Cargo.toml` 里没有任何 dependencies。

## 命令

| 命令 | 作用 |
|---|---|
| `screen [--all-monitors]` | 截主屏 / 整个虚拟桌面 |
| `region X Y W H` | 截指定矩形（虚拟桌面坐标） |
| `window` | 截窗口：优先用锁定窗口，否则前台窗口；可 `--title` / `--hwnd` 指定 |
| `record screen` | 录屏：主屏 / `--all-monitors` 整个虚拟桌面 |
| `record region X Y W H` | 录屏：指定矩形 |
| `record window` | 录屏：锁定窗口 / 前台窗口，可 `--title` / `--hwnd` 指定 |
| `lock [--title 关键字 \| --hwnd N]` | 锁定窗口（默认锁当前前台窗口） |
| `unlock` | 清除锁定 |
| `status` | 查看当前锁定状态（含是否已失效） |
| `windows` | 列出可见窗口（HWND + 标题 + 尺寸） |
| `info` | 屏幕/显示器信息 |
| `bench` | PNG 编码基准 |
| `version` | 版本 |

通用选项（screen/region/window）：
- `-o, --output PATH`：输出 PNG 路径
- `--clipboard`：同时复制到剪贴板（CF_DIB）
- `--alpha`：RGBA PNG
- `--no-restore`（window）：跳过"临时恢复激活"步骤（更快，但最小化窗口可能截到黑图）

## 录屏怎么用

```bash
# 录制 5 秒区域（定时停）
fastshot-rs record region 100 100 640 480 --seconds 5 -o clip.mp4
# 录制全屏，按 Q 或 Esc 手动停
fastshot-rs record screen --fps 30 -o screen.mp4
# 录制锁定的窗口（最小化也能录，录完自动回到最小化）
fastshot-rs lock --title "文件资源管理器"
fastshot-rs record window --seconds 10 -o window.mp4
```

录屏选项：
- `--fps N`：帧率，1–120，默认 20
- `--seconds N`：定时停止；不给则一直录到按 **Q / Esc**
- `-o, --output PATH`：输出 MP4 路径（默认 `fastshot_<时间戳>.mp4`）
- `--ffmpeg PATH`：显式指定 ffmpeg；不给则自动查找
- `--preset NAME`：libx264 preset，默认 `ultrafast`（录屏优先低开销）
- `--crf N`：画质，越小越好（18≈高质量，23≈默认，28≈省空间），默认 23
- `--title / --hwnd / --all-monitors`：与截图命令同义

**ffmpeg 自动查找顺序**：`--ffmpeg` 显式路径 → `PATH` 环境变量 → 常见安装位置（imageio_ffmpeg 的 binaries 目录、ComfyUI 内嵌 Python、scoop、winget、Python.org site-packages）。本机实测自动命中 ComfyUI 内嵌的 `ffmpeg-win-x86_64-v9.0.2.exe`。

**编码链路**：抓帧(BGRA) → RGB24 → 管道喂 ffmpeg → libx264 编码 H.264/MP4。帧率靠定时循环控制；写管道遇到 ffmpeg 提前退出会立即报错，不会静默产出坏文件。

## 窗口锁定怎么用

```bash
# 锁定一个窗口（两种都行）
fastshot-rs lock --title "文件资源管理器"
# 或锁定当前活动窗口
fastshot-rs lock

fastshot-rs status          # 查看锁定状态
fastshot-rs window -o a.png # 之后不带参数总是截锁定的窗口
fastshot-rs unlock          # 解锁
```

锁定状态存在 `%USERPROFILE%\.fastshot.lock.json`，记录 HWND + 标题。若目标程序重启导致 HWND 失效，`window`/`status` 会**自动按标题重新查找**并更新到新窗口。

## 最小化窗口为什么能截

普通 `PrintWindow` 对最小化窗口或 GPU/DWM 合成窗口（Chrome、Edge、资源管理器等）会返回全黑。fastshot 的策略：

1. 先试 `PrintWindow(PW_RENDERFULLCONTENT)` —— 最快，对传统 GDI 窗口有效
2. 若结果为黑图，临时 `ShowWindow(SW_RESTORE)` + `SetForegroundWindow` 把窗口恢复到顶层，等待 250ms 让 DWM 完成合成，再从屏幕 DC `BitBlt` 真实像素，最后 `ShowWindow(SW_MINIMIZE)` 还原最小化状态

代价：步骤 2 会让目标窗口**短暂闪现一下**并抢焦点。若不能接受，用 `--no-restore` 跳过（但最小化窗口可能截成黑图）。

## 技术要点

- **零第三方 crate**：`Cargo.toml` 无 dependencies，离线可编译
- **PNG 编码器自己写**：CRC32 + Adler32 + DEFLATE（LZ77 + 固定 Huffman），纯 std
- **DPI 感知**：启动时设 per-monitor DPI aware，高分屏坐标不偏移
- **BGRA→RGB**：直接索引赋值，无逐像素分配

## 构建与测试

```bash
cargo build --release          # 产物: target/release/fastshot-rs.exe
cargo test --release           # 14 个测试（6 单测 + 5 smoke + 3 性能回归）
```

## 平台

仅 Windows（GDI + DWM）。非 Windows 无法链接 user32/gdi32。

## 性能基准

内置可复现基准：`fastshot-rs bench [N]`（N=采样次数，默认 10）。分阶段测量截图管线，每档取 min / p50 / p95 秒，平滑调度抖动。

以下为实测（本机 2560×1440 单屏，N=20，release 构建，单位秒）：

| 分辨率 | grab 抓取 p50 | RGB 转换 p50 | PNG 编码 p50 | **端到端 p50** | PNG 体积（压缩率） |
|---|---|---|---|---|---|
| 640×480 | 0.0205 | 0.0003 | 0.0119 | **0.0325** | 34 KiB (3.9%) |
| 1280×720 | 0.0143 | 0.0010 | 0.0362 | **0.0510** | 139 KiB (5.2%) |
| 1920×1080 | 0.0343 | 0.0034 | 0.0801 | **0.1178** | 279 KiB (4.6%) |
| 2560×1440 | 0.0462 | 0.0061 | 0.1455 | **0.1988** | 571 KiB (5.3%) |

全屏抓取（2560×1440）p50 约 **0.05s**。压缩率 = PNG 体积 / 原始 RGB24 体积，越低说明手写 DEFLATE 压缩越有效（约压缩到原始的 4–5%）。

**读法**：
- 抓取（BitBlt+GetDIBits）随像素数增长，是抓屏固有开销
- BGRA→RGB 转换极快（切片赋值，C 级循环），可忽略
- PNG 编码是纯 CPU 的大头，但全程单遍压缩、无逐行 filter
- 数值受屏幕内容与机器负载影响，`p95` 一般比 `p50` 高 30–50%

**录屏效率**：640×480 @ 目标 20fps 实测录 5.03s 共 100 帧、平均 **19.9fps**，几乎零掉帧（ffmpeg 探测确认 20fps/h264/yuv420p）。高分辨率全屏录制的帧率瓶颈在 GDI 抓屏 + 软件编码——需要更高帧率可上 NVENC 硬件编码（未实现）。

**性能回归测试**：`tests/perf.rs` 有 3 个宽松阈值的测试（bench 输出完整性、采样数钳制、640×480 端到端 <5s），只拦截数量级级别的退化，不钉死具体耗时。

> 说明：以上是本机一次实测快照，非保证值；复现请用 `fastshot-rs bench 20`。

## 实测记录

- 全屏 2560×1440：461KB；手写 DEFLATE 流经标准 zlib 独立解码验证通过
- 最小化资源管理器截图：1918×1030，66 种颜色，内容完整（导航栏+文件+缩略图）
- 锁定 Edge 窗口：按标题锁定、status 显示 live、window 截到真实内容
- 剪贴板 CF_DIB 写入验证通过

### 录屏实测（ffmpeg 9.0.2 + libx264）

| 场景 | 分辨率 / 帧率 | 时长 | 产物 | 验证 |
|---|---|---|---|---|
| 区域 | 640×480 @ 12fps | 2.0s | 57KB | 抽帧为真实 WorkBuddy 界面，非黑屏 |
| 全屏 | 2560×1440 @ 12fps | 2.1s | 818KB | 抽帧画面完整 |
| 锁定窗口 | 1918×1030 @ 12fps | 2.1s | 531KB | 抽帧为真实资源管理器（修复了抓错窗口的 bug） |
| **最小化窗口** | 1918×1030 @ 12fps | 2.1s | 524KB | 录制前后 IsIconic 均为 1，抽帧内容完整 |

用 ffmpeg 独立探测：均确认 `h264 (Constrained Baseline) / yuv420p`、时长与帧率符合预期。

**踩坑**：窗口录制若只 `BringWindowToTop` 而不 `SetForegroundWindow`，Windows 前台锁定会让抓屏拿到盖在上面的其他窗口（实测抓错成 WorkBuddy 界面）→ 改为录制开始时无条件激活目标窗口到前台后修复。

**未做无人值守实测**：手动停止（按 Q / Esc）需要真人按键，代码逻辑已就位（轮询 `GetAsyncKeyState`），未做自动化点击验证。
