# ADM WebAssembly Go 插件模板 (`adm:plugin@0.2.0`)

本模板基于 **TinyGo (`-target=wasip2`) + `wit-bindgen-go`** 构建，面向 ADM 插件契约 `wit/adm-plugin/v0.2/world.wit` 的 `world plugin`，生成强类型 Go 绑定并直接产出 WebAssembly Component Model 二进制文件 `plugin.wasm`。

## 目录结构

- `manifest.json`：遵循 `schema_version: 2` 与 `wit_version: "0.2.0"` 的插件清单。
- `go.mod`：声明 Go 模块与 `go.bytecodealliance.org/cm` Component Model 运行时库。
- `main.go`：通过 `//go:generate` 生成 `internal/adm/plugin/*` 绑定并在 `init()` 中注册 4 个生命周期钩子。

## 环境准备

1. 安装 Go（>= 1.23）。
2. 安装 [TinyGo](https://tinygo.org/getting-started/install/)（建议 >= 0.35，原生支持 `-target=wasip2` 与 `--wit-package`）。
3. 将仓库中的 `wit/adm-plugin/v0.2/world.wit` 复制到当前目录的 `wit/world.wit`：
   ```bash
   mkdir -p wit
   cp /path/to/adownloadmanager/wit/adm-plugin/v0.2/world.wit wit/world.wit
   ```

## 生成绑定与编译

1. 使用 `wit-bindgen-go` 生成强类型 Go 绑定并同步依赖：
   ```bash
   go generate ./...
   go mod tidy
   ```
2. 使用 TinyGo 编译为 WASI Preview 2 Component：
   ```bash
   tinygo build \
     -target=wasip2 \
     -buildmode=c-shared \
     --wit-package ./wit \
     --wit-world plugin \
     -opt=s \
     -no-debug \
     -o plugin.wasm \
     .
   ```

## 离线校验与安装

```bash
cargo run -p adm-plugin -- validate --strict .
```

分发时仅需打包 `manifest.json` 和 `plugin.wasm`（无需附带 `internal/` 或源码），复制到 `<data_dir>/plugins/<plugin-id>/` 后在 ADM Desktop 点击 **重新加载插件**。

## 注意事项

- 请通过 `config.GetString` / `admlog.Emit` / `http.Send` 等 WIT 接口与宿主交互，不要直接使用 `net/http` 或 `os.ReadFile`。
- 如需编写 `transfer_executor` 或 `subtitle_provider` 插件，可将 `--world plugin` 替换为 `--world executor-plugin` 或 `--world subtitle-plugin`。
