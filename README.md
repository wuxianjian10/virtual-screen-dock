# 虚拟屏托管 · Virtual Screen Dock

给 Windows 造一块 **1920×1080 的虚拟显示器**，把任意窗口（典型场景：mpv 播放器、直播推流用的挂机页面）一键搬过去并锁死，不占物理屏幕、不会被最小化，方便 OBS 做窗口采集。

Rust + egui 自绘 Fluent 风格界面，**单文件绿色版**：一个 exe 拷过去双击就能跑，内嵌已签名的 IddCx 虚拟显示驱动。

![截图](docs/screenshot.jpg)

## 特性

- **一块虚拟屏**：1920×1080 @60Hz，自动排在主屏右侧。分辨率被驱动配置硬锁成只有这一个模式，不会冒出 2560×1440 / 3840×2160 之类的高分选项。
- **窗口列表**：枚举当前所有可见窗口（标题 / 进程名 / 窗口类），支持按标题或进程名筛选，1.5 秒自动刷新。
- **一键搬运 + 锁死**：点「移到虚拟屏」，窗口被搬到虚拟屏、去掉边框、铺满 1920×1080，之后你手动拖动、点最小化都会被 200ms 轮询拉回原位。
- **虚拟屏实时预览**：右侧用 BitBlt 抓虚拟屏画面，确认内容对了再去 OBS 采集，不用切屏。
- **托盘常驻**：左键点图标回主界面，右键菜单「显示主界面 / 打开·关闭虚拟屏 / 全部召回主屏 / 退出」。
- **退出即关屏**：点「退出」或窗口 ×，先解除所有锁定、把窗口放回原处，再把虚拟屏从显示拓扑里摘掉，然后退出 —— 人走了，屏不留。下次启动只要驱动还在，自动把虚拟屏开回来。
- **不需要管理员**（装完驱动之后）：开屏 / 关屏走 `SetDisplayConfig` 改显示拓扑，不改驱动、不重装设备。

## 支持系统

Windows 10 1903+ / Windows 11，x64。

不需要 .NET、不需要 VC++ 运行库、不需要安装任何东西，只有一个 exe。

## 用法

1. 双击 `虚拟屏托管.exe`。
2. 首次在这台电脑运行，顶部会显示「未检测到虚拟显示器」，点右上角 **「一键安装虚拟屏」**，UAC 点「是」，等 5~20 秒，虚拟屏出现。
   （驱动是系统级的，装一次以后开机就在，只是第一次要过一次 UAC。）
3. 在窗口列表里找到目标窗口，点该行的 **「移到虚拟屏」**。
4. 底部三个开关对之后锁定的窗口生效：
   - 无边框铺满 —— 去掉标题栏，铺满 1920×1080（mpv 推荐开）
   - 隐藏任务栏按钮 —— 虚拟屏上的窗口不在任务栏留按钮
   - 禁止最小化 —— 被最小化时自动恢复
5. **「召回主屏」/「全部召回」** 还原窗口原来的位置和样式。

### 托盘

启动后通知区域有图标（Win10 默认收进 `^` 溢出区，拖到任务栏上就常显）。左键 = 显示主界面；右键 = 菜单。

### 退出

- 「托盘」按钮 → 只收进托盘，后台继续锁定窗口。
- 「退出」按钮 / 窗口 × → 解除锁定、还原窗口、关掉虚拟屏、退出进程。

## 命令行

```text
vddock.exe                     正常启动
vddock.exe --lock "mpv"        启动时自动锁定标题含 "mpv" 的第一个窗口
vddock.exe --install-driver    只装驱动（需要管理员，无界面）
vddock.exe --restart-vdd       重启虚拟显示设备（需要管理员）
```

## 自己编译

```powershell
cargo build --release
# 产物：target\release\vddock.exe
```

需要 Rust stable + MSVC 工具链（`rustup default stable-x86_64-pc-windows-msvc`）。

## 自动构建

`.github/workflows/build.yml`：推 tag（`v1.0.0` 之类）或在 Actions 页面手动触发，会在 `windows-latest` 上编译并把 `vddock.exe` 作为 Release 附件发布；普通 push 只上传 artifact。

## OBS 采集建议

- 来源 →「窗口采集」→ 窗口选 mpv
- 采集方式选 **「Windows 10/11 图形捕获（Windows Graphics Capture）」**，Auto 在部分机器上会退化成 BitBlt，导致黑屏或丢帧
- mpv 建议参数：`mpv --no-config --no-border --ontop=no 文件`
- 采集到黑屏时，把播放器输出换成 `--vo=gpu` 或 `--vo=gpu-next`

## 文件位置

| 用途 | 路径 |
| --- | --- |
| 驱动分辨率配置 | `C:\VirtualDisplayDriver\vdd_settings.xml` |
| 运行日志 | `C:\ProgramData\VirtualScreenDock\log.txt` |
| 驱动缓存 | `C:\ProgramData\VirtualScreenDock\driver\` |

## 卸载

1. 关掉本程序
2. 管理员 CMD：
   ```cmd
   pnputil /enum-drivers | findstr /i mtt
   pnputil /delete-driver oemNN.inf /uninstall /force
   ```
3. 删除 `C:\VirtualDisplayDriver` 和 `C:\ProgramData\VirtualScreenDock`

## 实现要点

- 界面：`eframe` / `egui`（自绘 Fluent 风格，深色/浅色跟随系统）。真正的 WinUI 3 依赖 Windows App SDK 运行库，做不到「单文件拷过去就能跑」，所以选了视觉接近、零依赖的方案。
- 虚拟显示器：内嵌 [Virtual Display Driver](https://github.com/VirtualDisplay/Virtual-Display-Driver)（MTT，IddCx，已签名）驱动包；首次运行由程序自身以管理员身份解压并用 SetupAPI 建 `ROOT\MttVDD` 设备节点、安装 INF，幂等。
- 关屏：`SetDisplayConfig` 把该 target 的 path 置为非 ACTIVE 并提交（`SDC_USE_SUPPLIED_DISPLAY_CONFIG|SDC_APPLY`），显示器立刻从桌面消失。
- 开屏：`SetDisplayConfig(0, NULL, 0, NULL, SDC_TOPOLOGY_EXTEND|SDC_APPLY)`，失败再退回 `DisplaySwitch.exe /extend`。
- 分辨率硬锁：`res/vdd_settings.xml` 里只保留一条 `<resolution>1920×1080@60</resolution>`，启动时同步写进 `C:\VirtualDisplayDriver\`。

## 已知限制

- 每台新电脑首次必须过一次 UAC 装驱动，这一步躲不过。
- 部分用 DirectComposition / 硬件覆盖层渲染的播放器窗口搬过去后可能黑屏（窗口本身正常，属于合成问题），换播放器的 `vo`，或改用 OBS 的「游戏采集 / 显示器采集」。
- 托盘图标在 Win10 上默认位于溢出区。

## 许可

本仓库源码以 MIT 许可发布，见 [LICENSE](LICENSE)。

`res/` 下的虚拟显示驱动（`MttVDD.dll` / `MttVDD.inf` / `MttVDD.cat`）版权归 Virtual Display Driver 项目作者所有，按其原有许可随程序分发，仅用于让本工具开箱即用。