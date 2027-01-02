# 02 · 浏览器扩展与流媒体混流

> 覆盖音视频分离流无声与不同步、推荐流串轨下错视频、扩展内存泄漏、CORS 响应头报错及交互反馈缺失。

---

### MEDIA-01 · 抖音等分离流先无声后音画不同步：双轨 fMP4 缺少样本表、`tfdt` 偏移与推荐流 `l=` 串轨

`batch` 2026-12-20 · `severity` 高 · `status` 部分解决 · `source` magent:01a26a18-081b-7232-97e9-eaf1d0dfbd18 (orig L211-488, 2026-12-12) · magent:01a27756-03f5-7780-9dec-e7aa0ae43ec8 (orig L277-505, 2026-12-15)

- **1. 现象**：问题分两阶段暴露。第一阶段用户下载的抖音 `47 MB` 视频完全无声（`afinfo` 无法打开音频流）；补齐音视频配对后，用户在第二阶段直接指出：“你下载的抖音视频 音画不同步啊 你自己测过没有啊？”。
- **2. 排查过程**：
  - 第一阶段解析本地成片 MP4 盒子结构，发现仅含 1 条 `vide`/`avc1` 轨，源地址为 `/media-video-avc1/`——抖音网页端采用音视频分离 fMP4，且旧扩展默认 `512 KB` 过滤阈值把 50–400 KB 的短视频音轨直接丢弃。
  - 第二阶段复盘发现此前单元测试只测过极简合成 fMP4，未覆盖真实抖音分离流，且存在**前后端两条叠加根因**：① 后端 `mp4_mux/fmp4.rs` 仅拼接原始 `moof + mdat`，缺少标准样本表（`stts`/`ctts`/`stss`/`stsc`/`stsz`/`stco`）与 `mfra`，在 QuickTime / Finder / 剪映等 AVFoundation 播放器中发生漂移；音视频首片 `tfdt` 时间原点未对齐，fMP4 的 `elst` 哨兵时长（`0` 或 `u32::MAX`）与 B 帧负 `trun` v1 CTS 未标准化，`scale_duration` 整除截断引入抖动。② 前端抖音推荐流同次 API 返回的多条不同视频共享日志参数 `l=`，旧 `stream_pairing.js` 把 `l=` 当作精确同视频 `groupKey` 加 1000 分，且 MSE `boundBlobUrl` 未同步给 `background/index.js`，导致多条视频互相配错音轨。
- **3. 方案讨论**：候选方案是强制依赖外部 FFmpeg 重封装；考虑本机无 FFmpeg 且须遵循 ADR-0003 纯 Rust 优先原则，最终采纳双侧根治：后端新增纯 Rust 无损反分片标准 MP4 混流器 `mp4_mux/defrag/` 输出 faststart 交织 MP4，前端将 `l=` 降级为弱批次提示并按 `boundBlobUrl` 严格隔离音视频配对。
- **4. 解决与验证**：新增 `crates/kernel/adm-media/src/mp4_mux/defrag/`（`mod.rs`、`extract.rs`、`tables.rs`、`tests.rs`），支持对齐初始 `tfdt`（亚秒级偏移走 `elst`、超 1 秒归零）、校准跨分片 `tfdt` gap、保留 `trun` v1 负 CTS 与修复哨兵 `elst`；扩展侧通过 `media_blob_bound` 将 MSE 绑定实时同步给后台并放宽伴随音轨至 `≥ 8 KB`。实测 `adm-media` 32 项 Rust 测试与扩展 70 项测试通过（`1b7b981`）。**未验证项**：宿主机未安装 `ffmpeg`/`ffprobe`，未在真实浏览器实网录制抖音成片做人工听感验收。
- **预防措施**：流媒体混流器输出面向桌面播放器时优先生成标准交织 `moov + mdat` MP4，避免仅靠裸 fMP4 拼接；单元测试必须构造非零 `tfdt` 起始偏移、跨分片时间空洞、负 CTS B 帧与哨兵 `elst` 用例；多视频流配对严禁把平台请求级日志参数当作唯一视频标识。
- 📎 摘录：[evidence.gz](./evidence.gz) → MEDIA-01

---

### MEDIA-02 · 抖音推荐流「张冠李戴」下错首屏视频，且曾退回网页 `<title>` 与硬编码 `.mp4`

`batch` 2026-12-20 · `severity` 高 · `status` 部分解决 · `source` magent:01a26b2f-3ebe-7260-9697-0b74719d426d (orig L692-882, 2026-12-12..13)

- **1. 现象**：用户先指出抖音文件名仍退回网页 `<title>` 且把所有格式强制改成 `.mp4`；修复命名后，用户下载 `篮球答案 - 裁判驱赶球迷出场...#WCBA展开.mp4`，打开后画面却是完全无关的另一条视频。
- **2. 排查过程**：
  - 命名阶段查出三处问题：`builtin.douyin/plugin.js` 在字段缺失时仍回退读取 `req.page_title` 并硬编码 `stem + ".mp4"`；`manifest.json` 漏配推荐流 `aweme_list.*` 路径；后台 `webRequest` 推送 `tab_media_detected` 后 `content/index.js` 未调用 `captureEnricher.markTargetAndSchedule()` 触发富化。
  - 下错视频阶段直接查询本地 `~/Library/Application Support/ADM/adm.db` 任务记录，发现落盘任务 URL 带 `is_ssr=1&dy_q=1797131650`，早于下单时间 3 分钟——正是刚打开抖音首屏预加载的第 1 条视频。根因三条叠加：① `shadow_panel.js` 一旦默认选中列表第 1 条，`selectedMediaUrl` 在用户往下刷视频时永久锁死在首屏第 1 条；② `applyEnrichmentToTabMedia` 把当前活跃视频的文件名贴给了同标签页全部历史流；③ 简介 DOM 未清洗末尾「`展开`」按钮文字。
- **3. 方案讨论**：候选方案是在扩展里硬编码抖音 DOM/URL 规则；受 ADR-0006/0012 禁止扩展站点硬编码约束，最终采纳通用 MSE 底层物理指纹绑定方案，适用于抖音、B 站、YouTube 等所有多视频信息流。
- **4. 解决与验证**：新增 `extension/content/mse_hook.js` 与 `extension/media/active_binding.js`，对 `fetch`/`XHR` 媒体分片前 32 字节及 MP4 盒头提取指纹并与 `MediaSource` / `SourceBuffer.appendBuffer` 关联，精确绑定当前活跃 `<video>.currentSrc (blob:)` 与真实流 URL；切视频时解锁重选并仅富化当前视频流；新增 `detectNativeExtension` 保留 `.webm`/`.flv`/`.mov`/`.m4a` 原生后缀；抖音插件移除 `page_title` 回退并清洗「`展开`/`收起`」。通过扩展 62 项测试（含 3 视频推荐流模拟 `active_binding.test.mjs`）及 `adm-daemon` 22 项插件集成测试（`994a449`、`3444e8f`）。
- **预防措施**：SPA 推荐流单标签页存在多条预加载流时，选中态与插件富化必须绑定到当前活跃 `<video>` 的实际 `currentSrc` / MSE 物理流，严禁按标签页群发覆写文件名；文件扩展名由每条候选流自身的 MIME 与容器决定，插件无格式上下文时仅返回主干名。
- 📎 摘录：[evidence.gz](./evidence.gz) → MEDIA-02

---

### MEDIA-03 · 全网 `fetch` 无界 `resp.clone()` 与无节流 `MutationObserver` 导致标签页卡死与内存泄漏

`batch` 2026-12-20 · `severity` 高 · `status` 部分解决 · `source` magent:01a27756-03f5-7780-9dec-e7aa0ae43ec8 (orig L4-276, 2026-12-15)

- **1. 现象**：用户强烈反馈浏览网页极度卡顿并出现内存泄漏：“`apps/extension` 你写的脚本巨卡，直接给人家搞得内存泄漏了”。
- **2. 排查过程**：全量审计 `apps/extension` 内容脚本与后台缓存，定位到三组严重性能与内存根因：
  1. `content/document.js` 对全网所有 `application/json`、`text/plain`、`application/xml` 响应无条件执行 `resp.clone().text()`，并对所有二进制视频分片执行 `resp.clone().body.getReader()`。底层 `ReadableStream.tee()` 遇到 SSE 流式响应、长轮询或高频分片时会双倍缓冲数据并阻止流回收；且每次 `XHR.send()` 反复挂载新匿名 `load` 闭包。
  2. 扩展在 `*://*/*` 且 `all_frames: true` 注入，`content/shadow_panel.js` 在每个页面与 iframe 启动即挂载 Shadow DOM，对 `document.body` 开启无节流 `{ childList: true, subtree: true }` `MutationObserver` 和捕获阶段全局 `scroll` 监听，每次变动同步 `querySelectorAll("video, audio")` + `getBoundingClientRect()` 写 `style`，在弹幕/信息流页面持续触发强制同步回流；且 `<video><track src>` 每次 DOM 变动都重复上报 `subtitles_sniffed` 形成 IPC 死循环。
  3. 后台无界内存容器：`PostRequestCache` 按 100 条 × 8 MiB 上限且同步 Base64 全网 POST（峰值可达数百 MB）；`BlobBindingTracker` 淘汰 `blobToUrls` 时漏删 `urlToBlob`；`pairTabMediaEntries` 存在 $O(N^2)$ 重复 `new URL()` 解析。
- **3. 方案讨论**：放弃“全网预嗅探再过滤”模式，改为按需懒挂载与规则门控：无匹配规则的 JSON/SSE 零 `resp.clone()`，无媒体时不挂载 Shadow DOM 也不启动监听。
- **4. 解决与验证**：实现懒挂载/隐藏即 `disconnect()`、`requestAnimationFrame` 合批与脏检查、规则门控与首块取消 `reader.cancel()`、XHR 单共享监听器、`PostRequestCache` 总字节预算与延迟 Base64、各 `Map`/`Set` 容量上限与切页回收。新增 `apps/extension/tests/performance_memory.test.mjs`，实测 67 项扩展测试、构建、`oxlint`、`oxfmt` 全部通过（`1b7b981`）。
- **预防措施**：注入 `*://*/*`（尤其 `all_frames: true`）的扩展脚本严禁无条件 `resp.clone()` 文本/流式响应；禁止在未确认页面存在媒体前开启全树 `MutationObserver` 或同步布局读写；所有内存缓存必须同时设置条数上限、总字节预算与切页/TTL 清理逻辑。
- 📎 摘录：[evidence.gz](./evidence.gz) → MEDIA-03

---

### MEDIA-04 · 跨域 XHR 调用 `getResponseHeader("content-range")` 触发浏览器原生控制台报错

`batch` 2026-12-20 · `severity` 低 · `status` 已验证解决 · `source` magent:01a26b2f-3ebe-7260-9697-0b74719d426d (orig L768-777, 2026-12-13)

- **1. 现象**：用户贴出浏览器控制台持续报错：`@extension/content/document.js this.getResponseHeader("content-range") Refused to get unsafe header "content-range"`。
- **2. 排查过程**：确认跨域 `XMLHttpRequest` 响应若未通过 `Access-Control-Expose-Headers` 暴露 `Content-Range` 或 `Content-Length`，直接调用 `xhr.getResponseHeader("content-range")` 会由浏览器内核直接向 DevTools 控制台输出错误日志，即使外层包裹 `try/catch` 也无法静默。
- **3. 方案讨论**：直接取消前端读取会损失同源/已暴露响应头的大小信息；依据 WHATWG XHR 规范，`xhr.getAllResponseHeaders()` 仅静默返回当前 CORS 策略允许读取的响应头集合，绝不触发安全告警。
- **4. 解决与验证**：在 `extension/content/document.js` 新增 `readXhrHeaders(xhr)`，先调用 `this.getAllResponseHeaders()` 解析为小写键映射表，再从中按需读取 `content-type`/`content-range`/`content-length`；未暴露给前端的响应头仍由后台 `webRequest.onHeadersReceived` 补齐。重建双端扩展并通过 58 项扩展测试，提交于 `deb7bcf`。
- **预防措施**：浏览器页面主世界脚本拦截第三方跨域 XHR 时，读取非 CORS 安全列表响应头必须经 `getAllResponseHeaders()` 过滤后再访问，避免直接调用 `getResponseHeader()` 污染宿主页面控制台。
- 📎 摘录：[evidence.gz](./evidence.gz) → MEDIA-04

---

### MEDIA-05 · 视频点击下载绕过确认弹窗无可见反馈，悬浮条挡内容且扩展外泄 `X-ADM-*` 内部头

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a26a18-081b-7232-97e9-eaf1d0dfbd18 (orig L502-718, 2026-12-12) · magent:01a26b84-38d1-7882-8cfb-bfbcfb96b361 (orig L3-226, 2026-12-12) · magent:01a27756-03f5-7780-9dec-e7aa0ae43ec8 (orig L277-505, 2026-12-15)

- **1. 现象**：三个关联交互与协议卫生问题先后暴露：① 用户点击悬浮条下载视频后 ADM 不弹窗、页面无提示，“用户根本不知道点了生没生效”；② 悬浮条固定定位遮挡网页内容无法拖动；③ 代码评审发现扩展 `media/filter.js` 把内部字段 `X-ADM-Category`、`X-ADM-Subdirectory`、`X-ADM-Metadata` 塞进了下载请求的 HTTP `headers`。
- **2. 排查过程**：逐段追踪点击链路发现 4 处缺口：① 悬浮条与 Popup 点击视频时直接发送 `download_media` / `download_file`，绕过了触发 `OfferWindow` 与 `launch_gui()` 的 `offer_download`；② `auto_open_progress_window` 默认值为 `false`；③ `shadow_panel.js` 仅直播录制弹 Toast，普通点播静默关闭菜单且 `.catch(() => {})` 吞错；④ macOS 上 `set_focus()` 无法在焦点位于 Chrome 时把 ADM 窗口拉到前台。同时在评审中查出 `capture_engine.js` 混入抖音 `aweme_detail`/`modal_id` 硬编码，且内部元数据误经 HTTP 请求头透传给远端站点。
- **3. 方案讨论**：统一将常规点播视频与音视频配对流收口到 `OfferDownload`（支持静默模式直下），直播录制保持即时开录并带双端 Toast 反馈；悬浮条补齐 Pointer Events 拖拽与边缘防裁切方向；内部元数据全部改为 `OfferDownloadRequest` 顶层结构化 IPC 字段。
- **4. 解决与验证**：扩展 `OfferDownload` 支持 `media_selection`/`remux_backend` 与顶层 `category`/`subdirectory`/`plugin_metadata`，移除全部 `X-ADM-*` 请求头；macOS `show_and_focus_window` 调用 AppKit `activateIgnoringOtherApps(true)` 并默认开启 `auto_open_progress_window`；悬浮条新增拖拽手柄、按站记住位置、双击复位与隐藏态 Toast。通过 `paired_media_offer_e2e`、50→70 项扩展测试与 0 `X-ADM-*` 头回归断言（`1c62e1a`、`4ae5faa`、`1b7b981`）。
- **预防措施**：扩展向守护进程传递的内部元数据严禁混入 `headers` 字典（防止随出站 HTTP 请求泄漏给第三方服务器）；任何用户触发的异步 IPC 动作均须提供可见成功/失败反馈，禁止空 `.catch(() => {})` 吞错。
- 📎 摘录：[evidence.gz](./evidence.gz) → MEDIA-05
