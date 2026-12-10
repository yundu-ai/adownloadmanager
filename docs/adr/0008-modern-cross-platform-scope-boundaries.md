# 现代跨平台对齐 IDM 的能力裁剪边界

在 ADR-0002（放弃 Windows WFP 驱动、旧版 IE/XPCOM 与 Win32 原生悬浮按钮）的基础上，我们将现代跨平台场景下投入产出失衡的历史遗留或专有平台能力明确划出实现范围：不做传统拨号调制解调器（Dial-Up/RAS）管理、MMS/RTMP 协议、Windows COM 接口（`ICIDMLinkTransmitter2`）、企业域控专属认证（Negotiate/Kerberos）、商业试用授权体系以及 Safari 独立扩展工程；同时 **Grabber Project** 保持静态 HTML/CSS 爬取内核，不内嵌无头浏览器，而是通过浏览器扩展一键同步当前站点 Cookie 解决复杂登录站点抓取。

## Considered Options

- **逐项复刻 IDM 全量历史功能（含无头浏览器、拨号、COM、Kerberos、Safari）**：安装包体积暴涨且引入大量仅在特定旧环境或商业场景生效的平台脆弱代码，违背轻量跨平台定位。
- **同时放弃 Opera、直播录制与完整 PAC JS 引擎**：虽可进一步压缩工期，但会明显削弱日常使用频率较高的现代浏览器兼容、代理分流与流媒体体验。

## Consequences

- 浏览器集成范围确定为 **Chrome / Edge / Brave / Opera / Firefox** 五款现代浏览器；外部程序自动化统一通过补齐参数后的跨平台 CLI 与本地 WebSocket API 承接。
- 代理脚本评估需在 `adm-daemon` 侧接入完整 JavaScript 求值与 `dnsResolve` 能力，以确保真实世界复杂 PAC 规则可用。
