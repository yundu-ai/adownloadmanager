# Spec: 创作者多账号平台发布与全平台字幕嗅探下载

Status: ready-for-agent

## Problem Statement

随着创作者和重度视频用户使用 ADM 收集国内外视频素材并进行整理、翻译参考或二次创作发布，当前 ADM 在「字幕获取」与「视频发布闭环」两个方向存在明显缺口：

1. **主流视频站字幕获取断层**：现有媒体管线仅能解析 HLS/DASH 清单内部声明的单条字幕轨且只能随视频内嵌封装；面向 B 站（需登录态与 WBI 签名的 `player/wbi/v2` BCC 字幕、多 P 切换）、YouTube（人工字幕、ASR 自动字幕、130+ 语种 `&tlang=` 自动翻译字幕及带 `pot` 校验的 `timedtext`）以及常见网页外挂字幕（`<track>`、独立 `.vtt`/`.srt`/`.ass`/`.ttml`），用户既无法在悬浮条一键嗅探与多语言下载，也无法自动转换为播放器通用的 `.srt`/`.vtt` 或双语对照字幕；当直连受阻时，缺少平滑的本地 CLI 兜底与 DownSub 一键回流通道。
2. **仅字幕或受限视频页无法触达入口**：在 YouTube MSE 加密分片流或受 DRM 保护的视频页面上，由于未嗅探到可下载的视频清单，浏览器悬浮下载条保持隐藏，导致用户无法便捷获取页面上公开可用的 **Subtitle Track**。
3. **缺少从下载/本地成品到 B 站与抖音的多账号发布闭环**：用户下载完素材或完成本地剪辑后，仍需频繁切换浏览器标签与不同创作者账号手动上传、重填标题与转载来源链接；同时官方 `douyin-open-cli` 现阶段仅提供扫码认证与只读能力、`bilibili-cli` 仅支持文字动态与字幕读取而缺少视频投稿能力，用户希望在 ADM 内获得一套架构统一、支持单平台多账号隔离、当前开箱可用且能随官方 CLI 升级平滑演进的发布工作台。

## Solution

作为独立于 `.scratch/idm-complete-tauri/` 的新里程碑（界面直接面向 ADR-0011 确立的 Dioxus 0.7 Desktop 纯 Rust 桌面端 `crates/adm-desktop/` 与 MV3 浏览器扩展，字幕嗅探部分与 Ticket 11 平滑协同衔接），在坚守单实例守护进程（ADR-0001）、统一本地 WebSocket IPC（ADR-0004）、声明式规则热更新与 DRM 边界（ADR-0006）、无损流拷贝边界（ADR-0003）以及零无头浏览器边界（ADR-0008）的前提下，交付两大闭环能力：

- **全平台 **Subtitle Track** 嗅探、自动翻译、纯 Rust 归一化与两级兜底（遵循 ADR-0010）**：
  - 在浏览器扩展与 `adm-daemon` 中将 **Subtitle Track** 提升为一等资源，扩展声明式 **Site Rule** 字段并内置极薄协议处理器，完整覆盖通用层（`<track>`、独立网络字幕、HLS/DASH 内嵌轨）、YouTube 专项层（人工/ASR/130+ 语种自动翻译 + `pot` 关联）与 B 站专项层（多 P CC/AI 字幕）。
  - 悬浮条升级为在检测到可下载媒体流或至少 1 条 **Subtitle Track** 时即显示，兼容纯字幕页与 DRM 视频页并存展示；支持多语言独立下载、随视频联动下载（标准同名侧车文件或 FFmpeg 无损软封装）、纯 Rust 格式归一化（默认 `.srt`，自动去重 YouTube 滚动 ASR 行，保留 `.ass`/`.ssa` 样式）与可选双语合并输出。
  - 主链路获取失败或非浏览器场景下，依次回退至可选本地 CLI（`bilibili-cli` / `yt-dlp`）与「通过 DownSub 下载字幕」浏览器跳转，并通过扩展短时定向接管会话自动收回下载的字幕文件。
- **多账号创作者平台发布工作台与外部工具中心（遵循 ADR-0009）**：
  - 在 `adm-daemon` 引入统一的 **Publish Adapter** 抽象与独立持久化的 **Publish Account**、**Publish Task** 领域模型，支持同一用户在 B 站与抖音各自管理多个独立隔离的 **Publish Account**（按账号隔离凭据目录并完整支持便携模式）。
  - B 站视频投稿接入原生二进制 `biliup`（支持多 P、封面、分区、标签、自制/转载来源自动回填与定时发布），可选接入 `bilibili-cli` 承接文字动态发布与账号/字幕辅助；抖音接入官方 `douyin-open-cli` 承接多账号扫码登录、状态检查并预留官方上传命令适配位，在官方上传接口上线前提供「复制整理文案 + 系统文件管理器定位视频 + 一键打开抖音创作者中心」人工衔接。
  - 在 Dioxus 桌面端设置页构建「外部工具中心」，主安装包保持零捆绑，提供原生二进制（`biliup`、`douyin-open-cli`、`yt-dlp`）的一键下载托管、SHA256 校验与升级，以及 `bilibili-cli` 的环境探测与一键复制安装指引。

## User Stories

### 全平台字幕嗅探、YouTube 自动翻译与格式归一化
1. 作为通用视频网站用户，当我浏览包含 HTML `<track>` 标签、独立 `.vtt`/`.srt`/`.ass`/`.ssa`/`.ttml`/`.dfxp` 请求或 HLS/DASH 内嵌字幕的视频页时，我希望扩展自动嗅探出所有 **Subtitle Track** 并在悬浮条与 Popup 中清晰列出，以便一键下载字幕。
2. 作为 YouTube 用户，我希望在播放视频时能同时看到原声人工字幕、ASR 自动生成字幕以及 YouTube 自动翻译字幕三组分区，其中自动翻译区默认置顶我常用的目标语言（如简体中文、繁体中文、英文、日文、韩文）并支持折叠搜索全部 130+ 种语言，以便快速获取目标语言字幕而免受百余条选项刷屏。
3. 作为 YouTube 用户，当我选择的自动翻译字幕在直连 `timedtext` 时遇到 `pot` 校验失效、返回空响应或 403/429 限流时，我希望系统自动无缝回退到本机已安装的 `yt-dlp`，若未安装则在界面清晰高亮「通过 DownSub 下载字幕」一键入口，以便始终能顺利拿到字幕。
4. 作为 B 站用户，当我观看含 CC 字幕或 AI 字幕的视频（含多 P 分集视频切换）时，我希望扩展自动复用我浏览器中的 B 站登录态与 WBI 签名捕获当前分 P 的全部字幕轨，并在下载后自动把 B 站 BCC JSON 转换为标准 `.srt` 或 `.vtt`，以便直接导入播放器或剪辑软件。
5. 作为观看加密或 MSE 分片视频（如 YouTube 或 DRM 页面）的用户，即使当前页未能嗅探到可下载的视频直链或视频受 DRM 保护灰显，只要页面存在可用 **Subtitle Track**，我也希望在视频右上角看到悬浮条并直接下载字幕或呼出 DownSub 入口。
6. 作为资料整理与学习用户，我希望既能将 1 条或多条不同语言的 **Subtitle Track** 单独作为独立 **Download Task** 批量下载，也能在下载视频时勾选伴随字幕，按需选择保存为同名侧车文件（`<视频名>.<语言码>.<格式>`）或由 FFmpeg 无损软封装进容器。
7. 作为外语视频观众与二创用户，我希望在设置页配置默认字幕输出格式（`.srt` 默认 / `.vtt` / 保留原始格式），让系统在纯 Rust 转换阶段自动规整并去重 YouTube ASR 的滚动重叠字幕行、完整保留 `.ass`/`.ssa` 特效样式，并在一次勾选 2 条语言轨道时可选额外生成一份按时间轴对齐的双语对照合并字幕（`.<语言1>-<语言2>.srt`）。
8. 作为使用桌面端直接粘贴视频链接或遇到小众视频站的用户，我希望在桌面端新建任务或字幕面板中也支持输入视频链接直接通过本地 CLI（`bilibili-cli` / `yt-dlp`）拉取字幕，或在无法抓取时一键在默认浏览器打开 `https://downsub.com/?url=...`。
9. 作为通过 DownSub 兜底下载字幕的用户，当我从悬浮条、Popup 或桌面端点击跳转 DownSub 并在该标签页点击下载 `.srt`/`.vtt`/`.txt` 时，我希望浏览器扩展在短时定向接管会话有效期内自动接管该下载，并自动套用原视频标题与默认目录交由 `adm-daemon` 保存，同时不影响平时浏览其他网站下载普通文本文件。
10. 作为站点规则维护者，我希望通过热更新声明式 **Site Rule**（新增字幕 URL、JSON 路径、正则与协议处理标签）即可应对 YouTube、B 站及其他站点的接口字段变更，无需重新打包浏览器扩展。

### 多账号管理与外部工具中心
11. 作为同时运营多个自媒体矩阵号的创作者，我希望在 ADM 中为 B 站与抖音各自添加、命名、标记默认、刷新状态、重新授权与删除任意数量的 **Publish Account**，每个账号的登录会话严格相互隔离且互不覆盖，以便随时按目标账号分发内容。
12. 作为使用 B 站双工具（`biliup` 投稿 + `bilibili-cli` 动态/查询）的创作者，我希望可以在同一个 B 站 **Publish Account** 下独立或联合完成两个工具的扫码登录与状态查看，无需手动维护多份目录或环境变量。
13. 作为在 U 盘或多台电脑间迁移配置的便携模式用户，我希望在 `--data-dir` 或 `portable.flag` 模式下，所有托管外部工具与各个 **Publish Account** 的隔离凭据目录全部随 ADM 数据目录统一存放与迁移。
14. 作为不熟悉命令行的桌面用户，我希望在 Dioxus 桌面端设置页的「外部工具中心」一目了然地看到 `biliup`、`douyin-open-cli`、`yt-dlp` 与 `bilibili-cli` 的安装状态、版本号、平台兼容性与路径，并能对前三个原生单文件二进制一键托管下载、完成 SHA256 完整性校验与一键升级；对依赖 Python ≥ 3.10 的 `bilibili-cli` 能自动探测可用性并提供一键复制的安装命令。
15. 作为在 Linux `arm64` 等存在上游工具限制环境下的用户，我希望工具中心明确告知 `douyin-open-cli` 当前设备 SDK 的平台限制，并自动保持人工衔接发布入口可用，避免无提示报错。

### 创作者平台发布工作台
16. 作为内容整理者，我希望在已完成的视频 **Download Task** 右键菜单或详情抽屉中一键点击「发布到平台」，打开自动预填视频路径、标题与来源页 URL（转载链接）的发布草稿窗，确认元数据后再发起发布。
17. 作为本地剪辑创作者，我希望在 Dioxus 桌面端侧边栏的「发布中心」直接拖入或选取任意本地视频文件（支持为 B 站一次选取多个本地文件组成多 P 投稿），自由选择 1 个或多个目标平台及各自对应的 **Publish Account** 发起发布。
18. 作为高频工作流用户，我希望在新建视频下载任务时可以勾选「下载完成后自动弹出预填发布草稿窗」，在保证每次投稿必须经由我人工审核确认的前提下省去手工查找成品文件的步骤。
19. 作为 B 站 UP 主，我希望在发布草稿表单中完整配置标题、分区（`tid`）、标签（`tag`）、简介、自定义封面图、自制/转载声明及转载来源 URL、定时发布时间（`dtime`）与分 P 顺序，提交后实时查看 `biliup` 上传进度与日志，支持取消、失败重试并直达已发布稿件链接；此外还可按需通过 `bilibili-cli` 快捷发布或删除纯文本 B 站动态。
20. 作为抖音创作者，我希望在官方 `douyin-open-cli` 尚未开放视频上传接口期间，使用同一套草稿表单维护标题、话题标签、封面与选定的抖音 **Publish Account**，点击执行后系统自动将格式化文案复制到剪贴板、在系统文件管理器中选中该视频文件并在浏览器打开抖音创作者中心，且把该 **Publish Task** 记录为待人工确认状态供我标记完成或随时重试；当 `douyin-open-cli` 后续开放直传接口后，无需改变我的使用习惯即可直接切换为后台上传。
21. 作为一次向多个平台或多个账号同时分发的创作者，我希望在提交统一草稿后，系统自动为每个目标平台及选定 **Publish Account** 拆分为独立的 **Publish Task**，各自独立跟踪状态、进度与错误信息，单个平台失败不影响其余平台完成，且关闭桌面窗口时后台 `adm-daemon` 持续完成上传任务。
22. 作为刚下载完外语视频与翻译字幕并准备二创发布的用户，我希望在发布草稿页关联了同名侧车字幕或含软字幕视频时看到清晰提示，说明 B 站/抖音转码会剥离 MP4 软字幕、若需画面展示翻译字幕应先使用剪辑工具压制后再选取成品文件发布，避免发布后才发现画面无字幕。

## Implementation Decisions

### 1. 架构边界与里程碑衔接（遵循 ADR-0001、ADR-0003、ADR-0004、ADR-0006、ADR-0008、ADR-0009、ADR-0010、ADR-0011）
- **单核心守护进程**：**Subtitle Track** 归一化/下载调度、**Publish Account** 隔离凭据管理、外部工具托管以及 **Publish Task** 执行全部由 `adm-daemon` 独占承载；Dioxus 0.7 桌面端与 MV3 浏览器扩展继续通过本地 WebSocket IPC（`adm-ipc`）通信，不直连 SQLite 或绕过守护进程执行外部发布工具。
- **里程碑关系**：本规格作为独立新里程碑规划，全部桌面端交互页面直接面向 Dioxus 0.7 Desktop（`crates/adm-desktop/`，ADR-0011）实现；浏览器扩展侧字幕嗅探直接承接并扩充 Ticket 11 的悬浮面板底座。
- **无损边界坚守**：遵循 ADR-0003，本期字幕下载与视频联动严格停留在无损层（独立文件、同名侧车文件、FFmpeg 无损软字幕封装），不引入重编码硬压字幕管线。

### 2. 领域状态机、SQLite Schema 迁移与 IPC 契约演进
- **Publish Task 生命周期状态机**：
  ```
  Draft --(user confirm, direct CLI adapter)--> Queued -> Uploading -> Published
        --(user confirm, manual handoff)------> PendingManual --(user mark done)--> Published
  Uploading --(cancel / error)----------------> Failed --(user retry)--> Queued -> Uploading
  PendingManual --(cancel)--------------------> Failed
  ```
- **SQLite 顺序 Schema 迁移（`adm-store`）**：
  - `publish_accounts`：持久化 `id`、`platform`（`bilibili` | `douyin`）、`alias`（用户备注名）、`is_default`、`credential_dir_key`（相对 ADM 数据目录的隔离目录键）、`biliup_auth_status`、`bili_cli_auth_status`、`douyin_cli_auth_status`、`remote_uid`、`remote_nickname`、`remote_avatar_url`、`expires_at`、`last_checked_at`、`created_at`、`updated_at`（严禁存储 Cookie/Token 原文）。
  - `publish_tasks`：持久化 `id`、`platform`、`account_id`（外键关联 `publish_accounts`）、`adapter_kind`（`biliup` | `bilibili_cli_dynamic` | `douyin_open_cli` | `douyin_manual_handoff`）、`content_kind`（`video` | `text_dynamic`）、`source_task_id`（可选关联 `tasks.id`）、`media_files_json`（单文件或多 P 文件列表）、`cover_path`、`title`、`metadata_json`（分区 `tid`、标签、简介、自制/转载、转载来源 URL、定时发布 `dtime`、动态正文等）、`status`、`progress_percent`、`uploaded_bytes`、`total_bytes`、`remote_id`、`remote_url`、`error_message`、`logs_tail`、`created_at`、`updated_at`、`published_at`。
  - `tasks`：增量扩展 `subtitle_attachments_json`（记录随视频联动下载的多条 **Subtitle Track** 及交付模式 `sidecar` | `soft_embed`、双语合并选项）与 `open_publish_draft_on_complete` 布尔标记。
  - `app_settings`：增量扩展字幕偏好（默认输出格式 `srt` | `vtt` | `raw`、常用自动翻译语言列表、是否默认勾选双语合并、是否允许本地 CLI 字幕兜底）与外部工具配置（各工具自定义路径覆盖、托管工具安装根目录）。
- **声明式 `Site Rule` 扩展（`adm-ipc` & `adm-store`）**：
  - 在现有 `SiteRule` 结构中追加向后兼容的可选字段：`subtitle_url_patterns`、`subtitle_json_paths`、`subtitle_regexes`、`subtitle_protocol`（`generic` | `youtube_timedtext` | `bilibili_bcc`），同步预置 YouTube 与 B 站默认声明式字幕规则并沿用既有 `ConfigUpdated` 热同步推送机制。
- **统一 IPC 契约升级（`adm-ipc`）**：
  - 字幕领域：上报页内嗅探到的 **Subtitle Track** 列表、请求守护进程探测或 CLI 兜底拉取字幕、下载单条/多条独立字幕（含可选双语合并）、触发并查询 DownSub 定向接管会话。
  - 外部工具中心：查询全部外部工具状态/版本/平台支持情况、发起原生二进制托管安装/升级（附带实时下载与校验进度广播）、保存自定义路径。
  - 多账号与发布领域：**Publish Account** 列表查询/创建/更新备注/设默认/删除、发起与取消二维码登录（推送二维码图片数据或路径与轮询状态）、刷新登录态校验；**Publish Task** 创建（支持一次提交多平台多账号草稿由守护进程拆分）、查询列表与详情、实时进度与日志事件广播、取消、重试、标记人工衔接完成、触发创作者中心衔接动作（复制文案 + 定位文件 + 打开网址）。

### 3. 多平台字幕嗅探、归一化与两级兜底（`extension/`、`adm-media`、`adm-daemon`）
- **扩展三层嗅探引擎**：
  - 通用层：扫描页面 DOM `<video>`/`<audio>` 下 `<track kind="subtitles|captions">` 元素；监听 `fetch`/XHR 与 `webRequest` 捕获 `.vtt`/`.srt`/`.ass`/`.ssa`/`.ttml`/`.dfxp` 及 `text/vtt`、`application/ttml+xml` 响应；与既有 HLS `#EXT-X-MEDIA:TYPE=SUBTITLES` 及 DASH 文本 `AdaptationSet` 探测结果合并去重。
  - YouTube 专项层：在页面主世界按 `Site Rule` 捕获 `ytInitialPlayerResponse` 与 `/youtubei/v1/player` 中的 `playerCaptionsTracklistRenderer`（提取 `captionTracks` 区分人工与 ASR、提取 `translationLanguages`），同时旁路记录播放器真实发出的 `/api/timedtext` 请求上下文（保留 `pot`、签名与查询参数）；用户选择翻译语言时，优先基于带 `pot` 的真实源轨 URL 动态构造 `&tlang=<lang>&fmt=json3|vtt` 请求。
  - B 站专项层：在页面主世界按 `Site Rule` 旁路拦截携带 WBI 签名与登录态的 `api.bilibili.com/x/player/wbi/v2` 响应（随分 P 切换自动刷新当前分 P 轨道），提取全部 CC 与 AI 字幕元数据与 `subtitle_url`。
- **悬浮面板与 Popup 交互升级**：
  - 悬浮条可见条件放宽为「检测到可下载媒体流 **或** 至少 1 条 **Subtitle Track**」；当视频被判定为 DRM 保护时保留灰色 DRM 提示，同时在下方独立渲染可用字幕下载区与 DownSub 入口。
  - 字幕区按「原生/人工字幕」「自动生成（ASR）」「自动翻译（YouTube）」三组展示，自动翻译区置顶设置页配置的常用语言并附带可搜索折叠列表；支持多选独立下载（勾选 2 条时显示双语合并开关）以及视频下载时的侧车/内嵌联动选择。
- **纯 Rust 字幕归一化引擎（`adm-media`）**：
  - 解析 B 站 BCC JSON、YouTube `json3` 与 `vtt`（对滚动增量重叠字幕按时间窗与文本前缀去重合并）、TTML/DFXP、WebVTT、SRT；按用户设置输出标准 `.srt`、`.vtt` 或保留原始格式，对 `.ass`/`.ssa` 样式特效字幕默认原样透传；实现双语时间轴对齐合并器，将两条轨道按时间重叠区间合成为上下双行 `.srt`/`.vtt`。
  - 文件命名规范：侧车文件采用 `<视频主文件名>.<语言码>.<扩展名>`，独立下载采用 `<规整后视频标题>.<语言码>.<扩展名>`，双语合并采用 `<主文件名>.<语言1>-<语言2>.<扩展名>`。
- **两级兜底与 DownSub 定向接管**：
  - 第一级（可选本地 CLI）：当直连字幕请求返回空体、403/429 或用户直接提交页面 URL 时，若已启用且本机可用，B 站优先尝试 `bilibili-cli`（利用已登录账号或匿名读）提取字幕，YouTube 及其他站点调用 `yt-dlp` 拉取指定语种/自动翻译字幕并送入同一归一化流程。
  - 第二级（DownSub 浏览器跳转）：在悬浮条、Popup 与桌面端提供「通过 DownSub 下载字幕」动作，向默认浏览器打开 `https://downsub.com/?url=<URL编码后的视频链接>`；扩展同步在 `chrome.storage.session` 中登记一条 15 分钟有效期的定向接管会话（记录来源 Tab、原视频标题、目标保存目录），精准拦截从该 DownSub 页面发起的 `.srt`/`.vtt`/`.txt` 下载并以原视频标题规整保存，不修改全局 `default_capture_extensions`。

### 4. 多账号发布适配器、凭据隔离与外部工具治理（`adm-daemon`、`adm-platform`、`crates/adm-desktop/`）
- **按账号隔离的外部 CLI 运行器（`adm-daemon` + `adm-platform`）**：
  - 所有外部工具调用统一经由守护进程的无 Shell 参数化子进程运行器执行（杜绝命令注入），强制统一超时控制、取消信号传递与 stdout/stderr 结构化进度解析。
  - 凭据隔离路径统一落在 `<ADM数据目录>/publish/accounts/<account_id>/` 下（Unix 目录权限 `0700`，文件权限 `0600`）：
    - **`biliup` 适配器**：通过 `-u <account_dir>/biliup-cookies.json` 隔离登录与多 P 投稿，支持扫码登录二维码输出、多上传线路选择、`--title`/`--tid`/`--tag`/`--desc`/`--cover`/`--copyright`/`--source`/`--dtime` 完整参数及实时上传进度回传。
    - **`bilibili-cli` 适配器**：通过覆写子进程环境变量 `HOME`（macOS/Linux）或 `USERPROFILE`（Windows）指向 `<account_dir>/bili-home` 隔离 `.bilibili-cli/credential.json`，支持账号状态查询（`--json`/`--yaml`）、扫码登录、纯文本动态发布/删除与 B 站字幕兜底。
    - **`douyin-open-cli` 适配器**：通过环境变量 `DOUYIN_OPEN_CLI_AUTH_DIR=<account_dir>/douyin-auth` 与 `--key-dir` 隔离多账号登录态，接入 `auth login --begin`（返回二维码图片路径给 Tauri 界面渲染）→ `--complete`、`auth status`、`auth logout` 与已发布作品只读查询；在官方发布命令落地前，视频发布走 `douyin_manual_handoff` 通道（复制格式化标题/标签至剪贴板、在系统文件管理器高亮定位视频、打开 `creator.douyin.com` 并记录 `PendingManual` 状态）；在 `douyin-open-cli` 发布接口就绪后通过同一适配器能力开关无感切换为直传。
- **外部工具中心治理**：
  - 托管安装目录位于 `<ADM数据目录>/tools/<tool_name>/`（原生兼容便携模式），优先检测顺序为：用户自定义路径 → ADM 托管目录 → 系统 `PATH`。
  - 原生单文件二进制（`biliup`、`douyin-open-cli`、`yt-dlp`）通过官方发布源拉取对应 OS/Arch 发行包，强制完成 SHA256 摘要比对后原子解压就位；`douyin-open-cli` 在 Linux `arm64` 下明确标记设备 SDK 不可用并引导使用人工衔接；`bilibili-cli` 执行 Python ≥ 3.10 与 `bili` 命令探测并提供一键复制安装命令。
- **Dioxus 0.7 桌面端交互面（`crates/adm-desktop/`）**：
  - 侧边栏新增「发布中心」与「多账号管理」视图，设置页新增「字幕偏好」与「外部工具中心」分组。
  - 发布草稿弹窗同时作为从已完成 **Download Task**（含「下载完成自动弹出」开关）或本地文件发起发布的统一入口，支持多平台、多账号勾选与按平台折叠的差异化元数据区，并对携带外挂/软字幕的视频展示无损边界提示。

## Testing Decisions

### 测试哲学
- 坚持**行为驱动、黑盒优先**：只断言对外可观测行为（字幕输出文件内容与时间轴、SQLite 持久化状态、IPC 事件流、外部 CLI 调用的参数与隔离环境、UI 交互反馈），不耦合私有函数实现细节。
- 最大限度复用仓库现有 5 个测试接缝，仅在外部 CLI 子进程边界新增 1 个高层 Fake 接缝以实现全离线、确定性、免风控的端到端测试。

### 核心测试接缝（Seams）
1. **最高层后端主接缝 — `adm-daemon` 本地 WebSocket IPC + 本地模拟服务器（复用现有集成测试框架）**：
   - 沿用隔离守护进程测试框架（临时 SQLite + 便携 `--data-dir` + 本地模拟 HTTP 服务器），端到端验证：**Subtitle Track** 独立多语言下载、随视频侧车与软封装、双语合并输出、YouTube `timedtext` 返回空体/403 时的两级兜底切换、多账号 **Publish Account** 创建/默认切换/删除与隔离目录权限、多平台草稿拆分为独立 **Publish Task**、上传进度/失败重试/取消及人工衔接闭环、外部工具托管下载的 SHA256 校验（含校验失败拒绝落盘）。
2. **字幕归一化与混流接缝 — `adm-media` 集成测试（复用现有测试框架）**：
   - 使用真实样本文本与边界时间轴验证 B 站 BCC JSON、YouTube `json3` / 滚动重叠 `vtt`、TTML、SRT、ASS 转换与样式保留、双语时间轴对齐合并，以及多侧车命名与 FFmpeg 无损软封装行为。
3. **外部 CLI 运行器 Fake 接缝 — `OsPlatform` / `ExternalToolRunner` 抽象（在现有 `OsPlatform` Fake 接缝上扩展）**：
   - 通过内存 Fake 外部工具运行器模拟 `biliup`、`bilibili-cli`、`douyin-open-cli`、`yt-dlp` 的版本检测、二维码登录轮询、上传进度流、错误码与平台不支持状态，断言守护进程传入的参数数组与按 **Publish Account** 隔离的 `-u` / `DOUYIN_OPEN_CLI_AUTH_DIR` / `HOME` 环境变量严格隔离无串号，且绝不拼接 Shell 命令。
4. **浏览器扩展纯逻辑接缝 — 扩展 Node 自动化测试（复用现有 `*.test.mjs` 先例）**：
   - 验证扩展版 `Site Rule` 字幕提取、YouTube `playerCaptionsTracklistRenderer` + `timedtext` `pot`/`tlang` 组装与三组分类、B 站 `player/wbi/v2` 多 P 字幕解析、仅字幕页与 DRM 页的悬浮面板渲染模型，以及 DownSub 15 分钟定向接管会话的匹配、重命名与过期清理。
5. **Dioxus 0.7 Desktop 状态机与真实守护进程 WebSocket 端到端验证（复用 ADR-0011 `adm-desktop` 测试接缝）**：
   - 使用 Rust 单元测试验证发布中心、多账号切换、工具中心与字幕偏好在 `adm-desktop` 状态与 reducer 中对真实 `adm-ipc` 消息的消费与视图模型推导；通过连接隔离测试 `adm-daemon`（装配 Fake CLI 运行器）的 `IpcClient` 端到端测试验证多账号扫码流转、草稿提交拆分、进度/重试/人工衔接状态更新、字幕偏好与工具安装校验闭环。

## Out of Scope

- **视频重编码与画面硬烧录字幕**（坚守 ADR-0003 无损流拷贝边界；用户如需画面硬字幕可先经外部剪辑软件压制后再于发布中心选取成品上传）。
- **无头浏览器（Playwright / Puppeteer）驱动创作者中心网页自动上传或自动化点击 `downsub.com`**（遵循 ADR-0008 与 ADR-0010）。
- **无人值守静默自动发布到社交平台**（所有发布必须经由用户人工确认草稿与自制/转载声明）。
- **在主安装包内预捆绑 `biliup`、`douyin-open-cli`、`yt-dlp` 或 Python 运行时**（采用外部工具中心按需托管下载与环境探测）。
- **在已退场的旧 `egui`（`adm-gui`）或已废弃的 Tauri v2 壳层中开发界面**（桌面端界面统一在 ADR-0011 确立的 Dioxus 0.7 Desktop `crates/adm-desktop/` 中实现）。
- **DRM 版权加密视频流解密或绕过**（遵循 ADR-0006；DRM 页面仅放行公开 **Subtitle Track** 下载）。
- **内置大语言模型自动翻译或语音转文字（ASR）字幕生成引擎**（本期聚焦嗅探与下载平台已有字幕及 YouTube 原生自动翻译字幕）。

## Further Notes

### 建议分阶段增量交付路径（后续经 `/to-tickets` 拆分为垂直切片工单）
- **Phase A — 字幕协议底座与纯 Rust 归一化**：`adm-media` 字幕解析/归一化/双语合并引擎、`Site Rule` 字幕字段扩展、IPC 字幕下载与侧车/软封装调度及单元测试。
- **Phase B — 浏览器扩展全平台字幕嗅探、自动翻译与 DownSub 闭环**：通用层 + YouTube 专项层 + B 站专项层嗅探、纯字幕/DRM 悬浮条升级、三组语言分组与常用翻译语种、两级兜底（CLI 回调与 DownSub 定向接管会话）。
- **Phase C — 外部工具中心与多账号隔离底座**：`adm-platform` 参数化外部 CLI 运行器、原生二进制托管下载与 SHA256 校验、多 **Publish Account** 存储与按账号目录隔离（`biliup`、`bilibili-cli`、`douyin-open-cli`）及扫码登录闭环。
- **Phase D — 发布工作台端到端闭环（B 站投稿/动态 + 抖音衔接与预留位）**：`Publish Task` 持久化与多平台草稿拆分、`biliup` 进度上传与重试、`bilibili-cli` 文字动态、`douyin-open-cli` 状态查询与创作者中心一键衔接，以及 Tauri v2 发布中心、多账号管理、工具中心与字幕设置页端到端验收。

### 关联领域文档
- 领域词典：`GLOSSARY.md`（已同步新增 **Subtitle Track**、**Publish Account**、**Publish Task**、**Publish Adapter**）
- 架构决策记录：`docs/adr/0009-external-publish-adapters-and-account-isolation.md`、`docs/adr/0010-multi-platform-subtitle-sniffing-and-fallbacks.md`
- 协同前置规格：`.scratch/idm-complete-tauri/spec.md`（特别是 Ticket 11 悬浮面板升级与 Phase 3 Tauri v2 桌面端）
