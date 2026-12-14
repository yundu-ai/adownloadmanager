# ADM for HarmonyOS NEXT (`aarch64-unknown-linux-ohos`)

本目录包含 HarmonyOS NEXT 的 ArkTS + ArkWeb 宿主壳层模板，核心下载引擎、纯 Rust 混流器与 SQLite WAL 存储全部由工作区内的 `apps/ohos` 以零 JIT（关闭 `wasm-runtime`）模式编译为 `libadm_ohos.so` 驱动，并与桌面端 / iOS / Android 共享 `crates/ui/adm-ui` 的 Forest & Pale-Lime OKLCH 视觉系统。

## 交叉编译 Rust 引擎

```bash
rustup target add aarch64-unknown-linux-ohos
cargo build -p adm-ohos --release --target aarch64-unknown-linux-ohos
```

将生成的 `target/aarch64-unknown-linux-ohos/release/libadm_ohos.so` 放入 DevEco Studio 工程的 `entry/libs/arm64-v8a/` 目录，即可通过 `Index.ets` 中的 `javaScriptProxy` 与 `workbench.html` 联动。
