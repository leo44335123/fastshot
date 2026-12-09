# fastshot

一个**零第三方依赖**、秒开的 Windows 截图 CLI。核心用 `ctypes` 直接调 GDI `BitBlt`，PNG 用标准库 `zlib` 手写编码——不装 Pillow、不需要 numpy，裸 Python 即可运行。

## 为什么快

| 环节 | 做法 | 开销 |
|---|---|---|
| 抓屏 | 一次 `BitBlt` + 一次 `GetDIBits` | 一次显存到内存的拷贝 |
| BGRA→RGB | 切片步长赋值 `rgb[0::3]=bgra[2::4]` | C 级循环，无 Python 逐像素 |
| PNG 编码 | zlib 单遍压缩，filter=0 | 无逐行 filter 计算 |
| 启动 | 纯标准库，无原生扩展加载 | 忽略不计 |

## 运行

```bash
# 无需安装，从项目根目录用 PYTHONPATH 指向 src
PYTHONPATH=src python -m fastshot.cli --help

# 或安装为命令
pip install -e .
fastshot screen
```

## 命令

| 命令 | 作用 |
|---|---|
| `screen [--all-monitors]` | 截主屏 / 整个虚拟桌面（多显示器拼图） |
| `region X Y W H` | 截指定矩形（虚拟桌面坐标） |
| `select` | 鼠标拖拽框选（Esc/q 取消） |
| `window [--title 关键字] [--method printwindow\|screen]` | 截可见窗口 |
| `windows [--json]` | 列出可见窗口标题与句柄 |
| `info` | 打印屏幕/显示器几何信息，不截图 |
| `bench [-n 次数]` | PNG 编码基准 |
| `version` | 版本号 |

## 通用选项

- `-o, --output PATH`：输出 PNG 路径（默认 `fastshot_<时间戳>.png`）
- `--clipboard`：同时把图片放到剪贴板（CF_DIB，可直接粘贴到微信/画板）
- `--alpha`：输出带不透明 alpha 通道的 RGBA PNG
- `--compress 0-9`：zlib 压缩级别（默认 6；设 1 更快）

## 示例

```bash
PYTHONPATH=src python -m fastshot.cli screen -o C:\shots\desk.png
PYTHONPATH=src python -m fastshot.cli region 0 0 800 600 --compress 1
PYTHONPATH=src python -m fastshot.cli select --clipboard
PYTHONPATH=src python -m fastshot.cli window --title Chrome -o chrome.png
PYTHONPATH=src python -m fastshot.cli info
```

## 平台

当前版本仅实现 Windows GDI 后端。非 Windows 调用截图会明确报错，不返回空白图。macOS（Quartz）/ Linux（X11/Wayland）后端留作后续扩展。

## 测试

```bash
PYTHONPATH=src python -m unittest discover -s tests -v
```
