# Internet Download Manager (IDM) 完整架构与实现原理学习报告

> [!NOTE]
> **研究范围与边界**：本报告基于 `D:\DownloadApps\Internet Download Manager` 的静态 PE 元数据、REA PE 资源解析（`rea inspect-pe-resources`）、Chrome MV3 扩展包（`IDMGCExt.crx`）、COM 类型库（`idmantypeinfo.tlb`）、驱动配置（`idmwfp.inf`）以及对运行中进程 `PID: 32352` 的只读元信息观测整理而成。全程聚焦**软件工程与下载器架构设计**，不包含任何授权校验、DRM、反篡改或漏洞分析内容。

---

## 1. 宏观架构总览

IDM 并不是一个“单文件下载器”，而是一套经过 20 余年演进的 **原生 C++/Win32/MFC 多进程 + 插件化 + 内核网络过滤** 系统。其核心设计哲学是：**极致轻量、零重型框架依赖（无 Electron / 无外部 FFmpeg）、核心引擎与外围捕获解耦**。

在 `PID: 32352` 的实际运行观测中，主程序 `IDMan.exe` 为 32 位 x86 原生进程（运行在 Windows WOW64 下），仅 **7 个线程**、常驻内存（Working Set）仅 **~60.3 MB**，磁盘大小仅 **6.7 MB**。

```mermaid
flowchart TD
    subgraph Browser["浏览器侧 (Chrome / Edge / Firefox)"]
        DOM["页面 MAIN World: document.js<br/>Hook XHR / fetch / ReadableStream.tee"]
        CS["Content Script: content.js<br/>DOM 观测 / 站点 DSL / 视频坐标追踪"]
        BG["Service Worker: background.js<br/>downloads 拦截 + webRequest 嗅探"]
        DOM <-->|"window.postMessage"| CS
        CS <-->|"chrome.runtime.Port"| BG
    end

    subgraph IPC["双通道跨进程通信 (IPC) 与捕获层"]
        WFP["内核驱动: idmwfp64.sys (IDMWFP 服务)<br/>Windows Filtering Platform 流过滤"]
        NM["用户态监控: IDMNetMon64.dll<br/>WebSocket 127.0.0.1:1001 + 窗口事件"]
        HOST["Native Messaging: IDMMsgHost.exe<br/>com.tonec.idm (stdio 降级通道)"]
        BROKER["COM / 权限桥接: idmBroker.exe & MediumILStart.exe"]
        HOOK["全局键鼠钩子: idmmkb.dll<br/>Alt 屏蔽 / Ins 强制接管"]
    end

    subgraph Core["核心主程序: IDMan.exe (x86 C++/MFC)"]
        PIPE["IPC 接收: idmnmcl.dll + Named Pipe<br/>\\\\.\\pipe\\IDMNetworkMonitor.*"]
        COM["COM 自动化服务: IDMan.CIDMLinkTransmitter"]
        ENGINE["自定义下载引擎<br/>Winsock2 + OpenSSL + HTTP/1.1 & HTTP/2 + 动态分片"]
        STORE["持久化与索引<br/>DwnlData 临时分片 + idmindex.dll (SQLite3)"]
        UI["Win32/MFC 界面 + 托盘 + 调度器 + 站点抓取"]
    end

    subgraph Media["媒体解析、悬浮窗与混流层"]
        PRS["流媒体解析: IDMVMPrs.dll<br/>libxml2 + DASH MPD / HLS M3U8"]
        CONV["原生无 FFmpeg 混流: idmvconv.dll<br/>TS/AAC/FLV/MP4/MKV/WebM Remux"]
        BTN["原生视频悬浮窗: idmbrbtn64.dll<br/>Win32 GDI + AlphaBlend 置顶按钮"]
        MIME["文件类型识别: idmftype.dll + IDMFType.dat"]
    end

    BG -->|"首选 WS: ws://127.0.0.1:1001"| NM
    BG -.->|"降级 stdio"| HOST
    WFP <-->|"\\.\IDMWFP"| NM
    NM -->|"Named Pipe"| PIPE
    HOST -->|"COM CoCreateInstance"| COM
    BROKER --> COM
    HOOK --> UI
    PIPE --> ENGINE
    COM --> ENGINE
    ENGINE --> STORE
    ENGINE --> PRS
    ENGINE --> CONV
    ENGINE --> MIME
    UI --> BTN
```

---

## 2. 模块全量拆解（基于实测 PE 导出/导入表）

安装目录中的核心可执行文件与 DLL 按职责可清晰划分为 **7 大子系统**：

| 子系统 | 关键文件（32/64 位） | 架构 / 大小 | 实测核心能力与关键 API / 导出函数 |
| :--- | :--- | :--- | :--- |
| **1. 主程序与核心引擎** | `IDMan.exe` | x86 / 6.7 MB | 静态链接 MFC UI（437 个 PE 资源含 106 个对话框、174 张位图）；延迟加载 `WS2_32.dll` 实现自定义网络栈；动态加载 `libssl.dll`/`libcrypto.dll`；暴露 COM 类 `CIDMLinkTransmitter` |
| **2. TLS 与代理辅助** | `libssl.dll`, `libcrypto.dll`, `oldjsproxy.dll` | x86 / 2.2 MB | 自带 OpenSSL 实现 TLS（不依赖系统 Schannel 版本差异）；`oldjsproxy.dll` 提供 PAC 代理脚本（`InternetInitializeAutoProxyDll`）解析；内置 Brotli / gzip / deflate 解压 |
| **3. 浏览器扩展与 IPC** | `IDMGCExt.crx`, `IDMEdgeExt.crx`, `idmmzcc3.xpi`, `IDMMsgHost.exe`, `IDMMsgHost.json`, `idmnmcl.dll` | JS (MV3) + x86 | 扩展支持 WebSocket (`ws://127.0.0.1:1001`) 与 Native Messaging (`com.tonec.idm`) 双通道；`idmnmcl.dll` 导出 `InitNMC2`, `SendDwnlResult2`, `GetCks`, `SendUnblock` |
| **4. 系统级网络与键鼠监控** | `idmwfp64.sys` (`idmwfp32/AA.sys`), `IDMNetMon64.dll`, `idmmkb.dll`, `IEMonitor.exe` | x64/ARM64/x86 | `IDMWFP` 内核驱动（本机实测状态 `Running / Automatic`）调用 `fwpkclnt.sys` (`FwpsCopyStreamDataToBuffer0`, `FwpsStreamInjectAsync0`, `FwpsFlowAssociateContext0`) 与 `WskRegister`；`IDMNetMon64.dll` 承载 WebSocket 服务并通过 `\\.\pipe\IDMNetworkMonitor.*` 与主程序通信；`idmmkb.dll` 导出 `InstallHook`/`NeedForce`/`NeedPrevent` |
| **5. 视频嗅探、解析与混流** | `IDMVMPrs64.dll`, `idmvconv.dll`, `idmbrbtn64.dll` | x64/x86 | `IDMVMPrs` 内嵌 `libxml2` 并导出 `GetMPDParserInfo`/`Parse1` 解析 DASH/HLS/HTML；`idmvconv.dll` 零外部依赖原生混流（`ConvertTsToMp4_withProgress`, `MuxMP4AndMKVToMKV_withProgress`, `ConvertFlvToMp4`, `NormalizeWebmAudioStream_withProgress`）；`idmbrbtn64.dll` 用 GDI + `AlphaBlend` 绘制浏览器视频右上角原生悬浮按钮（`CreateIDMButton3`） |
| **6. 持久化、索引与抓取** | `idmindex.dll`, `IDMGrHlp.exe`, `idmftype.dll` + `IDMFType.dat` | x86/x64 | `idmindex.dll` 内嵌完整 **SQLite3**（导出 `sqlite3_*`）；`IDMGrHlp.exe` 负责站点抓取（Site Grabber）；`idmftype.dll` 导出 `IDMExtensionForMimeType`/`IDMFileType` 做 MIME↔扩展名判定 |
| **7. Shell / COM / 权限桥接** | `IDMShellExt64.dll`, `idmBroker.exe`, `MediumILStart.exe`, `IDMIntegrator64.exe`, `idmfsa.dll`, `idmantypeinfo.tlb` | x86/x64 | `MediumILStart.exe` 解决高权限安装器降权启动中完整性级别（Medium IL）进程问题；`idmBroker.exe` 与 `idmfsa.dll`（RPC Proxy/Stub）负责跨完整性级别 COM 代理；`idmantypeinfo.tlb` 定义 `ICIDMLinkTransmitter` / `ICIDMLinkTransmitter2` |

> [!TIP]
> 目录中还保留了历史兼容模块（如 `idmtdi*.sys` 旧版 XP/Vista TDI 驱动、`IDMIECC*.dll` / `downlWithIDM*.dll` / `IDMGetAll*.dll` / `IEExt.htm` 等 IE BHO 与旧版 Firefox XPCOM 插件 `idmmzcc7*.dll`）。你在开发现代下载器 `ADM` 时**完全不需要实现这些历史遗留层**。

---

## 3. 核心原理深度拆解

### 3.1 自定义网络栈与动态分片引擎（为什么 IDM 这么快？）

从 `IDMan.exe` 的导入表与 `.rdata` 协议特征可以**直接证实**一个关键事实：

- `IDMan.exe` 虽然延迟加载了 `WININET.dll`，但**只导入了 7 个 URL/Cookie 工具函数**（`InternetCrackUrlA`、`InternetCanonicalizeUrlW`、`InternetCombineUrlA`、`InternetGetCookieA`、`InternetSetCookieA` 等），**完全没有调用 `HttpOpenRequest` / `HttpSendRequest`**！
- 真正发包的是延迟加载的 **原生 Winsock2 (`WS2_32.dll`)**（`socket`, `connect`, `ioctlsocket`, `select`, `send`, `recv`, `getsockopt`, `setsockopt` 等 23 个函数），配合动态加载的 **`libssl.dll` / `libcrypto.dll` (OpenSSL)**。

#### 为什么自己写 HTTP/1.1 + HTTP/2 协议栈而不是用系统 WinHTTP？
1. **精细控制连接与并发上限**：系统 WinINet/WinHTTP 对同主机并发连接数、重试策略、TCP 缓冲区和代理认证有隐式限制；自研协议栈可自由实现每任务 8/16/32 连接与自定义限速（Token Bucket / 接收节流）。
2. **完整的协议支持**：`.rdata` 中实测存在：
   - **HTTP/1.1** (`%s %s HTTP/1.1`, `Connection: Keep-Alive`, `Transfer-Encoding: chunked`)
   - **HTTP/2** (`PRI * HTTP/2.0` 与会话 Flood 保护检测，支持多路复用与现代 CDN)
   - **代理穿透**：HTTP `CONNECT %s:%ld HTTP/1.1`、SOCKS4/SOCKS5（含 `Socks5ProxyDNS` 远程 DNS 解析）、FTP 代理
   - **内容编码**：下载正文时显式发 `Accept-Encoding: identity`（防止服务器 gzip 压缩导致 `Content-Length` 与 `Range` 字节偏移错位！），仅在请求网页/清单时支持 `gzip, deflate, brotli`
3. **动态分片（Dynamic Segmentation / Work-Stealing）机制**：
   在 `.rdata` 中观测到三类 Range 请求模板：
   - `Range: bytes=0-`（探测首连接并检查是否返回 `206 Partial Content` + `Content-Range`）
   - `Range: bytes=0-%I64d`（有界分片）
   - `Range: bytes=%I64d-`（开放式尾部分片！）
   - 配合 `If-Range:`、`ETag:`、`If-Match:` 做断点续传一致性校验，避免服务端文件变更导致拼出损坏文件。

   **核心算法思想（动态窃取，而非静态等分）**：
   - 传统下载器把 100MB 静态切成 8 份（每份 12.5MB），如果第 7 条连接卡死或慢速，其余 7 条连接干等。
   - IDM 的做法是：**不预先固定结束点**（或动态重切）。当某条连接先完成自己的区间时，调度器找到当前**剩余未下载字节数最多的活跃区间**，从中点一分为二：把前半段的结束边界缩短，把后半段交给刚空闲的线程发起新的 `Range: bytes=<mid>-` 请求（且尽可能复用 `Keep-Alive` 连接）！
   - 临时数据按任务存放在 `%APPDATA%\IDM\DwnlData\<user>\` 下分片文件，全部完成后顺序合并（Rebuild）为目标文件。

---

### 3.2 现代浏览器接管机制（MV3 扩展 + 双通道 IPC）

从 `IDMGCExt.crx` 解包分析的 `manifest.json`（Manifest V3, v6.43.18）、`background.js`、`content.js`、`document.js` 完整还原了 IDM 在现代 Chrome/Edge 下的工作流：

```mermaid
sequenceDiagram
    participant Page as 网页 MAIN World (document.js)
    participant CS as Content Script (content.js)
    participant BG as Background SW (background.js)
    participant NetMon as IDMNetMon64.dll / IDMMsgHost.exe
    participant IDM as IDMan.exe

    Note over BG,NetMon: 1. 建立连接（双通道降级）
    BG->>NetMon: 首选 WebSocket ws://127.0.0.1:1001<br/>Subprotocol: plugin.v3.internetdownloadmanager.com
    BG-->>NetMon: 失败则降级 connectNative("com.tonec.idm") -> IDMMsgHost.exe
    NetMon->>IDM: 转发至 Named Pipe \\.\pipe\IDMNetworkMonitor.* 或 COM
    IDM-->>BG: 下发配置（扩展名白名单、排除域名、站点解析 DSL 规则）

    Note over BG,IDM: 2. 文件下载接管（适配 MV3 无阻塞 webRequest）
    BG->>BG: downloads.onCreated -> 立即 downloads.pause(id)
    BG->>BG: downloads.onDeterminingFilename 匹配白名单/排除列表
    BG->>BG: 读取 chrome.cookies + proxy.settings + Referer + UA
    BG->>IDM: 发送自定义协议帧 MSG#seq#13#... (URL/Cookie/Headers/POST Body)
    alt IDM 决定接管 (reply == 3)
        IDM-->>BG: 确认接管并弹出下载对话框
        BG->>BG: downloads.cancel(id) 取消浏览器内置下载
    else 用户取消或拒绝接管
        IDM-->>BG: 拒绝接管
        BG->>BG: downloads.resume(id) 恢复浏览器下载
    end

    Note over Page,IDM: 3. 流媒体嗅探与原生视频悬浮按钮
    Page->>Page: Hook XHR / fetch / Response.body.tee() 读取 M3U8/MPD/JSON
    Page->>BG: 注入标记头 Accept: application/vnd.t1c.pxr-<id>（BG 剥离并关联请求）
    Page->>CS: window.postMessage 上报嗅探到的清单文本/元信息
    CS->>BG: ResizeObserver + IntersectionObserver 上报 <video> 精确坐标与遮挡状态
    BG->>IDM: 发送窗口位置、DPI 缩放、视频矩形 (MSG type 6/7/9)
    IDM->>IDM: 调用 idmbrbtn64.dll 在浏览器视频上方绘制原生悬浮下载按钮
```

#### 值得学习的 5 个精妙工程细节（全部来自实测 JS 源码）：

1. **自定义紧凑二进制/文本混合协议（`background.js` `rb` 类）**：
   格式为 `MSG#<seq>#<type>#<subtype>#<flags>:<arg0>:<arg1>...,<key>=<len>:<value>;`，天然支持异步请求/响应 `seq` 关联、二进制 `ArrayBuffer/Blob` 透传与 15 秒心跳保活。
2. **MV3 下优雅接管下载**：
   Chrome MV3 移除了阻塞式 `webRequestBlocking`。IDM 改为监听 `downloads.onCreated` **先暂停**（`downloads.pause`），等 `downloads.onDeterminingFilename` 拿到真实文件名与 MIME、异步取完 `chrome.cookies` 后询问 `IDMan.exe`；若 IDM 接管则 `downloads.cancel`，否则 `downloads.resume`。同时监听 `webRequest.onBeforeRequest(["requestBody"])` 缓存 POST 表单数据，实现 **POST 请求文件下载也能接管**！
3. **不破坏页面的 `fetch` / `XHR` 响应旁路嗅探（`document.js`）**：
   为了在浏览器拿不到 `webRequest` 响应体的限制下解析 HLS `.m3u8`、DASH `.mpd` 和视频站播放配置 JSON，`document.js` 注入页面主世界 Hook `XMLHttpRequest` 与 `window.fetch`。对于流式 `Response.body`，巧妙地用 **`ReadableStream.prototype.tee()`** 复制一份流异步解码，**原流毫发无损地交还给网页播放器**！
4. **规则热更新 DSL（`content.js` 函数 `t()`）**：
   `IDMan.exe` 会在握手后把不同视频网站的 DOM 提取规则通过 `MSG type=18` 下发给 `content.js`。`content.js` 内置了一套极简选择器 DSL（`$<` 向上 closest、`$> `向下 querySelector、`$=` 读属性、`$@` 读文本等），因此视频网站改版时只需要更新规则数据，无需频繁重新提交审核浏览器扩展！
5. **为什么 IDM 的“下载该视频”悬浮条不会被网页 CSS 遮挡？**
   它根本不是注入网页的 `<div>`！`content.js` 通过 `getBoundingClientRect()`、`overflow: hidden` 裁剪计算、顶栏 `position: fixed` 检测以及 `elementsFromPoint()` 遮挡检测算出视频在屏幕上的真实可见矩形，配合 `system.display` DPI 缩放传给桌面端，由 **`idmbrbtn64.dll` 用 Win32 顶层半透明窗口（`AlphaBlend`）直接贴在视频窗口右上角**。

---

### 3.3 系统级捕获兜底：WFP 内核驱动 + 全局键鼠钩子

对于没有安装扩展的浏览器或第三方桌面客户端，IDM 提供了两层 OS 级兜底：

- **`idmwfp64.sys`（Windows Filtering Platform 驱动，服务名 `IDMWFP`）**：
  在 `idmwfp.inf` 中注册为 `SERVICE_FILE_SYSTEM_DRIVER`（依赖 `BFE` Base Filtering Engine，开机自启）。导入 `fwpkclnt.sys` 的 `FwpsCopyStreamDataToBuffer0` / `FwpsStreamInjectAsync0` / `FwpsFlowAssociateContext0` 与 `ntoskrnl!PsSetLoadImageNotifyRoutine`，能够在 TCP 流层识别进程名与 HTTP/FTP 流量并配合用户态 `IDMNetMon64.dll` 接管（包括拦截并路由 `0.1.0.1:1001` 虚拟本地 WebSocket 通信）。
- **`idmmkb.dll`（全局键鼠钩子）**：
  通过 `SetWindowsHookExA` 监听热键状态（`NeedForce` / `NeedPrevent` / `GetAltState` / `GetCtrlState`），实现经典交互：**按住 Alt 点击链接强制不触发 IDM，或按住 Ins 强制用 IDM 接管**。

---

### 3.4 零 FFmpeg 依赖的流媒体解析与混流（HLS / DASH）

现代视频网站普遍采用 **音视频分离（DASH）** 或 **TS 分片流（HLS）**：
1. **解析层 (`IDMVMPrs.dll` / `IDMVMPrs64.dll`)**：内置 `libxml2` 解析 XML 格式的 MPEG-DASH `.mpd`，结合 `IDMan.exe` 内置的 M3U8 解析器（支持 `#EXT-X-KEY:` AES-128 解密），提取清晰度列表、音视频轨 URL 与分片列表。
2. **下载层 (`IDMan.exe`)**：并发拉取所有 `.ts` / `.m4s` 分片或独立视频轨 + 音频轨。
3. **无损封装/混流层 (`idmvconv.dll`, 855 KB)**：不转码（不消耗 CPU 重编码），只做容器级 Remux：
   - `ConvertTsToMp4_withProgress`（HLS TS → MP4）
   - `ConvertTsAndAACToMp4_withProgress2` / `MuxTSandTStoMP4` / `MuxTSandTStoMKV`
   - `MuxMP4AndMKVToMKV_withProgress` / `MuxMKVAndMKVToMKV_withProgress`（DASH 音视频合流）
   - `ConvertFlvToMp4`、`NormalizeWebmAudioStream_withProgress`
   - 仅依赖 `KERNEL32.dll` + `USER32.dll!SendMessageW`（向主窗口回传混流进度条百分比）。

---

### 3.5 对外集成接口（COM 自动化 + Shell 扩展）

从 `idmantypeinfo.tlb` 解析出 IDM 暴露的标准 COM 接口 `IDManLib.CIDMLinkTransmitter`：
- `SendLinkToIDM(bstrUrl, bstrReferer, bstrCookies, bstrData, bstrUser, bstrPassword, bstrLocalPath, bstrLocalFileName, lFlags)`
- `SendLinkToIDM2(..., reserved1, reserved2)`
- `SendLinksArray(location, pLinksArray)`

任何外部程序、脚本或 `IDMMsgHost.exe` 都可以通过标准 COM 调用把完整上下文（URL + Cookie + Referer + POST Data + 认证凭据 + 目标路径）一键投递到 `IDMan.exe`。

---

## 4. 证据来源与覆盖边界说明

| 观测类别 | 证据来源 | 结论级别 |
| :--- | :--- | :--- |
| PE 架构、节表、导入/延迟导入/导出表 | `IDMan.exe` 及 19 个配套 EXE/DLL/SYS 静态 PE 解析 | **直接观测 (Observed)** |
| PE 资源分布（437 项含 106 对话框 / 174 位图 / 3 MFC Toolbar） | `rea inspect-pe-resources` 对 `IDMan.exe` 的结构化输出 | **直接观测 (Observed)** |
| 浏览器 MV3 接管、WS+NM 双通道协议、XHR/fetch tee 嗅探、DOM DSL | 解包 `IDMGCExt.crx` 后的 `manifest.json`、`background.js`、`content.js`、`document.js` | **直接观测 (Observed)** |
| COM 接口签名与 WFP 驱动安装/运行状态 | `idmantypeinfo.tlb`、`idmwfp.inf`、`Get-Service IDMWFP` | **直接观测 (Observed)** |
| 进程内存与线程体量 | 对 `PID: 32352` 的只读进程信息查询（x86 WOW64, 7 线程, 60.3 MB） | **直接观测 (Observed)** |
| 动态分片内部调度细节（工作窃取切分阈值与锁实现） | 基于 `Range: bytes=0-` / `0-%I64d` / `%I64d-` + `If-Range` / `ETag` 字符串与公开行为综合推导；未对 `IDMan.exe` 内部反编译（当前环境未配置 Ghidra/IDA） | **架构推导 (Inferred)** |

---

## 5. 给你的 Clean-Room 实现蓝图：如何从零构建自己的 `ADM`

如果你想在 `d:\Codes\demos\ADM` 动手实现一个**现代、高性能、架构清晰**的下载器（ADM），完全可以吸收 IDM 最核心的工程精华，同时甩掉它的历史包袱：

### 推荐技术选型与模块划分

1. **核心下载引擎（最推荐 Rust + Tokio 或 Go，或现代 C++20）**：
   - **不要依赖简单高层封装的默认连接池限制**；使用支持精细控制 HTTP/1.1 + HTTP/2 + TLS + 自定义 Header/Cookie/Proxy 的库（如 Rust `reqwest`/`hyper` + `rustls` 或 Go `net/http` 自定义 `Transport`）。
   - **实现动态分片（Work-Stealing）调度器**：
     - 探测请求带 `Range: bytes=0-` 与 `Accept-Encoding: identity`，校验 `206` + `Content-Range` + `ETag` / `Last-Modified`。
     - 维护内存中的活跃区间表 `Vec<Segment { start, current, end }>`；每条 Worker 完成当前区间后，选取剩余量最大的区间且剩余 > 阈值（如 256KB~1MB）对半切分，实现真正的“永不木桶效应”。
     - 磁盘写入支持两种模式：**预分配 + 随机偏移写入（`pwrite` / `Seek+Write`）** 省去最后耗时的文件合并（比 IDM 传统分片再合并更省 SSD 写入！），配合一个轻量 `.adm.meta`（JSON 或 SQLite）记录每个分片进度实现秒级断点续传。
   - **令牌桶全局/单任务限速** + **队列调度器**（最大并发任务数、定时开始/完成关机）。

2. **现代浏览器接管（直接复刻 IDM 最优雅的 MV3 架构，无需写内核驱动！）**：
   - **无需开发 WFP 驱动（需要 EV 证书签名且风险高）**，99% 的桌面场景用 **Chrome/Edge/Firefox MV3 扩展 + 本地服务** 即可完美覆盖！
   - 借鉴 IDM 的 **双通道 IPC**：
     - 桌面端 `ADM` 监听本地 `127.0.0.1:<port>`（带随机 Token 校验防止 CSRF）提供 WebSocket/HTTP API，同时注册 **Native Messaging Host** 用于自动拉起未启动的 `ADM`！
   - 浏览器扩展实现三件事：
     - `downloads.onCreated` 暂停 → `onDeterminingFilename` 匹配后缀/大小/排除规则 + 采集 `chrome.cookies` & `Referer` & `User-Agent` → 交由 ADM 接管后 `downloads.cancel`。
     - `webRequest.onHeadersReceived` 被动嗅探 `.m3u8` / `.mpd` / `.mp4` / `.webm` 等媒体流。
     - 右键菜单“使用 ADM 下载 / 下载页面所有链接”。

3. **流媒体（HLS / DASH）与混流**：
   - 解析 M3U8（含 `#EXT-X-KEY` AES-128）与 DASH MPD（XML），复用同一套多线程分片引擎下载分片。
   - 初期可直接调用精简版 `ffmpeg -c copy`（无损 remux，几毫秒完成），后期有余力再像 `idmvconv.dll` 一样自研或内嵌 `libavformat` / Rust `mp4` muxer。

4. **桌面 UI 与持久化**：
   - **持久化**：像 IDM 的 `idmindex.dll` 一样使用 **SQLite** 存储任务列表、分类、历史记录、站点规则和分片断点。
   - **桌面 UI**：
     - 追求极致低内存（像 IDM 的 60MB）：**Tauri (Rust + WebView2)**、**Qt/C++** 或 **WinUI 3 / Avalonia**。
     - 系统托盘 + 剪切板 URL 监听 + 拖放悬浮球。
