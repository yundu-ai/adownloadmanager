# ADM WebAssembly C++20 插件模板 (`adm:plugin@0.2.0`)

本模板基于 **C++20 + `wit-bindgen c` 强类型绑定 + `wasi-sdk` (`wasm32-wasip2`)** 构建，面向 ADM 插件契约 `wit/adm-plugin/v0.2/world.wit` 的 `world plugin`，提供 RAII 内存安全封装与零异常/零 RTTI 轻量化产物。

## 目录结构

- `manifest.json`：遵循 `schema_version: 2` 与 `wit_version: "0.2.0"` 的插件清单。
- `CMakeLists.txt`：自动调用 `wit-bindgen c` 生成绑定，开启 `-fno-exceptions -fno-rtti -Os` 编译为 WASI Preview 2 Reactor 组件。
- `plugin.cpp`：包含 `adm::OwnedWitString`、`adm::config_get_string`、`adm::log_emit` 等 C++20 封装，并以 `extern "C"` 导出 `exports_adm_plugin_hooks_*` 四个钩子。

## 环境准备

1. 安装 [wasi-sdk](https://github.com/WebAssembly/wasi-sdk/releases)（建议 >= 25，含 `wasi-sdk-p2.cmake` 与 C++20 libc++），设置环境变量 `WASI_SDK_PATH`。
2. 安装 `wit-bindgen-cli`：
   ```bash
   cargo install wit-bindgen-cli
   ```
3. 安装 CMake（>= 3.22）。

## 构建步骤

```bash
cmake -B build \
  -DCMAKE_TOOLCHAIN_FILE="$WASI_SDK_PATH/share/cmake/wasi-sdk-p2.cmake" \
  -DADM_WIT_DIR="/path/to/adownloadmanager/wit/adm-plugin/v0.2"

cmake --build build
```

构建完成后会在当前插件目录生成 `plugin.wasm`。

## 离线校验与安装

```bash
cargo run -p adm-plugin -- validate --strict .
```

发布或安装到 `<data_dir>/plugins/<plugin-id>/` 时仅包含 `manifest.json` 和 `plugin.wasm`（不要包含 `build/`），随后在 ADM Desktop 中点击 **重新加载插件**。

## 注意事项

- 启用 `-fno-exceptions -fno-rtti` 可显著减小 `.wasm` 体积并避免 Wasm 异常展开开销；错误应通过 `ret`/`err` 参数返回给宿主。
- 如需接入 `transfer-executor` 或 `subtitle-provider` 扩展点，只需在 `CMakeLists.txt` 中将 `--world plugin` 替换为 `--world executor-plugin` 或 `--world subtitle-plugin`，并同步更新 `manifest.json` 的 `capabilities` 与 `provides`。
