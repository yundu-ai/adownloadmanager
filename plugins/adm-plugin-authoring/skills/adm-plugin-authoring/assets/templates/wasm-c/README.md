# ADM WebAssembly C 插件模板 (`adm:plugin@0.2.0`)

本模板基于 **C11 + `wit-bindgen c` + `wasi-sdk` (`wasm32-wasip2`)** 构建，面向 ADM 插件契约 `wit/adm-plugin/v0.2/world.wit` 的 `world plugin`，编译产物为标准的 WebAssembly Component Model 二进制文件 `plugin.wasm`。

## 目录结构

- `manifest.json`：遵循 `schema_version: 2` 与 `wit_version: "0.2.0"` 的插件清单。
- `CMakeLists.txt`：调用 `wit-bindgen c` 生成强类型 C 绑定并交叉编译为 WASI Preview 2 Reactor 组件。
- `plugin.c`：实现 `exports_adm_plugin_hooks_*` 四个生命周期钩子及跨平台文件名清洗。

## 环境准备

1. 安装 [wasi-sdk](https://github.com/WebAssembly/wasi-sdk/releases)（建议 >= 25，支持 `wasm32-wasip2` 与 `wasi-sdk-p2.cmake`），并设置环境变量 `WASI_SDK_PATH`。
2. 安装 `wit-bindgen-cli`：
   ```bash
   cargo install wit-bindgen-cli
   ```
3. 安装 CMake（>= 3.22）和 Ninja（可选）。

## 构建步骤

将仓库中的 `wit/adm-plugin/v0.2` 路径传给 `ADM_WIT_DIR`（或将 `world.wit` 复制到当前目录的 `wit/` 下）：

```bash
cmake -B build \
  -DCMAKE_TOOLCHAIN_FILE="$WASI_SDK_PATH/share/cmake/wasi-sdk-p2.cmake" \
  -DADM_WIT_DIR="/path/to/adownloadmanager/wit/adm-plugin/v0.2"

cmake --build build
```

构建完成后会在插件根目录生成 `plugin.wasm`。

## 离线校验与安装

使用 ADM 原生 CLI 进行清单与 Wasm Component 校验：

```bash
cargo run -p adm-plugin -- validate --strict .
```

分发时仅需打包 `manifest.json` 和 `plugin.wasm`（**不要包含 `build/` 目录**），复制到 `<data_dir>/plugins/<plugin-id>/` 并在 ADM Desktop 点击 **重新加载插件** 即可生效。

## 注意事项

- 严禁调用环境 WASI 文件/网络接口（如 `fopen`、`socket`），所有宿主能力必须通过 `adm_plugin_config_*`、`adm_plugin_log_*`、`adm_plugin_http_*` 等 WIT 导入函数访问。
- 通过 `plugin_string_dup` 分配给响应体的字符串由 Component Model 规范化的 `cabi_post_*` 自动释放；从宿主读取的返回字符串（如 `adm_plugin_config_get_string`）需调用 `plugin_string_free` 释放。
