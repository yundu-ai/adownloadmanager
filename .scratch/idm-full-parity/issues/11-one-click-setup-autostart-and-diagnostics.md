# 11: 三端一键安装 Native Messaging Host、开机自启与健康自检面板

**What to build:** 彻底消灭手工配置注册表或编辑 JSON 的门槛，在桌面设置页与 CLI 中内置三端一键浏览器集成与诊断面板：一键自动探测并安装/卸载 Chrome、Edge、Brave 与 Firefox 的 Native Messaging Host 配置、一键开关三端开机自启动、自动探测或自定义配置 FFmpeg 路径，并实时展示守护进程、WebSocket、Native Host 与 FFmpeg 四项健康状态灯。

**Blocked by:** 01: 单实例 adm-daemon、跨平台本地通道与瘦客户端解耦

**Status:** ready-for-agent

- [ ] 支持 Windows（HKCU 注册表 + JSON 清单）、macOS（`Application Support` 清单）与 Linux（`~/.config` / `~/.mozilla` 清单）三端一键安装与卸载 Chrome、Edge、Brave、Firefox 的 Native Messaging Host
- [ ] 支持三端一键开关开机自启动（Windows Run 注册表 / macOS LaunchAgent / Linux XDG `.desktop`）
- [ ] 自动从系统 `PATH` 或用户指定路径探测 `ffmpeg` 并读取版本号，缺失时给出清晰的功能能力说明（基础 H.264 TS/fMP4 免 FFmpeg 可用，高级容器/编码需要 FFmpeg）
- [ ] 桌面设置页展示守护进程、本地 WebSocket、浏览器 Native Host、FFmpeg 四项实时健康状态与一键修复按钮
- [ ] 通过 `OsPlatform` Fake 自动化测试验证 Windows / macOS / Linux 三端清单路径、内容格式、开机自启切换与诊断接口输出
