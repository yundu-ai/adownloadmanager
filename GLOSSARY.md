# ADM 下载管理器领域词典

本词典定义 ADM（A Download Manager）的核心业务领域语言，用于统一产品设计、IPC 协议、桌面界面与浏览器扩展之间的概念边界。

## 下载与传输

**Download Offer（下载邀约）**:
由浏览器扩展或外部入口捕获、尚未正式入库的待确认下载候选项；用户确认文件名、目标 **Category** 与目标队列（**Download Queue** 或 **Sync Queue**）后转为 **Download Task**，拒绝则退回给浏览器处理。
_Avoid_: 待下载弹窗、捕获项、临时任务

**Download Task（下载任务）**:
系统中持久化的下载工作单元，贯穿 `Queued`、`Probing`、`Downloading`、`Recording`、`Remuxing`、`Paused`、`QuotaPaused`、`Conflict`、`Completed`、`Failed` 生命周期，承载直链文件、**Media Stream** 或 **Live Recording** 的完整过程。
_Avoid_: Job、下载项、传输任务

**Segment（字节分片）**:
直链文件 **Download Task** 中可被空闲连接动态二分窃取的连续字节区间 `[start, end)`，用于多连接并发加速与断点续传。
_Avoid_: Chunk、Slice、媒体分片（注意与 **Media Fragment** 严格区分）

**Address Refresh（地址刷新）**:
当未完成的 **Download Task** 因签名过期或权限失效中断时，通过来源页重新捕获或手动替换新链接与请求凭据，同时保留本地已下载 **Segment** 或 **Media Fragment** 无缝续传的恢复流程。
_Avoid_: 重新下载、修复链接

**Speed Limiter（限速器）**:
同时作用于直链文件与 **Media Stream** 的两层瞬时带宽约束机制，由全系统共享的全局速率上限与可选的单 **Download Task** 独立速率上限共同组成。
_Avoid_: 节流器、单任务限速

**Download Quota（流量配额）**:
按设定时间窗口约束全系统累计下载总字节数的流量上限机制；触达配额后自动挂起活跃 **Download Task**，窗口刷新后自动恢复，与 **Speed Limiter** 相互独立并存。
_Avoid_: 限速、带宽限制

## 流媒体

**Media Stream（流媒体）**:
基于清单文件（如 HLS `.m3u8` 或 DASH `.mpd`）组织的音视频资源，包含多个可选 **Media Variant** 以及由其展开的离散 **Media Fragment**。
_Avoid_: 视频链接、播放列表任务

**Media Variant（媒体变体）**:
**Media Stream** 中可供用户选择的单个播放规格或轨道组合，由分辨率、码率、编码格式、独立音轨或 **Subtitle Track** 定义。
_Avoid_: 清晰度选项、画质配置

**Subtitle Track（字幕轨）**:
归属于网页视频或 **Media Stream** 的时间轴文本轨道（涵盖人工字幕、自动识别字幕与平台自动翻译字幕），可作为独立 **Download Task** 单独下载，也可随视频联动保存为同名侧车文件或内嵌软字幕。
_Avoid_: 字幕链接、CC 文本、外挂文件

**Media Fragment（媒体切片）**:
**Media Stream** 清单引用的单个独立媒体文件单元（如 `.ts`、`.m4s` 或加密切片），下载时逐个持久化到任务临时目录以支持断点续传，最终无损混流为成品视频。
_Avoid_: Segment（保留给字节分片）、视频块

**Live Recording（直播录制）**:
面向无明确结束边界的实时 **Media Stream** 的持续采集模式，按清单更新节奏不断拉取新增 **Media Fragment**，并在用户手动停止或触发安全上限时将已采集内容封装为本地成品文件。
_Avoid_: 直播下载、点播抓取

## 组织与调度

**Category（文件分类）**:
基于文件扩展名、资源类型或来源域名通配规则（域名规则优先于纯扩展名规则）的归档规则，决定 **Download Task** 的默认本地保存目录与主列表归类分组，不控制执行时机。
_Avoid_: 分组、标签、队列

**Download Queue（下载队列）**:
管理一组有序 **Download Task** 一次性执行节奏的调度单元，独立控制最大同时下载数、定时启停窗口以及全部完成后的系统动作，任务完成后移出待执行队列且不决定文件保存目录。
_Avoid_: 分类、批次、列表

**Sync Queue（同步队列）**:
按周期单向检查队列内 **Download Task** 对应远端资源是否发生变更的调度单元；检测到远端更新时自动重新下载并默认静默覆盖本地旧文件，任务完成后继续保留在队列中等待下一周期。
_Avoid_: 双向同步、备份队列

## 批量、抓取与凭据

**Grabber Project（抓取项目）**:
面向静态网页的多层级资源探索与下载配置（含起始 URL、探索深度、域名范围、文件过滤器、可选模板与计划任务），既支持筛选预览后批量转为 **Download Task** 入队，也支持保留目录结构并将网页链接改写为本地相对路径的离线站点镜像。
_Avoid_: 爬虫任务

**Batch Pattern（批量通配模板）**:
包含数字或字母区间占位符（如 `[001-100]`、`[a-z]`）的 URL 模板，用于一次性展开生成多个 **Download Task**。
_Avoid_: 通配链接、批量地址

**Site Rule（站点规则）**:
面向历史纯配置导入入口的声明式站点规则格式，现已作为纯配置形态收敛兼容进 **Plugin** 的 **Capture Rule** 体系。
_Avoid_: 抓取脚本、网站插件

**Site Login（站点凭据）**:
按域名及目录路径前缀保存的身份验证信息（HTTP Basic/Digest/NTLM 或 FTP/FTPS 用户名与密码），自动匹配并注入对应的 **Download Task** 与 **Grabber Project**。
_Avoid_: 账号、用户配置、Token

## 插件生态

**Plugin（插件）**:
面向下载与创作全生命周期的独立扩展单元，可按声明的能力接入站点捕获与资源解析、下载后处理、**Publish Adapter** 及配置界面等扩展点，支持独立启停与热重载。
_Avoid_: 补丁、扩展脚本、外挂

**Capture Rule（采集规则）**:
归属于 **Plugin** 的声明式站点匹配与信息采集定义，用于从浏览器页面或网络响应中提取页面元数据、**Media Stream** 与 **Subtitle Track** 线索，不承载可执行程序代码；向上兼容历史 **Site Rule**。
_Avoid_: 抓取脚本、注入脚本

## 平台发布

**Publish Account（发布账号）**:
归属于单个内容平台的独立创作者身份档案，允许在同一平台绑定多个实例并各自隔离本地登录会话，用于区分不同账号的投稿归属与默认发布偏好，与仅服务下载鉴权的 **Site Login** 相互独立。
_Avoid_: 站点凭据、Cookie 文件、平台 Token

**Publish Task（发布任务）**:
系统中持久化的视频或动态投稿工作单元，独立于 **Download Task**（可关联已完成的下载成品或任意本地文件），绑定单一目标平台与指定的 **Publish Account**，承载元数据编辑、人工确认、上传执行或人工衔接及结果追踪。
_Avoid_: 上传任务、投稿记录、自动转发

**Publish Adapter（发布适配器）**:
面向特定内容平台的发布与认证对接抽象（可由系统内置或 **Plugin** 扩展提供），负责按 **Publish Account** 托管登录态、查询账号状态并执行视频投稿或动态发布能力。
_Avoid_: 平台账号、发布脚本

