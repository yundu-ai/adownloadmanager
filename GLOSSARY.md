# ADM 下载管理器领域词典

本词典定义 ADM（A Download Manager）的核心业务领域语言，用于统一产品设计、IPC 协议、桌面界面与浏览器扩展之间的概念边界。

## 下载与传输

**Download Offer（下载邀约）**:
由浏览器扩展或外部入口捕获、尚未正式入库的待确认下载候选项；用户确认文件名、目标 **Category** 与 **Queue** 后转为 **Download Task**，拒绝则退回给浏览器处理。
_Avoid_: 待下载弹窗、捕获项、临时任务

**Download Task（下载任务）**:
系统中持久化的下载工作单元，贯穿 `Queued`、`Probing`、`Downloading`、`Remuxing`、`Paused`、`Completed`、`Failed` 生命周期，承载直链文件或 **Media Stream** 的完整下载过程。
_Avoid_: Job、下载项、传输任务

**Segment（字节分片）**:
直链文件 **Download Task** 中可被空闲连接动态二分窃取的连续字节区间 `[start, end)`，用于多连接并发加速与断点续传。
_Avoid_: Chunk、Slice、媒体分片（注意与 **Media Fragment** 严格区分）

**Address Refresh（地址刷新）**:
当未完成的 **Download Task** 因签名过期或权限失效中断时，通过来源页重新捕获或手动替换新链接与请求凭据，同时保留本地已下载 **Segment** 或 **Media Fragment** 无缝续传的恢复流程。
_Avoid_: 重新下载、修复链接

**Speed Limiter（限速器）**:
同时作用于直链文件与 **Media Stream** 的两层带宽约束机制，由全系统共享的全局总带宽上限与可选的单 **Download Task** 独立上限共同组成。
_Avoid_: 节流器、单任务限速

## 流媒体

**Media Stream（流媒体）**:
基于清单文件（如 HLS `.m3u8` 或 DASH `.mpd`）组织的音视频资源，包含多个可选 **Media Variant** 以及由其展开的离散 **Media Fragment**。
_Avoid_: 视频链接、播放列表任务

**Media Variant（媒体变体）**:
**Media Stream** 中可供用户选择的单个播放规格或轨道组合，由分辨率、码率、编码格式、独立音轨或字幕轨定义。
_Avoid_: 清晰度选项、画质配置

**Media Fragment（媒体切片）**:
**Media Stream** 清单引用的单个独立媒体文件单元（如 `.ts`、`.m4s` 或加密切片），下载时逐个持久化到任务临时目录以支持断点续传，最终无损混流为成品视频。
_Avoid_: Segment（保留给字节分片）、视频块

## 组织与调度

**Category（文件分类）**:
基于文件扩展名或资源类型的归档规则，决定 **Download Task** 的默认本地保存目录以及在主界面中的归类分组，不控制执行时机。
_Avoid_: 分组、标签、队列

**Queue（下载队列）**:
管理一组有序 **Download Task** 执行节奏的调度单元，独立控制最大同时下载数、定时启停窗口以及全部完成后的系统动作，不决定文件保存目录。
_Avoid_: 分类、批次、列表

## 批量、抓取与凭据

**Grabber Project（抓取项目）**:
面向静态网页的多层级资源爬取配置（含起始 URL、深度、域名范围与文件/大小过滤器），抓取结果先以资源树预览供用户勾选，再批量转为 **Download Task** 进入指定 **Queue**，并可选保持原站目录结构。
_Avoid_: 爬虫任务、整站镜像

**Batch Pattern（批量通配模板）**:
包含数字或字母区间占位符（如 `[001-100]`、`[a-z]`）的 URL 模板，用于一次性展开生成多个 **Download Task**。
_Avoid_: 通配链接、批量地址

**Site Rule（站点规则）**:
可热更新的声明式 JSON 规则，用于描述特定网站如何从页面或网络响应中提取标题与 **Media Stream** 资源，避免站点改版时频繁重打包浏览器扩展。
_Avoid_: 抓取脚本、网站插件

**Site Login（站点凭据）**:
按域名范围保存的身份验证信息（HTTP Basic/Digest/NTLM 或 FTP/FTPS 用户名与密码），自动匹配并注入对应的 **Download Task** 与 **Grabber Project**。
_Avoid_: 账号、用户配置、Token

