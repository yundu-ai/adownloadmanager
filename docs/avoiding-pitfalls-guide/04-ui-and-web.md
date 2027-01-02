# 04 · 桌面端 GUI 与 Web 官网前端

> 覆盖跨平台中文字体轮廓陷阱、Tailwind CSS v4 语法/层级覆盖、Ironside 组件状态重建、SSR 序列化报错与布局裁切。

---

### UI-01 · 桌面端中文乱码：仅查 Windows 字体、macOS `PingFangUI.ttc` 私有 `hvgl` 轮廓与 Linux 可变字体高 16 位索引

`batch` 2026-12-20 · `severity` 高 · `status` 部分解决 · `source` magent:01a25e8f-d912-73b2-b9a0-403f8df517ba (orig L4-233, 2026-12-10..11)

- **1. 现象**：用户在 macOS 启动旧桌面端 `adm-gui`（`eframe`/`egui`）后贴出截图反馈「中文全是乱码」（全部渲染成缺字方块，仅原生窗口标题正常）；修复 macOS 后用户继续追问「linux 呢？」，在梳理现代 Linux 发行版时暴露出 fontconfig 与可变字体两处兼容性陷阱。
- **2. 排查过程**：检查 `crates/adm-gui/src/fonts.rs` 发现原实现仅扫描 `C:\Windows\Fonts\msyh.ttc` 等 Windows 路径，在 macOS/Linux 上直接跳过加载。进一步测试 macOS 系统字体时发现新版 macOS 的 `PingFangUI.ttc` 使用苹果私有 `hvgl` 轮廓表，`ab_glyph` 无法栅格化会导致解析 panic 或空白字形；排查 Linux 时发现两处隐蔽坑：① 直接调 `fc-match 'sans-serif:lang=zh-cn'` 可能返回仅含拉丁字符的默认无衬线字体（如 `DejaVuSans`）；② Fedora/RHEL/Arch 等发行版默认使用 `NotoSansCJK-VF.otf.ttc`（`CFF2` 可变字体），fontconfig 返回的 `%{index}` 在高 16 位编码了命名实例编号（如 `65538`），直接传给 `FontData.index` 会越界，必须 `& 0xFFFF` 还原为 TTC 子字体索引 `2`。
- **3. 方案讨论**：放弃打包数十 MB 内置 CJK 字体，采用三端原生系统字体发现 + 解析前轮廓校验方案：macOS 优先 `STHeiti Medium.ttc`（index `1`）等 TrueType 字体；Linux 先用 `fc-list :lang=zh-cn` 与 `fc-match -s 'sans-serif:lang=zh-cn'` 取交集并掩码索引，再回退多发行版静态路径。
- **4. 解决与验证**：在 `fonts.rs` 新增 `has_supported_outlines`（放行 `glyf`、`CFF `、`CFF2`，拦截 `hvgl` 与越界 TTC 索引）和 `%{index} & 0xFFFF` 掩码，通过 `epaint::Fonts` 2x 离屏栅格化测试与 10/10 单元测试。注：宿主机为 macOS，未在实机 Linux 桌面验证；后续旧 `adm-gui` 已迁出（先切 Dioxus 0.7，再推进 Ironside），但 `hvgl` 拦截与 Linux fontconfig 可变字体索引掩码对所有 Rust 原生文本渲染栈（含 Ironside）仍直接适用。
- **预防措施**：Rust 原生字体栈加载系统 `.ttc` 字体前必须校验 `glyf`/`CFF `/`CFF2` 轮廓表以避开 macOS `hvgl` 私有字体；解析 Linux fontconfig `%{index}` 时必须执行 `& 0xFFFF` 剥离高 16 位可变字体实例号，并与 `fc-list :lang=zh-cn` 取交集验证真实中文字形覆盖。
- 📎 摘录：[evidence.gz](./evidence.gz) → UI-01

---

### UI-02 · Tailwind CSS v4 三处静默样式陷阱：`text-[var(--x)]` 误判颜色、`mask` 简写覆盖与未分层 CSS 抢优先级

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a2725c-a2e3-7692-bea9-8de8f63de657 (orig L804, 2026-12-14) · magent:01a2727d-20dc-7942-abb9-e04253a2d755 (orig L555-740, 2026-12-14..15)

- **1. 现象**：在官网重构的真实浏览器截图巡检（`ego-browser`）中，连续捕获三处编译无报错但视觉严重失真的 Tailwind CSS v4 样式陷阱：① 全站 15 处 `h1`/`h2` 使用 `text-[var(--text-hero)]` 等类名，渲染后字号全部缩回正文字号；② `/download` 推荐卡片的 `ShineBorder` 渐变直接盖住整张卡片文字；③ `/plugins`、`/download` 子页多列网格折叠为单列、主按钮白字浅绿底对比度不足、卡片底部分割线发白。
- **2. 排查过程**：逐一在浏览器检查计算样式与生成 CSS 后定位根因：
  1. Tailwind CSS v4 对 `text-[var(--custom)]` 默认按颜色（`color`）解析而非 `font-size`，除非显式加类型提示 `length:`。
  2. `ShineBorder` 混用 CSS `mask` 简写属性时，Tailwind 输出重置了 `mask-composite`，导致光晕遮罩不再仅裁切 1px 边框。
  3. 此前保留在 `public/assets/system.css` 的未分层样式（`.grid` 与 `a`/`button { color: inherit }`）按照 CSS Cascade Layers 规范优先级高于 `@layer utilities`，直接压过了 Tailwind v4 工具类。
- **3. 方案讨论**：前两项改用 Tailwind v4 显式类型前缀与长属性；第三项先在 `.adm-subpage` 临时加 `revert-layer`，随后在用户纠正下彻底删除全部 18 个外部未分层 `/assets/*.css`，全站收敛至单一 `@layer base` / `@layer components` + Tailwind v4 `app.css`。
- **4. 解决与验证**：全站 15 处改为 `text-[length:var(--text-*)]`（浏览器实测主标题恢复 `64px`、分节标题 `36px`、子页标题 `40px`）；`ShineBorder` 改用独立 `mask-image` / `mask-clip` / `mask-composite` 长属性并截图确认仅高亮 1px 边框；删除未分层外部样式后，桌面 `1440×900` 与手机 `390×844` 全路由截图验证通过，零控制台报错（`0fa2a5a`）。
- **预防措施**：Tailwind CSS v4 中将自定义 CSS 变量传给多义工具类（如 `text-[...]`、`border-[...]`）时必须显式标注类型提示（`text-[length:var(--...)]`、`text-[color:var(--...)]`）；禁止在 Tailwind v4 项目中混入未分层的全局重置/工具样式表；涉及遮罩合成时优先使用 `mask-image`/`mask-clip`/`mask-composite` 独立长属性，并通过真实浏览器截图校验计算样式。
- 📎 摘录：[evidence.gz](./evidence.gz) → UI-02

---

### UI-03 · Ironside Desktop 迁移双轴评审：`build()` 重建 `Signal` 丢输入状态、4 类异步 IPC 回包丢失与本地 `[patch]` 风险

`batch` 2026-12-20 · `severity` 高 · `status` 已定位待复验 · `source` magent:01a28c2a-0ea1-7743-90b0-27fa5a9db479 (orig L3-161, 2026-12-19) · magent:01a28c2a-0ea0-7671-84e8-715eff549632 (orig L3-118, 2026-12-19)

- **1. 现象**：对 `desktop-ironside` 迁移提交 `4605e2c` 执行 Standards 与 Spec 双轴评审时，发现工单 `01`–`09` 均已被标为 `Status: done`，但实际存在多处严重交互断链与发布阻塞。
- **2. 排查过程**：两路只读评审子代理对照 `.scratch/ironside-desktop/spec.md`、`docs/adr/0014` 与 `apps/desktop-ironside/src/` 源码核查，定位出五类真实缺陷：
  1. **父组件重建清空子组件局部状态**：Ironside reconciler 在父组件 `build()` 重建时会以新 `Component` 实例替换旧实例，而 `ui/shell/mod.rs`、`ui/dialogs/mod.rs`、`ui/tasks/mod.rs` 每次 `build()` 都重新构造子组件，且设置页（`general_tab.rs`、`download_tab.rs` 等）在渲染函数内每帧 `Signal::new(...)` 绑定输入/开关控件，导致用户输入丢失光标和值。
  2. **4 类请求-响应 IPC 未回写 UI**：`IpcHandle::request` 零调用，`MediaProbeResult`、`RemoteZipPreviewResult`（仅 `#[cfg(test)]` 注入）、`ExportedTasks`（`batch_io.rs:213` 发送后立刻关窗）与 `ProxyRouteTestResult` 回包均被丢弃。
  3. **`build()` 渲染期反写状态破坏多选**：`ui/tasks/table.rs:135` 在 `build()` 内调用 `ctx.update_state` 反写 `selected_ids`，破坏 `Ctrl/Cmd+A` 且无法清空选择。
  4. **其他功能硬伤**：`ui/grabber/wizard.rs:101` 用 `format!("grab-{}", cfg.start_url.len().max(1))` 生成 `project_id`，同长度 URL 项目互相覆盖；`top_bar.rs:100` 点 `batch_io` 误开 `ClipboardImport`；`request_progress_window` 未接窗口打开逻辑。
  5. **发布红线与行数超限**：根 `Cargo.toml:71-78` 提交了指向仓库外 `../ironside/crates/*` 的本地 `[patch]`（外部/CI 环境必败），且 `adm-desktop-core` 有 5 个文件超 500 行（502–534 行）。
- **3. 方案讨论**：评审建议将局部状态上提或跨重建持久化、改用真实 `IpcHandle::request` 接线回包、消除渲染期状态反写、用唯一哈希/UUID 生成 Grabber ID、拆分超限文件，并在合入 `main` 前移除本地 `[patch]` 改回正式版本 tag。
- **4. 解决与验证**：上述两份子会话均为只读评审，未在会话中执行代码修改与复测（仓库现行 `git log` 显示后续提交 `5915f00` 已针对状态持久化、异步 IPC 接线与 ≤500 行模块进行修复，待合入前仍需核对 `[patch]` 清理与人工跨平台 GUI 验收）。
- **预防措施**：在 Ironside 等基于实例替换的 Rust UI 框架中，严禁在 `build()` / 渲染函数内部创建新的交互 `Signal::new(...)` 或反写全局状态；任何基于异步请求-响应的对话框必须写集成测试断言完整回包渲染，禁止仅靠 `#[cfg(test)]` 注入模拟结果过关；绝不依据输入字符串长度生成业务主键。
- 📎 摘录：[evidence.gz](./evidence.gz) → UI-03

---

### UI-04 · TanStack Start + `i18next` SSR 序列化报错与 Vite Workers SSR 依赖缓存 500

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a2727d-20dc-7942-abb9-e04253a2d755 (orig L354-555, 2026-12-14) · magent:01a2725c-a2e3-7692-bea9-8de8f63de657 (orig L483-523, 2026-12-14)

- **1. 现象**：接入 `i18next` + `react-i18next` 与 Zustand 后遇到两类阻塞：① `pnpm typecheck` 报 `src/lib/i18n/index.ts(52,5): error TS2769: 'initImmediate' does not exist in type 'InitOptions<unknown>'` 与 `src/router.tsx(29,5): error TS2322: Type 'unknown' is not assignable to type 'SerializationError<"Type may not be serializable">'`；② 本地 Cloudflare Workers SSR 开发服直接返回 HTTP 500：`The file does not exist at ".../apps/web/node_modules/.vite/deps_ssr/react-dom-D-24J14k.js"`。此外移动端抽屉触发 Base UI 警告。
- **2. 排查过程**：逐条分析错误栈：① 新版 `i18next` 类型定义移除了 `initImmediate`，而 TanStack Router 的 `dehydrate` 严格校验返回载荷必须满足 `ValidateSerializableMapped`，`Record<string, unknown>` 类型资源字典无法通过静态可序列化检查；② 安装新依赖（`i18next`/`zustand`）时宿主机仍有旧 Vite 开发进程存活，预打包哈希变化导致 runner-worker 读取到已被覆盖的旧 `.vite/deps_ssr/*` 路径；③ 移动端 `Navbar` 中 `<SheetClose>` 使用 `render={<Link />}` 渲染非 `<button>` 元素但漏传 `nativeButton={false}`。
- **3. 方案讨论**：为 `DehydratedRouterPayload` 定义严格的纯 JSON 可序列化类型结构并去掉 `initImmediate`；安装/切换前端依赖后必须重启 Vite dev 进程并清理旧预打包缓存；Base UI 非按钮触发器统一显式声明 `nativeButton={false}`。
- **4. 解决与验证**：修正 `i18n/index.ts`、`router.tsx` 与 `Navbar.tsx` 后，`pnpm typecheck`、`pnpm test`（19/19）与 `pnpm --filter @adm/web build` 客户端 + Workers SSR 双端构建通过，重启开发服务器后 `ego-browser` 桌面与移动端实测零 500、零水合/Base UI 控制台告警（`0fa2a5a`）。
- **预防措施**：TanStack Start `router.dehydrate` 载荷类型严禁出现 `unknown` 字段，须用显式递归 JSON 类型约束；向 Cloudflare Workers Vite SSR 项目增删依赖后，务必重启已有 dev 进程再做浏览器验收；Base UI `render={<a />}` / `render={<Link />}` 组合一律显式标注 `nativeButton={false}`。
- 📎 摘录：[evidence.gz](./evidence.gz) → UI-04

---

### UI-05 · 硬编码 SVG 坐标致首页连线悬空、弱视差形同静止，以及桌面顶栏 `overflow: hidden` 裁切弹窗

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a2725c-a2e3-7692-bea9-8de8f63de657 (orig L907-1096, 2026-12-14..15) · magent:01a26b2f-3ebe-7260-9697-0b74719d426d (orig L647-691, 2026-12-12)

- **1. 现象**：用户通过三张截图接连指出三处视觉与交互事故：① 官网工作台首次接入 GSAP ScrollTrigger 后用户直言「你的视差滚动效果呢？啥都没变化」，且原有流水线和子系统卡片动画在切纯 React 时被删没了；② 恢复流水线后，右侧弧线悬空飘在卡片外，右上角多出一个突兀黑圆圈；③ 桌面端点击工具栏定制按钮后，下拉弹窗被顶部栏直接截断挡住（「红框标记的地方弹窗被挡住了」）。
- **2. 排查过程**：
  - 官网侧：第一版视差只配了 `±8px~16px` 位移，在整屏滚动里肉眼几乎不可辨；快速滚动时非 `scrub` 的列表行偶发停在透明状态；`PipelineStatementSection.tsx` 把 SVG 连线写死在 `viewBox="0 0 1060 220"` 上，而卡片按响应式宽屏排布，导致节点中心与硬编码坐标错位。
  - 桌面端：`crates/adm-desktop/assets/layout.css` 给 `.adm-topbar` 写了 `overflow: hidden` 且未抬升 `z-index`，直接裁切挂在内部的 `.adm-toolbar-popover`；同时 `<= 1360px` 响应式规则用了后代选择器，误伤弹窗内部按钮文字。
- **3. 方案讨论**：SVG 轨道放弃固定 `viewBox`，改用真实 4 列 Grid + `useLayoutEffect`/`ResizeObserver` 实测 DOM 锚点动态生成三次贝塞尔曲线；首页滚动动画按 `design-taste-frontend` 聚焦为工作台粘性大舞台（滚动驱动 4 章任务联动切换）+ 插件区扫描线转场，非 `scrub` 进场改为 `scrub` 且最低透明度不低于 `0.45`；桌面顶栏改为 `overflow: visible; z-index: 45;`，后代选择器收紧为直接子元素 `>`。
- **4. 解决与验证**：官网在 `ego-browser` 直接访问本地 `http://localhost:5173/` 逐帧截图与交互实测：SVG 连线精准咬合卡片中心、4 章滚动联动与手动点击双向同步、四大子系统悬停重播动画均正常、零控制台报错。桌面端通过 82 项单元/SSR 测试与 10 项集成测试（`99fc6f8`；原生窗口实机未直接截屏接管）。
- **预防措施**：跨响应式卡片的 SVG 连线严禁使用硬编码像素坐标，必须通过 `ResizeObserver` 读取实际 DOM 锚点计算；承载下拉菜单/Popover 的容器（如 TopBar）严禁设置 `overflow: hidden`，响应式规则须用直接子选择器 `>` 避免误伤弹层；滚动进场动效优先使用 `scrub` 同步进度并设保底可见透明度，防止快速滚屏卡在透明态。
- 📎 摘录：[evidence.gz](./evidence.gz) → UI-05
