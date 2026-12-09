# Spec: ADM 全功能 IDM 对标升级（跨平台现代下载管理器）

Status: ready-for-agent

## Problem Statement

当前 ADM 仅实现了约 25%～30% 的 IDM 核心能力，处于“基础多线程分片 + 简易扩展通信”的骨架阶段，远未达到日常主力下载器的可用标准。用户在实际使用中面临以下核心痛点：

1. **前后端耦合与断连风险**：桌面界面与后台守护进程均能各自启动本地服务，关闭桌面窗口会直接终止进程导致浏览器扩展断连，且难以在未来平滑替换为 Tauri v2 前端。
2. **核心桌面交互严重缺失**：浏览器拦截下载后直接静默开下，缺少“下载前查看大小、改路径、选分类/队列或退回浏览器”的 **Download Offer** 确认弹窗；主列表缺少右键菜单、打开文件/目录、同时删本地文件、独立任务进度窗、系统托盘驻留、剪贴板监听、拖放悬浮窗与原生目录选择器。
3. **下载引擎与调度不完整**：缺少多 **Queue** 与最大并发任务上限控制；**Speed Limiter** 未真正跨任务共享总带宽且未覆盖 **Media Stream**；文件不按 **Category** 自动归档且同名直接覆盖；不支持 POST 表单下载、HTTP 认证、FTP/FTPS、PAC 代理与过期链接的 **Address Refresh**。
4. **流媒体与视频捕获体验弱**：**Media Stream** 强制选最高码率且所有 **Media Fragment** 全量缓存在内存中，大视频极易内存溢出且暂停/重启必须从头重下；缺少浏览器页面内视频悬浮下载条与 **Media Variant**（清晰度/音轨/字幕）选择；排除域名通配符失效且缺少 Firefox 兼容、右键批量抓链及复杂站点 **Site Rule**。
5. **批量与整站工具缺失**：缺少 **Batch Pattern** 通配符批量生成、`.txt`/`.ef2` 导入导出、定时计划与完成后系统动作，以及 **Grabber Project** 多层级静态站点抓取能力；同时三端安装 Native Messaging Host 仍需手工执行命令行，开箱体验差。

## Solution

将 ADM 升级为 **Windows / macOS / Linux 三端 100% 功能对等** 的现代桌面全功能 IDM 复刻版：

- 建立唯一的单实例常驻后台进程 `adm-daemon`，通过统一的本地 WebSocket JSON 协议驱动现有 `egui` 客户端、Chromium/Firefox 浏览器扩展以及未来的 Tauri v2 前端，并由跨平台本地 Socket 支撑 Native Messaging 自动拉起与 CLI 控制。
- 补齐完整的 **Download Offer** 确认流程、**Category** 自动归档目录、`.admpart` 临时写入、冲突重命名策略、真实双层 **Speed Limiter**、**Address Refresh** 扩展联动、POST/HTTP 认证/FTP/FTPS/PAC 代理、多 **Queue** 定时调度与完成后系统动作。
- 重构 **Media Stream** 流水线为先探测 **Media Variant** 再逐片落盘持久化 **Media Fragment** 的断点续传架构，配合浏览器 Shadow DOM 视频悬浮下载条、通用响应体嗅探、DASH `SegmentBase`、可热更新 JSON **Site Rule** 与纯 Rust 优先 + FFmpeg 无损兜底混流。
- 补齐桌面托盘常驻、独立进度窗（含每条连接明细）、右键菜单、剪贴板监听、拖放悬浮窗、**Batch Pattern**、`.txt`/`.ef2` 导入导出、**Grabber Project** 静态爬虫向导、哈希校验、原生完成通知与三端一键浏览器集成/自检面板。

## User Stories

### 架构、安装与跨平台基础
1. 作为桌面用户，我希望关闭 ADM 主窗口后程序自动缩入系统托盘且后台 `adm-daemon` 持续运行，以便正在进行的 **Download Task**、定时 **Queue** 与浏览器扩展捕获不会中断。
2. 作为桌面用户，我希望重复启动 ADM 时自动聚焦已有主窗口而不是弹出多个重复实例，以便避免端口冲突和数据库竞争。
3. 作为 Windows / macOS / Linux 用户，我希望三端拥有完全一致的功能集（托盘、通知、原生目录选择器、代理读取、开机自启、Native Host 注册、关机/休眠），以便切换系统时零学习成本。
4. 作为普通用户，我希望在设置页一键安装/卸载 Chrome、Edge、Brave 与 Firefox 的 Native Messaging Host 并实时看到守护进程、WebSocket、Native Host 与 FFmpeg 的健康状态灯，以便无需任何命令行或注册表操作即可开箱使用。
5. 作为前端开发者，我希望所有桌面界面功能都严格通过 `adm-daemon` 暴露的统一本地 WebSocket JSON 协议交互，以便未来可以零核心重写地将 `egui` 界面替换为 Tauri v2 前端。
6. 作为老版本用户，我希望升级后旧版数据库中的任务与设置自动完成带版本号的平滑迁移（异常时自动备份为 `.bak`），以便历史记录和配置不会丢失。

### 捕获、确认与下载引擎
7. 作为浏览器用户，我希望点击下载链接被扩展拦截后弹出独立的 **Download Offer** 确认弹窗，先探测文件大小、真实文件名和续传支持，再由我决定修改文件名、目标 **Category**/目录、归属 **Queue**、立即开始、稍后下载或取消退回给浏览器。
8. 作为高频下载用户，我希望在设置中能开启“跳过 **Download Offer** 确认弹窗直接静默开始”开关，以便批量点击链接时不被频繁打断。
9. 作为桌面用户，我希望即使主界面处于关闭/隐藏状态，浏览器发来 **Download Offer** 时也能自动唤起轻量确认弹窗（或按静默设置直接入队开下），以便不错过任何捕获。
10. 作为用户，我希望每个 **Category** 绑定独立的默认本地保存目录并支持自定义扩展名与新增分类，以便视频、音频、压缩包、程序和文档自动归档整齐。
11. 作为用户，我希望下载中的文件先写入 `.admpart` 临时文件并在完成后原子重命名为目标文件名，以便不会误打开未下载完的损坏文件。
12. 作为用户，我希望目标目录已存在同名文件时默认自动递增重命名（如 `file (1).zip`），并可在设置或 **Download Offer** 弹窗里切换覆盖、跳过或询问，以便不会意外覆盖已有重要文件。
13. 作为用户，我希望开启全局 **Speed Limiter** 后所有正在运行的直链与 **Media Stream** **Download Task** 共同遵守同一个总带宽上限，并能在工具栏一键开关限速器，以便下载时不卡顿会议或视频。
14. 作为用户，我希望还能为单个 **Download Task** 设置独立限速上限，使其同时受全局共享配额和单任务上限约束，以便给低优先级大文件单独控速。
15. 作为用户，我希望通过网页 POST 表单触发的文件下载也能被浏览器扩展捕获请求体并交由 ADM 正确下载，以便登录态导出报表或网盘 POST 直链不再失败。
16. 作为用户，我希望当某条连接假死或长期无数据时引擎能自动检测超时、断开重连并把剩余 **Segment** 交由健康连接窃取，以便不再卡死在 99%。
17. 作为用户，我希望按域名配置独立最大连接数限制，以便对限制单 IP 并发数的站点自动降连防封禁。
18. 作为网盘与临时链接用户，我希望在已过期（如 403/410）的未完成 **Download Task** 上点击 **Address Refresh** 后自动打开原来源网页并让扩展捕获新链接与新 Cookie，保留本地已下载的 **Segment** 或 **Media Fragment** 无缝续传（同时支持手动粘贴新 URL 替换）。

### 协议、代理与凭据
19. 作为企业或自建服务用户，我希望在 **Site Login** 中为指定域名配置 HTTP Basic/Digest/NTLM 或 FTP/FTPS 用户名与密码，自动应用到匹配的 **Download Task** 与 **Grabber Project**。
20. 作为用户，我希望 **Site Login** 与代理密码随本地 SQLite 配置直接保存（无需配置系统密钥链），同时所有日志、诊断信息和 IPC 广播自动脱敏，以便配置便携且不泄露密码。
21. 作为用户，我希望下载引擎支持 FTP 与 FTPS（含匿名登录、密码登录、断点续传与多连接分段），以便像 IDM 一样直接高速下载 FTP 镜像资源。
22. 作为复杂网络环境用户，我希望代理设置支持直连、系统代理、PAC 自动代理脚本以及手动 HTTP/HTTPS/SOCKS5 代理，并支持按域名配置代理例外列表，以便内外网混合下载顺畅无阻。

### 队列、计划任务与批量工具
23. 作为重度下载用户，我希望系统严格区分 **Category**（管保存目录）与 **Queue**（管执行调度），提供默认主队列及无限自定义队列，并允许将任务任意移入/移出队列或拖拽调整顺序。
24. 作为用户，我希望每个 **Queue** 独立设置最大同时下载任务数，超出上限的任务自动处于 `Queued` 状态并在有空位时按序自动接棒，以便避免同时跑几十个任务拖垮带宽和磁盘。
25. 作为夜间挂机用户，我希望为每个 **Queue** 配置定时开始时间、定时停止时间以及队列全部完成后的系统动作（无操作 / 退出 ADM / 系统休眠 / 关机），以便睡前排好队自动下完关机。
26. 作为批量资源用户，我希望使用 **Batch Pattern**（如 `https://host/img_[001-100].jpg` 或 `[a-z]`）一键预览并批量生成一组 **Download Task** 入队，以便快速下载连载图片或编号归档。
27. 作为跨工具迁移用户，我希望支持从 `.txt` URL 列表和 IDM `.ef2` 文件批量导入/导出下载任务（包含 URL、Referer、Cookie 与说明），以便快速备份或迁移既有任务列表。

### 流媒体解析、混流与浏览器深度接管
28. 作为视频用户，我希望在浏览网页视频时于 `<video>` 右上角看到与网页样式隔离的 Shadow DOM 悬浮下载条，一键展开当前嗅探到的全部 **Media Variant**（含分辨率、码率、编码、独立音轨、字幕与预估大小）供我勾选下载。
29. 作为视频用户，我希望在设置中也可开启“跳过画质选择，始终自动下载最高画质”，以便一键快速开下。
30. 作为大体积视频下载用户，我希望 HLS/DASH **Media Stream** 下载时将每个 **Media Fragment** 逐片写入任务临时目录并持久化进度索引，使内存保持极低恒定占用，且暂停或崩溃重启后只补下未完成切片而不重头开始。
31. 作为现代视频站用户，我希望引擎支持 DASH `SegmentBase`（单文件 Range 索引）、HLS AES-128 解密、多音轨与字幕轨，并延续纯 Rust 优先（TS H.264+AAC / 标准 fMP4）+ FFmpeg 无损拷贝兜底（HEVC/VP9/AV1/MKV/WebM/FLV/字幕）的混流策略。
32. 作为浏览器用户，我希望扩展不仅按 `.m3u8`/`.mpd` 后缀嗅探，还能基于响应头 MIME、响应体内容特征以及可热更新的 JSON **Site Rule** 提取标题与真实音视频源，并在遇到 DRM 保护流时清晰灰显提示“受 DRM 保护，无法下载”。
33. 作为浏览器用户，我希望在 Chromium 系浏览器和 Firefox 上都能使用一致的扩展功能，包括右键“下载此链接/媒体”、“下载选中区域的链接”以及“下载此页面全部链接（弹出过滤勾选页批量入队）”。
34. 作为浏览器用户，我希望排除域名列表真正支持通配符（如 `*.update.microsoft.com`），且在桌面设置里修改捕获后缀、排除域名或 **Site Rule** 后实时生效无需重连扩展。
35. 作为跨平台浏览器用户，我希望在页内按住 `Alt`（macOS 为 `Option`）临时屏蔽 ADM 接管，按住可自定义的强制接管组合键（默认 `Alt+Shift` / `Option+Shift`）强制由 ADM 接管点击链接。

### 桌面交互、校验与站点抓取器
36. 作为桌面用户，我希望每个正在下载的任务都支持打开独立的任务进度窗口，查看剩余时间（ETA）、实时速率、单任务限速调节、每条连接的独立状态表（状态/已接收/速率）以及“此任务完成后打开文件/打开目录/关机”选项。
37. 作为桌面用户，我希望主任务列表具备右键上下文菜单（打开文件、打开所在文件夹、复制链接、查看/编辑属性、**Address Refresh**、重新下载、移动 **Category**/**Queue**、删除记录或同时删除本地文件）、顶部搜索框、点击表头排序、多选批量操作以及 ETA 与添加时间列。
38. 作为桌面用户，我希望可以开启剪贴板自动监听（复制符合规则的 URL 自动带去重地弹出 **Download Offer**）以及可选的桌面拖放悬浮窗（拖入链接或文本直接创建任务），并用系统原生目录框选择保存路径。
39. 作为安全敏感用户，我希望在新建或任务属性中核对文件的 MD5 / SHA-1 / SHA-256 哈希校验值，并在下载完成后收到系统原生通知（含可选提示音，点击直达文件/目录）或自动触发自定义后处理命令（支持 `{file}`、`{dir}`、`{category}` 占位符）。
40. 作为资料归档用户，我希望使用向导式的 **Grabber Project** 站点抓取器，从起始 URL 出发配置爬取深度（1～5 层）、域名范围、文件类型/大小过滤器与登录 Cookie，先在资源树预览并勾选需要的文件，再一键按“镜像原站目录结构”或“平铺目录”导入指定 **Queue** 下载。

## Implementation Decisions

### 架构与进程拓扑（遵循 ADR-0001、ADR-0002、ADR-0004）
- **单实例守护进程与瘦客户端解耦**：重构 `adm-daemon` 为唯一持有下载引擎、队列调度器、SQLite 数据库与 IPC 服务器的常驻后台单实例进程（跨平台文件锁/互斥锁防多开）；彻底移除 `adm-gui` 中内嵌的本地引擎与直连数据库逻辑，使 `adm-gui` 与 CLI 子命令全部成为连接 `adm-daemon` 的客户端。
- **双通道跨平台 IPC**：
  - 主协议层（`adm-ipc`）：本地回环 WebSocket（`ws://127.0.0.1:<port>`），强制校验随机高熵 Token 与受信任 Origin，采用带 `seq` / `reply_to` 关联的统一 JSON 请求/响应与实时事件广播协议，供 `adm-gui`、Chromium/Firefox 扩展以及未来 Tauri v2 前端直接复用。
  - 自动拉起与 CLI 通道：抽象跨平台本地 Socket（Windows Named Pipe / macOS 与 Linux Unix Domain Socket），供 `adm-native-host` 与 CLI 在守护进程未启动时自动拉起 `adm-daemon` 并转发消息。
- **跨平台系统抽象层（新增 `adm-platform` 模块/crate）**：统一封装 Windows / macOS / Linux 三端能力——本地 Socket、单实例锁、开机自启（Win Run 注册表 / macOS LaunchAgent / Linux XDG `.desktop`）、Native Messaging Host 自动安装与卸载（覆盖 Chrome/Edge/Brave/Firefox 三端路径）、系统代理与 PAC 检测、打开文件/定位文件夹、系统原生通知、系统休眠与关机、FFmpeg 自动探测。

### 领域状态机与 SQLite Schema 迁移（遵循 ADR-0005）
- **Download Task 生命周期状态机**：
  ```
  OfferPending --(accept: start)--> Queued / Probing --> Downloading --> [Remuxing] --> Completed
               --(accept: later)--> Paused (or Queued)
               --(reject)---------> [Returned to Browser, not persisted]
  Downloading / Probing / Remuxing --(pause / crash)--> Paused --(resume / Address Refresh)--> Queued / Probing
  Downloading / Probing / Remuxing --(fatal error)----> Failed --(retry / Address Refresh)---> Queued / Probing
  ```
- **带版本号的自动迁移（`schema_version`）**：在 `adm-store` 中引入顺序迁移机制（遇到无法恢复的损坏库先自动备份为 `.bak` 再重建），扩展表结构：
  - `tasks`：新增 `queue_id`、`queue_order`、`method`（GET/POST）、`post_body_b64`、`conflict_policy`、`expected_checksum`、`actual_checksum`、`referer`、`description`、`completed_at`、`error_message`、`media_selection_json`、`media_work_dir`。
  - `categories`：持久化名称、扩展名列表、独立默认保存目录、排序权重。
  - `queues`：持久化名称、最大并发任务数、定时开始/停止配置、完成后动作、当前运行状态。
  - `site_logins`：持久化域名匹配规则、协议（http/ftp）、用户名、密码（按 ADR-0005 本地持久化，严禁写入日志或未脱敏事件）。
  - `host_connection_rules`：持久化按域名自定义的最大连接数与代理例外规则。
  - `site_rules`：持久化可热更新的 JSON **Site Rule** 集合及版本号。
  - `grabber_projects`：持久化 **Grabber Project** 配置、爬取状态与最近预览结果。
  - `app_settings`：扩充确认弹窗开关、静默模式、默认冲突策略、全局 **Speed Limiter** 启用与速率、托盘关闭行为、剪贴板监听、拖放悬浮窗、自定义热键、提示音、后处理命令模板、FFmpeg 路径、PAC 地址与代理例外列表。

### 核心引擎与协议扩展（`adm-core` & `adm-daemon`）
- **真实两层 Speed Limiter**：在 `adm-daemon` 中维护全局共享的 `GlobalTokenBucket`，所有直链 **Segment** Worker 与 **Media Fragment** Worker 在拉流前必须先向全局桶申请配额，再向所属任务的独立 `TaskTokenBucket`（若配置）申请配额；支持运行时实时调整限速值与一键启用/停用。
- **连接健康与协议增强**：
  - 支持 `GET` 与 `POST`（携带表单/二进制 Body）请求下载；探测阶段尊重 POST 语义并在不可分片时优雅退回单流下载。
  - 增加连接假死（Stall）检测：单个 Worker 在阈值时间内零字节进度即主动中止并释放剩余 **Segment** 回调度器重试或被其他健康连接窃取。
  - 写入期统一落盘到 `<target>.admpart`，完成校验后再依据冲突策略（自动编号递增 / 覆盖 / 跳过 / 询问）执行原子重命名。
  - 集成 HTTP Basic/Digest/NTLM 认证匹配、PAC 自动代理求值与代理例外匹配、按域名最大连接数覆写。
  - 新增标准 FTP / FTPS 传输后端（支持凭据注入、`SIZE`/`REST` 断点续传与并发连接分段），复用同一套任务状态与全局 **Speed Limiter**。
- **队列调度器与 Address Refresh**：
  - `QueueScheduler` 监听任务状态变化与分钟级定时窗口，按每个 **Queue** 的 `max_concurrent` 与顺序自动将 `Queued` 任务提升为活动下载；队列全部完成后触发对应系统动作（带倒计时取消提示）。
  - **Address Refresh** 流程：标记目标 `task_id` 为“等待刷新捕获”状态，通知浏览器扩展打开原 `Referer` 页面并绑定短暂捕获窗口；当扩展捕获到新下载邀约时将其路由回原 `task_id`，更新 URL/Headers/Cookies 并复用本地既有 `.adm.json` 或 **Media Fragment** 目录继续下载。

### 流媒体与混流重构（`adm-media`，遵循 ADR-0003、ADR-0006）
- **先探测、后下载的两阶段接口**：
  - `probe_media(url, headers)` 返回 `MediaProbeResult`：协议类型（HLS/DASH）、标题建议、全部 **Media Variant** 列表（视频分辨率/帧率/码率/编码、独立音轨、字幕轨、预估大小）以及 `is_drm_protected` 标记。
  - 解析层补齐 DASH `SegmentBase`（单文件字节区间初始化与媒体索引）与多音轨/字幕轨解析。
- **分片落盘与真正断点续传**：
  - 每个流媒体任务分配持久化临时工作目录（记录 `manifest.json`、选中的 **Media Variant** 与逐片完成位图/清单），每个 **Media Fragment** 下载（及 AES-128 解密）后直接写盘，不再全量累积在内存。
  - 暂停或崩溃重启后扫描已落盘切片索引，跳过已完成切片只续传缺失切片，并接入全局与单任务 **Speed Limiter**。
  - 全部切片就绪后执行无损混流：优先纯 Rust（TS H.264+AAC → MP4、标准 fMP4 双轨合流），遇到 HEVC/VP9/AV1/MKV/WebM/FLV 或多字幕轨时自动调用探测到的 FFmpeg `-c copy`；混流完成并原子移入目标路径后清理临时切片目录。

### 浏览器扩展升级（`extension/`，遵循 ADR-0002、ADR-0006）
- **双浏览器构建产物**：共用核心 JS 逻辑，输出 Chromium MV3 与 Firefox MV3 两份清单；修正排除域名匹配为完整通配符匹配（`*.domain.com` 与精确匹配），接收 `adm-daemon` 推送的 `ConfigUpdated` 事件实时热更新扩展名、排除域名与 **Site Rule**。
- **通用多层嗅探 + Shadow DOM 悬浮条**：
  - 拦截 `webRequest.onBeforeRequest` 短期缓存 POST 请求体以支持 POST 下载接管。
  - 升级页面主世界 `fetch`/`XHR` 旁路读取，按响应头 MIME 与内容特征（`#EXTM3U`、`<MPD`、音视频流及 **Site Rule** JSON 提取器）发现 **Media Stream**，并识别 DRM 特征。
  - 在 `<video>` 容器右上角注入隔离的 Shadow DOM 悬浮下载条，点击后调用 `adm-daemon` 探测接口展示清晰度/音轨/字幕列表（DRM 流灰显并提示不支持），一键发起带选定 **Media Variant** 的下载。
- **右键批量抓链与跨平台热键**：新增“下载选中区域链接”与“下载此页面全部链接”（扩展内过滤勾选页，支持按扩展名/关键词筛选后批量入队）；支持 `Alt`/`Option` 临时屏蔽与可自定义强制接管热键。

### 桌面 GUI 与站点抓取器（`adm-gui` & `adm-daemon`）
- **薄客户端 GUI 补全（预留 Tauri v2 替换位）**：基于 `egui` 多 Viewport + 系统托盘 + 原生文件框实现全部核心界面——主列表（搜索、表头排序、多选、ETA、添加时间、右键菜单）、独立 **Download Offer** 确认弹窗、独立任务下载进度窗（每条连接实时状态明细表、单任务限速、完成后动作）、多 Tab 设置页（含分类目录、队列计划、代理/PAC、站点凭据、热键/后处理、一键浏览器集成与健康诊断）、**Batch Pattern** 对话框、`.txt`/`.ef2` 导入导出、剪贴板监听与可选拖放悬浮窗。
- **站点抓取器（Grabber Project）**：在 `adm-daemon` 实现多层级静态 HTML/CSS 爬虫（深度 1～5、同域/子域/外链控制、扩展名/大小过滤、Cookie 复用、并发与礼貌限速），通过 WebSocket 流式推送发现的资源树到 GUI 向导供用户勾选，并批量转为 **Download Task**（支持保持原站相对目录结构或平铺保存）。

## Testing Decisions

### 测试哲学
- 只测试模块对外暴露的**外部可观测行为与契约**（输入请求/网络响应 → 输出文件字节、事件流、数据库状态、平台抽象调用），不测试私有函数或内部数据结构细节，确保重构内部实现或未来切换 Tauri v2 前端时测试资产长期有效。

### 测试接缝与覆盖模块
1. **最高层主接缝 — `adm-daemon` 本地 WebSocket IPC + 本地模拟服务器（端到端集成测试）**：
   - 启动隔离的 `adm-daemon`（临时 SQLite + 临时下载目录 + Fake `OsPlatform`）和本地模拟 HTTP/HLS/DASH/FTP 服务器，测试客户端直接走真实 `adm-ipc` WebSocket 验证全链路：**Download Offer** 确认/拒绝、**Category** 归档与 `.admpart`/冲突重命名、全局+单任务 **Speed Limiter**、多 **Queue** 并发上限与定时调度、**Address Refresh** 续传、**Batch Pattern** 与 `.txt`/`.ef2` 导入导出、**Grabber Project** 抓取与目录镜像、配置热推送与密码日志/事件脱敏、Schema 迁移与坏库自动备份。
2. **复用现有中层接缝 — `adm-core` 与 `adm-media` 集成测试**：
   - 沿用 `adm-core` 现有的动态分片模拟服务器集成测试先例，补充验证 POST 下载、HTTP 认证、连接假死恢复、按域名连接上限、FTP/FTPS 断点续传与 PAC 代理路由。
   - 沿用 `adm-media` 现有的 DASH 与 TS→MP4 集成测试先例，补充验证 **Media Variant** 探测、DASH `SegmentBase`、**Media Fragment** 逐片落盘与中断续传（确认已下切片不重复请求）、DRM 识别与纯 Rust/FFmpeg 混流输出校验。
3. **薄边界接缝 — `OsPlatform` Fake 与扩展纯 JS 单元测试**：
   - 对系统级变更动作（关机、休眠、开机自启、Native Host 写入三端路径、通知、打开目录）通过 `OsPlatform` 抽象注入内存 Fake，验证 Windows / macOS / Linux 三端路径生成与调用契约而不污染宿主机。
   - 将浏览器扩展的通配符排除匹配、扩展名过滤、**Site Rule** 提取逻辑、**Download Offer** 超时回退与悬浮条清晰度数据组装抽为纯 JS 模块，使用 Node/Vitest 自动化测试覆盖。

## Out of Scope

- **Windows 内核 WFP 网络过滤驱动（`idmwfp.sys`）与全局系统进程 Hook**：明确不开发内核驱动，不拦截未安装浏览器扩展的第三方桌面软件流量（遵循 ADR-0002）。
- **旧版浏览器兼容层**：不做 IE BHO、旧版 Firefox XPCOM 插件。
- **Win32 原生透明悬浮按钮窗口**：统一用扩展内 Shadow DOM 悬浮条实现三端对等（遵循 ADR-0002）。
- **SFTP（SSH 文件传输协议）**：仅覆盖 HTTP/HTTPS 与 FTP/FTPS。
- **操作系统原生密钥链集成**：凭据统一本地 SQLite 持久化，不接入三端 Keychain/Secret Service（遵循 ADR-0005）。
- **DRM 版权保护流解密或绕过**：遇到 Widevine / FairPlay / PlayReady 仅识别并提示不可下载（遵循 ADR-0006）。
- **Site Grabber 动态 SPA 无头浏览器渲染**：不做内嵌 Chromium/Playwright 执行 JS 的动态整站抓取。
- **本次里程碑内直接重写为 Tauri v2 前端**：本阶段先在严格 IPC 解耦前提下以 `egui` 落地全量功能，同时确保协议与架构随时可零阻力接入 Tauri v2 前端（遵循 ADR-0001）。

## Further Notes

### 5 阶段增量交付路线图（每阶段独立编译、全量测试通过、可实际体验）
- **Phase 1 — 架构地基与核心引擎补强**：单实例 `adm-daemon` 与 `adm-gui` 纯 WebSocket 解耦、跨平台本地 Socket、Schema 版本迁移、真实全局+单任务 **Speed Limiter**、**Category** 独立目录、`.admpart` 与冲突策略、POST/HTTP 认证/假死检测/按域名限连、基础 **Queue** 并发上限（`Queued`）。
- **Phase 2 — 日常桌面交互与三端开箱即用**：系统托盘常驻、独立 **Download Offer** 确认弹窗、独立任务进度窗（连接明细/ETA/单任务限速）、右键菜单（打开文件/目录/属性/删除本地文件/搜索/排序/原生目录框）、剪贴板监听、拖放悬浮窗、哈希校验/通知/后处理命令、三端一键浏览器集成安装、开机自启与健康自检面板。
- **Phase 3 — 流媒体重构与浏览器深度接管**：**Media Fragment** 逐片落盘断点续传、DASH `SegmentBase`、**Media Variant** 探测与选择、Shadow DOM 视频悬浮下载条、通用响应体嗅探 + POST 捕获 + JSON **Site Rule** 热更新 + DRM 提示、**Address Refresh** 扩展联动、右键批量抓链、通配符排除修复与设置热推送、Firefox MV3 适配。
- **Phase 4 — 多队列计划任务与批量工具**：自定义多 **Queue**、定时启停调度器、全部完成后三端关机/休眠/退出、**Batch Pattern** 批量生成、`.txt`/`.ef2` 导入导出。
- **Phase 5 — FTP/FTPS、PAC 代理与站点抓取器**：FTP/FTPS 传输后端、PAC 代理与例外列表、**Site Login** 管理界面、多层级静态 **Grabber Project** 站点抓取向导（资源树预览勾选 + 目录镜像保存）。

### 关联领域文档
- 领域词典：`GLOSSARY.md`
- 架构决策：`docs/adr/0001` ～ `docs/adr/0006`
