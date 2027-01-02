---
name: rust-architecture
description: ADM 全端 Rust Workspace（crates/{kernel,runtime,ui} + apps/{desktop,mobile,ohos}）分层架构、单向依赖边界、业务子目录收敛与测试规范。在修改或新增任何 Rust 代码时遵守。
---

# Rust 跨端架构与目录规范（`crates/` & `apps/`）

## 1. 全仓目录分层与单向依赖

```txt
adownloadmanager/
├── apps/                           # 所有可交付终端应用（薄壳，禁止互相横向依赖）
│   ├── web/                        # 官网与插件市场（TanStack Start）
│   ├── extension/                  # 浏览器五端 MV3 扩展（Chromium + Firefox）
│   ├── desktop/                    # 桌面客户端（crate: adm-desktop，Ironside 0.7 GPU Desktop + WebSocket IPC）
│   ├── mobile/                     # iOS / Android 客户端（crate: adm-mobile，Ironside 0.7 Mobile + 进程内引擎）
│   └── ohos/                       # HarmonyOS NEXT 桥接库（crate: adm-ohos，cdylib + 零 JIT 进程内引擎）
├── crates/                         # 纯 Rust 共享库与常驻运行时（严格自上而下单向依赖）
│   ├── ui/
│   │   ├── adm-desktop-core/       # 桌面端无头状态机、IPC 客户端、i18n、偏好与原生系统桥接
│   │   └── adm-ui/                 # 全端共享 Ironside 0.7 Forest & Pale-Lime Workbench UI 与 AdmTransport
│   ├── runtime/
│   │   ├── adm-daemon/             # 核心守护进程与 DownloadManager（桌面独立进程 / 移动单进程嵌入）
│   │   └── adm-native-host/        # 浏览器 Native Messaging 桥接可执行文件
│   └── kernel/
│       ├── adm-platform/           # OS 适配层（Desktop OsPlatform + MobilePlatform）
│       ├── adm-ipc/                # 统一 JSON-RPC 协议、DTO 与设置模型
│       ├── adm-store/              # SQLite WAL 持久化存储
│       ├── adm-core/               # 动态工作窃取多段 HTTP/FTP 下载内核
│       ├── adm-media/              # 纯 Rust HLS/DASH/TS/fMP4 无损混流管线
│       └── adm-plugin/             # 声明式 + TS/JS（oxc + boa_engine）+ 可选 Wasmtime（wasm-runtime feature）
├── xtask/                          # 仓库自动化（`cargo xtask gate|release`：本地门禁与一键发版），不参与分层依赖
├── packages/                       # TypeScript 共享包
├── plugins/                        # 内置站点插件
└── packaging/                      # 各平台打包脚本与模板（macos/windows/linux/harmonyos）
```

### 关键架构红线
1. **单向依赖方向**：`apps/*` → `crates/ui/adm-ui` / `crates/runtime/*` → `crates/kernel/*`。下层严禁反向依赖上层，`apps/*` 之间零横向依赖。
2. **零 JIT 移动端安全边界**：`adm-plugin` 将 `wasmtime` 收敛至 `wasm-runtime` feature；`apps/mobile` 与 `apps/ohos` 默认以 `adm-daemon` `default-features = false` 编译，严守 iOS 与 HarmonyOS NEXT 的 W^X 签名策略。

## 2. 业务子目录收敛与测试规范

1. **按业务域组织子目录**：
   - `crates/runtime/adm-daemon/src/manager/` 顶层仅保留 `mod.rs`，所有实现按业务域归入子目录：`dispatch/`、`duplicates/`、`execution/`、`grabber/`、`offers/`、`plugins/`、`publish/`、`queues/`、`subtitles/`、`tasks/`、`tools/`。
   - `apps/desktop/src/components/` 按功能域收敛：`dialogs/`、`grabber/`、`inspector/`、`publish/`、`scheduler/`、`settings/`、`shell/`、`tasks/`。
2. **禁止 `A/A-B` 前缀重复**：进入子目录后去掉父目录前缀（如 `offers/finalize.rs`、`tasks/ops.rs`、`queues/sync.rs`）。
3. **测试命名与禁止 `#[path = "..."]`**：
   - 目录主模块测试命名为同级 `tests.rs`（在 `mod.rs` 中声明 `#[cfg(test)] mod tests;`）。
   - 特定文件 `<name>.rs` 的配套测试命名为同级 `<name>_tests.rs`，在所属目录 `mod.rs` 或 `lib.rs` 中声明 `#[cfg(test)] mod <name>_tests;`，**严禁使用 `#[path = "..."]` 属性**。
4. **单文件行数硬红线（严格 ≤ 500 行）**：任何源文件或测试文件超过 500 行时，按高内聚、低耦合职责拆分为独立子模块。

## 3. 提交前校验

- 一键跑完全部门禁（等同 CI）：`cargo xtask gate`；发版：`cargo xtask release <patch|minor|major|X.Y.Z>`
- 全工作区编译：`cargo check --workspace`
- 零 JIT 移动端特性矩阵：`cargo check -p adm-plugin --no-default-features && cargo check -p adm-daemon --no-default-features`
- 核心单测与 UI 行为校验：`cargo test -p adm-platform -p adm-ipc -p adm-ui -p adm-mobile -p adm-ohos -p adm-daemon -p adm-desktop --lib`
