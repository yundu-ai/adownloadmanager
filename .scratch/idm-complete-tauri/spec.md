# Spec: ADM 全量现代 IDM 能力补齐与全新 Tauri v2 现代桌面端

Status: ready-for-agent

## Problem Statement

ADM 已打通单实例守护进程、动态字节分片加速、HLS/DASH 基础混流、浏览器扩展双通道拦截与多队列基础调度，但在对标 IDM 日常主力体验与现代桌面端软件标准方面仍存在五个核心痛点：

1. **核心下载与容错存在缺口及隐患**：缺少重复链接检测，文件冲突检查滞后至下载完成阶段导致选“跳过/询问”时白下整包；缺少自适应拥塞控制（HTTP 429 与 `Retry-After`）、续传忽略远端时间戳变更、远端 ZIP 预览、独立临时目录、目录级 **Site Login**、按协议独立代理、代理 407 Digest/NTLM、FTP 主动模式/控制连接复用以及完整 JavaScript PAC 引擎；同时存在代理绕过匹配参数顺序错误、流媒体自动模式忽略目标容器后缀与大视频全内存封装等底层隐患。
2. **关键自动化与流媒体能力缺失**：尚未提供 **Sync Queue**（周期单向同步远端更新）、**Download Queue** 失败移队尾与定时自动重试、**Download Quota**（滑动时间窗累计流量上限）、**Live Recording**（HLS/DASH 直播持续录制与停止即封装）、`<audio>` 与外挂字幕/音频流嗅探，以及悬浮下载条的自定义类型/最小体积/按站隐藏。
3. **站点抓取器停留在基础预览阶段**：**Grabber Project** 尚不支持静态整站离线镜像（HTML/CSS 相对链接本地化改写）、预设与自定义模板、外站独立深度、禁止向上级目录回溯、域名/路径与文件名通配过滤、排除扩展名、同名同大小去重、按 **Category** 归档、匹配即自动下载、定时抓站以及浏览器 Cookie 一键同步。
4. **桌面 UI 停留在旧式 `egui` 原型且难以由前端开发者维护**：现有 `egui` 界面固定暗色、固定 8 列不可定制、无主题与风格切换、无独立下载完成弹窗、无任务栏进度与分事件提示音、工具栏“删除全部”缺乏确认保护，且纯 Rust 即时模式 GUI 不利于前端背景维护者按现代桌面软件规范持续打磨视觉与微交互动效。
5. **浏览器扩展、CLI 与分发维护尚未闭环**：扩展缺少 Opera 适配、Popup 一键启停接管与画质选择、自定义跳过热键、URL 路径通配排除、弹窗期一次性直链后台预拉取、划词选区浮标、浏览器代理透传与刷新会话持久化；CLI 缺少保存目录、入队、队列控制与自定义请求头参数；项目缺少三端安装包、Quick Update 自动更新检查与便携模式。

## Solution

在坚守既有守护进程/瘦客户端解耦架构（ADR-0001、ADR-0004）与跨平台现代边界（ADR-0002、ADR-0005、ADR-0006、ADR-0008）的前提下，分四个阶段将 ADM 升级为**功能完整对标现代 IDM、界面采用全新现代桌面设计语言**的三端下载管理器：

- **强化 Rust 后端核心与调度能力**：修复既有源码隐患，补齐自适应拥塞控制、下载前冲突预检与重复链接处理、来源域名 **Category** 规则、独立临时目录、远端 ZIP 预览、完整 JS PAC 与分协议代理、目录级 **Site Login**、低内存流式混流、**Live Recording**、**Sync Queue**、**Download Queue** 失败重试、**Download Quota**、完整静态镜像版 **Grabber Project** 以及增强型跨平台 CLI。
- **全面升级 5 大浏览器扩展体验**：覆盖 Chrome / Edge / Brave / Opera / Firefox，补齐 Popup 总开关与选轨、自定义双热键、URL 路径通配排除、一次性直链后台预拉取、划词选区浮标、悬浮面板深度定制、浏览器代理透传、持久化 **Address Refresh** 会话与一键同步 Cookie 至 **Grabber Project**。
- **以 Dioxus 0.7 Desktop（纯 Rust）重塑全新桌面端（ADR-0011）**：在根 Cargo Workspace 内直接基于 Dioxus 0.7 Desktop 构建独立设计的现代桌面应用（零双端协议类型镜像，直接复用 `adm-ipc` 与 `adm-platform`，底层 WebView 沿用 `b38CxuajQ` `mist` + `green` + `small radius` 语义色板与克制 CSS 微动效），提供三段式主界面（可折叠导航栏 + 融合操作顶栏 + 全自由定制任务表）、平滑滑出的右侧检查器抽屉与 4 类独立原生窗口（**Download Offer**、悬浮拖放篮、独立进度窗、独立完成窗），支持亮/暗/跟随系统主题、视觉预设与独立事件提示音。
- **补齐分发与长期维护闭环**：接入三端安装包构建（Windows 静默安装 NSIS/MSI、macOS DMG、Linux AppImage/DEB）、基于 GitHub Releases 的 Quick Update 自动检查更新以及零配置便携模式，验收通过后正式退场旧 `adm-gui` 与已废弃的 Tauri 过渡目录。

## User Stories

### 核心引擎、容错与文件管理
1. 作为高频下载用户，当我添加一个与列表中现有 **Download Task** 链接相同的 URL 时，我希望弹出重复链接处理对话框（打开/跳转已有任务、重新下载并覆盖、作为新任务自动编号下载或取消；静默模式按默认策略执行），以便避免无意义的重复下载或误覆盖。
2. 作为用户，我希望同名文件冲突检查（自动重命名 / 覆盖 / 跳过 / 询问）在探测出最终文件名后、真正传输主体字节前执行，以便选择跳过或询问时不再白白耗费流量下载整包。
3. 作为慢速或限流服务器的用户，我希望下载引擎识别 HTTP `429` 与 `Retry-After` 响应头并自动降速退避，在服务端恢复稳定后再逐步恢复并发连接，以便降低被目标站点临时封禁的概率。
4. 作为断点续传用户，我希望在设置中能开启“续传时忽略服务器文件修改时间变更”与“按服务器时间戳设置本地文件修改时间”，以便应对时间戳异常的服务端并保持归档文件原始时间一致。
5. 作为大文件用户，我希望在下载前能通过 HTTP Range 快速预览远端 ZIP 压缩包内的文件目录与体积，以便先确认包内内容再决定是否整包下载。
6. 作为多盘位桌面用户，我希望默认保持目标目录直写（零跨盘拷贝），同时允许配置独立的临时下载目录统一存放 `.admpart`、进度索引与临时 **Media Fragment**，下载完成后再移入目标路径，以便保护系统盘空间。
7. 作为归档整理用户，我希望为每个 **Category** 配置可选的来源域名通配规则（如 `*.googlevideo.com`），且来源域名匹配优先于纯扩展名匹配；同时提供可选开关“将确认窗中修改的目录自动更新为该 **Category** 默认目录”（默认关闭），以便按站点与类型精准归类。
8. 作为重定向链下载用户，我希望单个 **Download Task** 在 HTTP 重定向链路中自动保留并传递服务端下发的 `Set-Cookie`，以便依赖跳转会话校验的网盘直链顺利完成下载。

### 协议、代理与身份认证
9. 作为复杂网络环境用户，我希望为 HTTP、HTTPS、FTP 与 SOCKS5 分别配置独立代理服务器，并确保代理绕过列表（精确域名、子域通配与全局通配）在所有系统代理与手动代理模式下一致生效。
10. 作为使用 Clash / GFWList 等复杂 PAC 脚本的用户，我希望 ADM 内置完整的 JavaScript PAC 求值能力与真实的 `dnsResolve()` 域名解析，并支持多指令故障回退，以便真实生产环境中的 PAC 文件能正确分流。
11. 作为认证代理用户，我希望针对代理服务器返回 `407 Proxy Authentication Required` 时支持 HTTP Basic、Digest 与 NTLM 认证，并支持 UTF-8 非 ASCII 用户名/密码。
12. 作为拥有同站点多目录凭据的用户，我希望 **Site Login** 支持按“域名 + 目录路径前缀”精细匹配（例如同一域名不同子目录使用不同账号），以便无需频繁手工改凭据。
13. 作为 FTP 用户，我希望除被动模式（EPSV/PASV）外还支持主动模式（PORT/EPRT）、FTP 代理与控制连接复用，以便兼容更多企业或高校内网 FTP 服务器。

### 流媒体、悬浮面板定制与 Live Recording
14. 作为直播观众，当我遇到无结束标记的 HLS 直播或动态 DASH 直播时，我希望在悬浮条一键启动 **Live Recording**，实时查看已录时长与体积，并在我点击“停止”时立即将已采集内容无损封装为 MP4/MKV 保存到本地（仅在删除/取消时丢弃，且支持可配置的时长/体积安全上限）。
15. 作为大体积高清视频下载用户，我希望纯 Rust TS→MP4 与 fMP4 合流以低内存流式方式落盘，自动模式严格按目标文件扩展名决定容器封装（正确支持 `.mkv` / `.webm` / `.mp4`），并能无损处理 TS 内嵌 MP3 等音轨，以便 4K/8K 长视频不撑爆内存且成品正常播放。
16. 作为网页媒体用户，我希望悬浮下载条同时覆盖 `<video>` 与 `<audio>` 播放器，并支持捕获 MP4、MKV、WebM、FLV、TS、MP3、AAC、M4A、FLAC 以及独立外挂 `.srt`/`.vtt` 字幕（且支持临时填写 `*` 捕获全部媒体请求）。
17. 作为怕被广告干扰的浏览用户，我希望在设置中自定义悬浮面板监测的媒体类型清单、触发面板的最小文件体积阈值（如 512 KB）、不显示面板的站点排除列表，并能在悬浮条上直接点击“本次隐藏”或“此站点不再显示”。

### 队列、Sync Queue、重试与 Download Quota
18. 作为定期追踪软件或文档更新的用户，我希望创建任意数量的 **Sync Queue**（可接纳已完成任务），按分钟或小时周期检查远端资源 `ETag` / `Last-Modified` / `Content-Length`，检测到更新时自动重新下载并默认静默覆盖本地旧文件（无校验头时默认跳过并提示，可按任务开启强制重下），同步完成后任务保留在队列中。
19. 作为夜间无人值守下载用户，我希望 **Download Queue** 中遇到可重试错误（断网、超时、5xx、429）的 **Download Task** 自动移至队尾并按可配置间隔（默认 30 秒）与最大重试次数（默认 5 次，可设为 0 关闭）重试，遇到 404/410/DRM 等永久错误则立即停止不再无效循环。
20. 作为挂机用户，我希望队列计划支持“启动 ADM 时自动运行队列”、一次性定时指定具体日期、队列完成后运行自定义程序/脚本以及关机时可选“强制终止阻塞程序”；且确保队列中存在失败任务时不会误触发关机/睡眠电源动作。
21. 作为睡眠定时下载用户，我希望在 Windows 上原生启用系统唤醒定时器在计划时间到达时自动唤醒电脑执行队列；在 macOS/Linux 上于设置页清晰告知权限要求并由用户自主决定是否授权启用，避免后台无声失败。
22. 作为受宽带或卫星网络公平使用策略（FAP）约束的用户，我希望配置全局滑动时间窗口 **Download Quota**（如每 1 小时最多 500 MB），触达额度后将活跃任务挂起为 `QuotaPaused` 状态并在额度恢复后仅自动拉起这些被配额暂停的任务，同时允许为单个紧急任务勾选“忽略流量配额”。

### 站点抓取器（Grabber Project）
23. 作为整站离线归档用户，我希望在 **Grabber Project** 中一键选择内置预设模板（`全站图片`、`全站音视频`、`全站文档`、`离线整站镜像`）或保存/复用自定义模板，以四步向导快速发起抓取。
24. 作为需要登录态的站点抓取用户，我希望在浏览器扩展中点击“一键同步当前站点 Cookie 到抓取项目”，即可无需内嵌浏览器内核而顺利抓取已完成 OAuth/2FA 登录的受保护页面。
25. 作为精细爬取用户，我希望分别设定当前站点与外部站点的探索深度、勾选禁止向起始路径的父目录回溯、配置域名与路径的包含/排除通配符（`*`）、配置扩展名包含/排除、文件名通配符（如 `image*.jpg`）、文件大小上下限以及隐藏不同 URL 下同名同大小的重复文件（开启保留原站目录结构时自动禁用去重）。
26. 作为离线浏览用户，我希望 **Grabber Project** 支持三种保存方式（保留原站目录结构并自动将已下载资源的 HTML/CSS 链接改写为本地相对路径、统一平铺目录、按 ADM **Category** 自动归档）、两种执行模式（先在目录树/平铺列表/图片缩略图三种视图中预览勾选，或匹配即自动下载）以及独立的定时抓站计划。

### 浏览器扩展升级与 CLI 增强
27. 作为 Opera 用户，我希望与 Chrome / Edge / Brave / Firefox 一样拥有原生 Native Messaging 自动注册与完整扩展功能。
28. 作为日常浏览用户，我希望在扩展 Popup 顶部一键暂停/恢复全局接管，并能在 Popup 内直接查看及切换已嗅探流媒体的清晰度、音轨与字幕。
29. 作为追求精准控制的用户，我希望自由定制“强制接管”与“跳过接管”两组热键，在排除规则中同时支持域名与完整 URL 路径通配符，并支持开启“弹出 **Download Offer** 时后台单连接预拉取缓冲（带体积上限）”以防一次性直链失效。
30. 作为批量收集链接的用户，我希望在网页划词选中多个链接时弹出轻量的选区下载浮标（可关闭），并在批量选择器中支持通配符过滤与远程文件大小预检。
31. 作为使用代理与网盘续传的用户，我希望浏览器扩展在权限允许范围内读取并透传浏览器代理配置给守护进程；**Address Refresh** 会话持久化在浏览器会话存储中并校验来源域名防止误绑；POST 捕获兼容 `multipart/form-data` 与更多关键请求头。
32. 作为脚本与自动化用户，我希望通过跨平台 CLI 的 `download`/`media` 子命令传入保存目录（`--dir`）、指定队列（`--queue`）、仅入队不立即开始（`--queued-only`）、多条自定义请求头（`--header`）与完成后退出（`--exit-on-complete`），并通过 `queue start|stop|list` 控制队列运行。

### 全新现代 Tauri v2 桌面端 UI/UX、提示音与安全预设
33. 作为现代桌面软件用户，我希望使用基于 Tauri v2 构建的全新视觉界面：可折叠的左侧导航栏（状态视图、**Category**、**Download Queue** / **Sync Queue**、**Grabber Project** 与 **Download Quota** 迷你仪表）、融合标题栏的操作顶栏（`Ctrl/Cmd+F` 全局搜索、快捷入口、限速与配额胶囊、可自定义按钮区）、可全自由定制列（显隐/调宽/拖拽排序，覆盖 `Q` 队列列、Referer、保存路径、说明、添加时间与上次尝试时间）的主任务表，以及选中任务时平滑滑出的右侧检查器抽屉（展示实时动态 **Segment** 色带、连接明细、校验和与元数据）。
34. 作为注重美感与流畅度的用户，我希望界面支持浅色 / 深色 / 跟随系统三态主题、3 套视觉风格预设（紧凑经典 / 现代简洁 / 高对比）、自定义强调色、列表行密度、字体与字号切换，以及克制的 GSAP 微交互动画（尊重系统减少动画偏好，任务列表高频刷新保持流畅无卡顿）。
35. 作为多任务桌面操作用户，我希望拥有 4 类独立原生窗口（可置顶的 **Download Offer** 确认窗、支持拖入网页链接与本地文件的悬浮拖放篮、独立任务进度窗以及可选的独立下载完成窗——支持打开、打开方式、打开目录与直接拖出已完成文件到外部应用），并支持系统任务栏进度指示。
36. 作为管理大量历史任务的用户，我希望右键菜单与批量工具支持多选批量修改保存目录、“清除已完成记录”（替代易误触的无确认“删除全部”）、带确认的批量删除及本地文件清理，并在任务属性窗内能直接修改保存目录、回显并增量编辑自定义请求头、调整服务器凭据与查看任务哈希/后处理结果；同时支持“从剪贴板一键批量导入”。
37. 作为注重反馈与安全的用户，我希望在独立的提示音设置页为“任务完成 / 任务失败 / 队列完成”分别开启或关闭声音、选用内置音效或自定义音频并即时试听；在下载后处理/安全扫描设置中兼容 `{file}`/`{dir}`/`{category}` 与 `[File]` 占位符，并可一键选用自动探测到的本机杀毒扫描预设（如 Windows Defender、ClamAV）。

### 打包、自动更新与便携模式
38. 作为跨平台终端用户，我希望直接下载官方安装包（Windows 支持 `/S` 静默安装的 NSIS/MSI、macOS DMG、Linux AppImage/DEB）开箱即用，并通过内置 Quick Update 每周自动或随时手动检查 GitHub Releases 新版本、阅读更新日志并一键升级而完整保留配置与任务列表。
39. 作为 U 盘或免安装偏好用户，我希望通过程序同目录放置 `portable.flag` 或传入 `--data-dir` 启动便携模式，将数据库、配置与本地 Token 全部保存在指定相对目录中而不写入系统用户目录。

## Implementation Decisions

### 1. 架构边界与桌面端技术栈（遵循 ADR-0001、ADR-0004、ADR-0008、ADR-0011）
- **唯一后端真相源**：`adm-daemon` 继续作为全系统唯一的单实例后台核心服务，承载下载引擎、调度器、SQLite 存储、PAC 求值、站点抓取与本地 WebSocket/Socket IPC；新增桌面客户端与浏览器扩展、CLI 均严禁直连 SQLite 或绕过 IPC。
- **全新 Dioxus 0.7 Desktop 纯 Rust 桌面端**：在根 Cargo Workspace 下新建纯 Rust 桌面客户端 crate，直接共享 `adm-ipc` 全部协议消息/DTO/批处理解析与 `adm-platform` 三端原生能力，使用系统 WebView + `b38CxuajQ`（`mist` + `green` + `small radius`）语义 CSS 变量、Dioxus Signals 响应式状态管理、原生多窗口、系统托盘、`rfd` 文件框与 `arboard` 后台剪贴板；过渡期微动效使用尊重 `prefers-reduced-motion` 及用户 `reduced_motion` 的原生 CSS 动画。
- **旧桌面端平滑退场**：开发与验证期间保留旧 `adm-gui` 与过渡目录 `apps/desktop` 不破坏既有构建；待全新 Dioxus 0.7 桌面端实现 100% 功能对等并通过全链路验收后，在 Phase 4 正式移除旧 `adm-gui` 与废弃的 `apps/desktop`。

### 2. 领域状态机、SQLite Schema 迁移与 IPC 契约演进
- **扩展后的 Download Task 生命周期状态机**：
  ```
  OfferPending --(prefetched buffer optional)--> [StartNow] -> Queued / Probing
               --(DownloadLater)-----------------------------> Paused / Queued
               --(Reject)------------------------------------> [Discard buffer, return to Browser]

  Probing --(duplicate URL / pre-download conflict Ask)------> Conflict --(resolve)--> Downloading
  Probing / Queued --> Downloading / Recording (Live) --> [Remuxing] --> Completed
  Downloading / Recording --(quota reached)------------------> QuotaPaused --(window refill)--> Downloading / Recording
  Downloading / Probing / Remuxing --(retryable in queue)----> Queued (tail, delayed retry)
  Downloading / Probing / Remuxing --(permanent / max retry)-> Failed --(Address Refresh / manual)--> Queued / Probing
  Completed (in Sync Queue) --(periodic check changed)-------> Probing -> Downloading (silent overwrite) -> Completed
  ```
- **SQLite 顺序 Schema 迁移（`adm-store`）**：在既有版本迁移机制上平滑升级，新增或扩展以下持久化模型：
  - `queues`：新增 `queue_type`（`download` | `sync`）、`sync_interval_mins`、`start_on_startup`、`one_time_date`、`retry_interval_secs`、`max_retries`、`completion_command`、`force_shutdown`、`wake_from_sleep`。
  - `tasks`：新增 `last_attempt_at`、`retry_count`、`ignore_quota`、`force_sync_without_validator`、`completion_action`（由原仅内存态改为持久化）、`is_live_recording`、`recorded_duration_secs`、`server_last_modified`；完善任务属性编辑时返回已存非敏感请求头清单（密钥类头按 ADR-0005 脱敏策略处理）。
  - `categories`：新增 `domain_patterns`（来源域名通配数组），匹配阶段遵循“命中来源域名规则的分类优先于纯扩展名分类，同级按 `sort_order` 顺序”。
  - `site_logins`：新增 `path_prefix` 字段，匹配优先级按“域名特异度 → 最长路径前缀”择优。
  - `download_quota_ledger`：持久化滑动时间窗内的下载流量计费分桶，保证守护进程重启后仍严格遵守周期配额。
  - `grabber_projects` 与 `grabber_templates`：扩充外站深度、禁止回溯父目录、域名/路径包含排除通配符、扩展名排除、文件名通配符、去重开关、离线链接本地化开关、保存模式（镜像/平铺/分类）、自动下载开关、模板元数据及独立定时计划字段。
  - `app_settings`：扩充重复链接默认策略、独立临时目录路径、忽略远端修改时间变更、同步服务端文件 mtime、按协议独立代理配置（HTTP/HTTPS/FTP/SOCKS5）、Offer 后台预拉取开关与缓冲上限、自定义跳过接管热键、悬浮面板自定义媒体类型/最小体积/按站排除列表、直播录制时长/体积安全上限、分事件提示音配置、安全扫描预设、外观主题/风格预设/减少动画偏好、Quick Update 周期设置以及记住分类上次目录开关。
- **统一 IPC 契约升级（`adm-ipc`）**：为新能力新增标准请求/响应与广播消息（重复链接判定与处理、远端 ZIP 目录预览、**Download Quota** 状态查询与实时推送、**Sync Queue** 创建/触发同步、**Live Recording** 停止并封装、**Grabber Project** 模板管理与 Cookie 导入、事件通知/提示音事件、任务批量修改目录、清除已完成任务、Offer 预拉取状态），并同步维护 TypeScript 协议类型定义供 Tauri 前端与扩展共享。

### 3. 核心下载引擎与协议层决策（`adm-core` & `adm-daemon`）
- **既有隐患修复**：
  - 修正代理绕过列表中 `matches_host_pattern` 参数倒置问题，并确保系统代理（含 macOS/Linux 非 PAC 手动代理）与手动代理统一应用用户绕过列表。
  - 修正队列电源完成动作判定逻辑：存在 `failed` / `queued` / `active` / `paused` / `quota_paused` / `conflict` 任务时不触发关机/睡眠；手动停止队列同步取消挂起中的电源倒计时。
- **下载前预检与重复链接**：
  - 任务提交时先检索现有任务 URL，命中重复即向前端发重复链接交互事件（或按静默默认策略处理）。
  - 拿到探测结果与最终文件名后，立即检查目标文件冲突，将 `Skip`、`Ask`、`AutoRename` 决策前移至字节下载前；下载完成阶段保留原子落盘重命名防并发竞态。
- **Offer 后台预拉取**：收到浏览器 **Download Offer** 且用户开启预拉取时，对可安全预读的 GET 请求开启单连接缓冲流写入临时文件，到达缓冲上限（默认 32 MB）自动暂停读取等待用户决策；用户点击立即开始则将已缓冲字节直接转交主引擎作为初始已下载区间继续多段加速，取消或超时则立即销毁缓冲。
- **自适应拥塞与会话**：
  - 捕获 HTTP `429 Too Many Requests`，解析 `Retry-After`（秒数或 HTTP 日期）触发退避，动态收缩活跃连接数并在连续稳定传输后渐进恢复。
  - 每个 **Download Task** 在单次请求及重定向链路内维护任务级隔离的临时 Cookie 容器，捕获并回传跳转过程中的 `Set-Cookie`。
  - 独立临时目录为空时保持目标同目录预分配定位直写；非空时先落盘临时目录并在最终化阶段执行同盘原子改名或跨盘拷贝+原子替换。
  - 远程 ZIP 预览通过仅发起尾部 Range 请求解析 End of Central Directory 与 Central Directory 条目，不下载压缩包主体。
- **协议、代理与认证升级**：
  - 代理模型升级为按协议分流（HTTP / HTTPS / FTP / SOCKS5 各自可配独立代理），同时支持从浏览器扩展透传的代理配置按任务生效。
  - PAC 脚本求值接入轻量嵌入式 JavaScript 运行时并注入标准 PAC 宿主函数（含真实异步/缓存 `dnsResolve()`、`myIpAddress()`、`isInNet()` 等），支持分号分隔多指令按序故障回退。
  - 代理连接层增加 `407 Proxy Authentication Required` 质询拦截，支持 Digest 与 NTLMv2 代理认证；修复 Digest 认证的 RFC 7616 UTF-8 `username*` 编码与 FTP URL 凭据百分号解码。
  - FTP 引擎补充主动模式（PORT/EPRT）、FTP 代理隧道与长连接控制通道复用。

### 4. 流媒体管线、混流与 Live Recording（`adm-media` & `adm-daemon`）
- **流式低内存封装与容器准确性**：
  - 重构纯 Rust TS→MP4 与 fMP4 音视频合流为流式读写落盘架构，避免大文件整包载入内存。
  - `RemuxBackend::Auto` 在分流前先检查输出目标扩展名：仅当目标容器与原生封装器兼容（如 MP4/M4V/M4A）且编码受支持时走纯 Rust 通道；输出为 MKV/WebM/FLV 或携带字幕轨/非支持编码（HEVC/VP9/AV1/Opus/MP3）时自动交由 FFmpeg 无损拷贝，且仅在确认音频编码为 ADTS AAC 时附加 `aac_adtstoasc` 比特流滤镜，同时补全常见音频后缀（`.mp3`/`.ogg`/`.opus`/`.aac`）的容器映射。
- **Live Recording 管线**：
  - 识别 HLS 无 `#EXT-X-ENDLIST` 媒体清单与 DASH `type="dynamic"` 清单，进入 `Recording` 状态按清单目标周期轮询增量切片，按序落盘至临时工作目录并实时上报已录时长与体积。
  - 收到“停止录制”指令或触发时长/体积安全上限时，停止拉新切片并立即将已有切片按上述无损混流器封装为最终 MP4/MKV；仅用户显式“删除/取消”时清理临时切片。

### 5. 队列调度器、流量配额与 Site Grabber（`adm-daemon`）
- **队列调度增强**：
  - **Download Queue** 维护可重试错误分类与延迟重试计时器，失败任务自动移至队尾并在达到间隔后重新参与并发补位，超过 `max_retries` 标为 `Failed`。
  - **Sync Queue** 按配置的周期窗口对队列内任务发起轻量远端校验，比对 `ETag`、`Last-Modified`、`Content-Length` 变化后触发静默覆盖重下；支持“启动时自动开跑”与一次性日期调度；队列完成动作增加“运行自定义命令/脚本”与关机强杀开关；Windows 接入系统 Waitable Timer 唤醒，macOS/Linux 在设置页提供显式权限说明与可选配置。
- **滑动窗口 Download Quota**：维护分钟级粒度环形统计桶并持久化；在双层 **Speed Limiter** 外层叠加配额守卫，非豁免任务触达上限即统一切换至 `QuotaPaused` 并暂停网络读取，窗口滑出释放额度后自动恢复原 `QuotaPaused` 任务。
- **Grabber Project 完整版**：
  - 扩展静态 HTML/CSS 解析器，补齐外站独立深度、父目录回溯阻断、域名/路径包含排除通配、扩展名排除、文件名通配与同名同大小去重（镜像目录模式自动禁用去重）。
  - 实现离线整站镜像后处理阶段：当所选资源全部下载落盘后，遍历已下载 HTML/CSS 文件，将指向已下载资源的相对/绝对引用改写为规范的本地相对路径，将未下载外链规范化为绝对 URL。
  - 支持 4 套内置模板与自定义模板 CRUD、三种保存方式（镜像/平铺/按 **Category**）、立即下载模式与独立定时抓取调度。

### 6. 浏览器扩展、CLI、平台集成与分发（`extension/`、`adm-daemon`、`adm-platform`、`apps/desktop/`）
- **浏览器扩展（5 浏览器对等）**：
  - 补齐 Opera 的 Native Host 注册路径与浏览器识别；Popup 顶部增加全局接管开关并接入 `ProbeMedia` 展示多轨清晰度/音轨/字幕选择；扩展与桌面设置同步双自定义热键及 URL 路径通配排除规则。
  - 悬浮面板支持 `<video>`/`<audio>`、自定义媒体类型、最小体积阈值、按站隐藏与“本次/永久隐藏”快捷按钮；支持直播流一键触发 **Live Recording**；支持划词多链选区浮标；批量选择器新增通配符过滤与批量 `HEAD` 体积预检。
  - 在权限范围内读取浏览器代理配置并随 **Download Offer** 透传；将 **Address Refresh** 会话持久化到 `chrome.storage.session` 并校验来源主机名；优化 POST 缓存上限、保留关键请求头并原生兼容 `multipart/form-data`；增加“一键同步当前站点 Cookie 至抓取项目”按钮。
- **跨平台 CLI**：保留 `clap` 现代子命令形态，为 `download` 与 `media` 增加 `--dir`、`--queue`、`--queued-only`、`--header`（可重复）、`--exit-on-complete`，并新增 `queue start|stop|list` 子命令。
- **事件提示音、安全预设与分发**：
  - 后端推送标准化事件（任务完成/任务失败/队列完成），桌面端支持分事件开关、内置音频、本地自定义音频与试听；后处理命令解析同时识别 `{file}`/`{dir}`/`{category}` 与 `[File]`，平台层提供 Windows Defender / ClamAV 等本地安全扫描器自动探测预设。
  - 数据目录解析优先检测同目录 `portable.flag` 或 `--data-dir` 启动参数以启用便携模式；配置三端打包工作流（Windows NSIS/MSI 静默安装、macOS DMG、Linux AppImage/DEB）及基于 GitHub Releases 的 Quick Update 定时/手动检查与更新流程。

## Testing Decisions

### 测试哲学
- 坚持**行为驱动、黑盒优先**：只验证对外暴露的真实行为与契约（输入请求/网络流量/用户交互 → 落盘文件字节、数据库持久化状态、IPC 事件流、UI 可观测结果），不绑定私有函数或内部数据结构，确保后续重构无脆弱测试。
- 复用仓库现有高价值测试接缝并保持接缝总数最少，优先在最高层做端到端闭环验证。

### 核心测试接缝（Seams，共 5 个，最大限度复用既有先例）
1. **最高层后端主接缝 — `adm-daemon` 本地 WebSocket IPC + 本地模拟服务器（复用现有集成测试框架）**：
   - 沿用仓库现有隔离守护进程测试先例（内存/临时 SQLite + 临时目录 + Fake `OsPlatform` + 本地模拟 HTTP/HTTPS/FTP/代理/HLS/DASH 服务器），一条链路端到端验证：重复链接处理、下载前冲突预检、Offer 后台预拉取缓冲衔接、**Category** 来源域名优先级与独立临时目录、**Download Quota** 挂起与自动恢复、**Download Queue** 失败移尾重试与电源防误触、**Sync Queue** 周期变更检测与静默覆盖、**Live Recording** 持续录制与停止封装、**Grabber Project** 模板/过滤/离线 HTML 相对路径重写、目录级 **Site Login**、CLI 新参数、便携模式数据目录切换及 Schema 迁移。
2. **核心引擎与协议接缝 — `adm-core` 与 `adm-media` 集成测试（复用现有模拟服务器先例）**：
   - 在 `adm-core` 模拟服务器接缝上验证：HTTP 429 + `Retry-After` 自适应退避、重定向链隔离 Cookie、远端 ZIP 目录 Range 预览、复杂 JS PAC 求值与 `dnsResolve` 回退、分协议代理与绕过列表、407 Digest/NTLM 代理认证、UTF-8 Digest 凭据与 FTP 主动模式/控制连接复用。
   - 在 `adm-media` 集成测试接缝上验证：流式低内存 TS→MP4 与 fMP4 混流、`.mkv`/`.webm`/TS-MP3 容器准确性与 FFmpeg 兜底校验（含 FFmpeg 探测验证成品可解码）。
3. **跨平台系统边界接缝 — `OsPlatform` Fake 抽象（复用现有单元测试先例）**：
   - 继续通过内存 Fake 抽象验证三端系统行为（Opera Native Host 注册路径、Windows/macOS/Linux 安全扫描器探测预设、Windows 唤醒定时器与 macOS/Linux 权限回退、关机强杀参数、便携模式路径解析），不污染宿主机注册表或系统文件。
4. **浏览器扩展纯逻辑接缝 — 扩展核心模块 Node 测试（复用现有 `*.test.mjs` 先例）**：
   - 验证 URL 路径通配排除、双自定义热键解析、悬浮面板自定义类型/体积过滤、划词多链提取与通配筛选、代理透传格式化、持久化 **Address Refresh** 域名校验与 `multipart` POST 缓存边界。
5. **全新桌面端前端接缝 — Tauri Web 前端契约与真实浏览器端到端验证（新增最高层 UI 接缝）**：
   - 前端状态与组件层使用 Vitest 测试 Zustand 切片对真实 `adm-ipc` JSON 消息的消费、列定制持久化、表单校验与主题切换；端到端通过连接隔离测试 `adm-daemon` 的真实浏览器自动化验证主窗口任务管理、右侧检查器动态分片、4 类独立窗口流转、键盘快捷键与深浅主题/响应用于无回归。

## Out of Scope

- **Windows 内核 WFP 网络过滤驱动与全局任意桌面软件流量劫持**（遵循 ADR-0002）。
- **旧版浏览器兼容层与 Win32 原生透明悬浮按钮**（IE BHO、Firefox XPCOM、Win32 DLL 注入，遵循 ADR-0002）。
- **传统拨号调制解调器与电话簿管理**（Dial-Up / RAS 重拨与挂断，遵循 ADR-0008）。
- **早期流媒体协议 MMS / RTMP 与 SFTP**（遵循 ADR-0008）。
- **Windows COM 编程接口（`ICIDMLinkTransmitter2` / `.tlb`）**（统一由跨平台 CLI 与本地 WebSocket API 承接，遵循 ADR-0008）。
- **企业域控专属认证协议（Negotiate / SPNEGO / Kerberos）**（遵循 ADR-0008）。
- **操作系统原生密钥链集成**（凭据统一本地 SQLite 持久化与输出脱敏，遵循 ADR-0005）。
- **DRM 版权加密流解密或绕过**（仅识别并灰显提示，遵循 ADR-0006）。
- **Site Grabber 内嵌无头浏览器执行动态 JS 页面渲染**（采用静态 HTML/CSS 引擎 + 扩展一键同步 Cookie，遵循 ADR-0008）。
- **Safari 独立 Xcode App Extension 工程**（浏览器覆盖 Chrome / Edge / Brave / Opera / Firefox，遵循 ADR-0008）。
- **商业 30 天试用与注册授权体系**（遵循 ADR-0008）。
- **兼容 IDM 旧式 6 张 BMP + `.tbi` 二进制工具栏皮肤格式**（改为现代 Web 主题预设与自由工具栏定制，遵循 ADR-0007）。

## Further Notes

### 4 阶段增量交付路线图（每阶段可独立编译、通过全量测试并验收）
- **Phase 1 — 后端基石与引擎/调度全面补齐**：修复既有代码隐患，完成 `adm-core`、`adm-media`、`adm-store`、`adm-platform`、`adm-ipc`、`adm-daemon` 全部新能力、CLI 参数升级与 Rust 端到端集成测试。
- **Phase 2 — 浏览器扩展 5 浏览器全能力升级**：完成 Opera 适配、Popup 总开关与选轨、悬浮面板自定义与音频/外挂字幕/直播支持、双热键与 URL 路径排除、划词浮标、代理透传、Cookie 一键同步给 **Grabber Project** 及刷新会话加固，通过扩展自动化测试。
- **Phase 3 — 全新 Tauri v2 现代桌面端开发与验收**：在独立目录搭建 React + TypeScript + Vite + Tailwind CSS + shadcn/ui + Zustand + GSAP 桌面应用，按现代桌面视觉语言实现三段式主界面、右侧检查器抽屉、4 类独立原生窗口、全套设置/调度/抓取/批量交互与克制动效，完成前端单测与真实运行环境端到端交互验证。
- **Phase 4 — 跨平台分发、Quick Update、便携模式与旧 GUI 退场**：接入三端安装包构建、GitHub Releases Quick Update、便携模式支持，全链路验收通过后移除旧 `adm-gui`。

### 关联领域文档与工程指引
- 领域词典：`GLOSSARY.md`
- 架构决策记录：`docs/adr/0001` ～ `docs/adr/0008`
- 后续实施可用 Skills：`tauri-v2`、`zustand`、`frontend-design`、`shadcn`、`gsap-core`、`gsap-react`、`gsap-timeline`、`gsap-performance`、`vercel-react-best-practices`、`vercel-composition-patterns`、`web-design-guidelines`、`tdd`
