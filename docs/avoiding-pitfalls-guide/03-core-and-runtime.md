# 03 · Rust 内核、守护进程通信与安全边界

> 覆盖守护进程断连、分段写入数据损坏、解析器 OOM/溢出、热路径写放大、本地安全红线与 SQLite 迁移分叉。

---

### DATA-01 · 守护进程继承失效 TTY 后 `tracing` 写 `stderr` 触发 panic，导致本地 WS 每 250ms 秒断

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` magent:01a26a18-081b-7232-97e9-eaf1d0dfbd18 (orig L4-210, 2026-12-12)

- **1. 现象**：用户反馈桌面端界面持续提示「连接已断开，重连中…」，终端每 250ms 刷屏一次 `INFO adm_desktop::ipc_client: adm-desktop connected to adm-daemon WS port=17890`，同时 Chrome 扩展始终无法连上守护进程。
- **2. 排查过程**：复现连接后发现 WebSocket 完成 `101 Switching Protocols` 握手仅约 1ms 即返回 Close Code `1006` 断连。继续排查后台旧 `adm-daemon` 进程句柄与日志配置，定位出完整因果链：① 后台自动拉起 `adm-daemon` 时未重定向标准流，继承了父终端的 TTY；父终端关闭后 macOS 将该 TTY 回收为 `(revoked)`，向 `stderr` 写入立刻返回 `EIO`。② `adm-daemon` 使用的 `tracing_subscriber::fmt()` 默认开启 `log_internal_errors(true)`，握手成功后第一条 `info!(%peer, "WebSocket client connected")` 写入失败，触发内部回退 `eprintln!` 并 **panic**，Tokio 捕获任务 panic 后直接关闭连接。③ `adm-desktop` 的 `ipc_client.rs` 在握手成功瞬间就将退避计数 `attempt` 清零，导致秒断后固定 250ms 高频重连。④ Chrome 侧则是缺失 `~/Library/Application Support/Google/Chrome/NativeMessagingHosts/com.adm.downloader.json` 清单，且旧版 `adm-native-host` 强类型反序列化中继在遇到新协议变体时解析退出。
- **3. 方案讨论**：仅靠桌面端拉长重连退避治标不治本；最终采纳进程脱离 + 日志容错 + 稳定连接判定 + 透明中继四点联动修复。
- **4. 解决与验证**：在 `adm-platform/src/process.rs` 与 `os.rs` 将后台拉起子进程统一重定向 `stdin/stdout/stderr` 到 `Stdio::null()` 并在 Unix 调用 `setsid()`；在 `adm-daemon` / `adm-desktop` 显式设置 `.log_internal_errors(false)`；重连退避改为连接稳定后再清零；`adm-native-host` 改为透传 JSON 帧；注册本机 Chrome Native Messaging 清单。实测 `lsof -i :17890` 保持稳定 `ESTABLISHED`，模拟 Chrome 拉起 Native Host 拿到 64 位 `auth_token` 并完成 `ping -> pong`，相关 E2E 与 44 项扩展测试全绿（`7ce5f69`）。
- **预防措施**：所有由 GUI/CLI 后台拉起的常驻进程必须脱离控制终端（`setsid`）并重定向标准流至 `Stdio::null()`；常驻 Rust 服务的 `tracing_subscriber::fmt()` 必须显式配置 `.log_internal_errors(false)`，防止失效管道引发业务任务 panic；客户端重连退避必须在收到有效业务帧或存活超阈值后才重置。
- 📎 摘录：[evidence.gz](./evidence.gz) → DATA-01

---

### DATA-02 · 分段下载写盘前先推进游标致永久全零空洞，叠加 `.admpart` 自删与取消信号 TOCTOU

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` magent:01a281bc-f924-7600-b026-94239271b327 (orig L3-121, 2026-12-17) · magent:01a281ba-e353-7860-8fe0-b435dc29b3c3 (orig L4-183, 2026-12-17)

- **1. 现象**：形式化不变量审计在 `HEAD` 内核中定位出三类确定性数据一致性缺陷：① 磁盘满（`ENOSPC`）/ `EIO` 或并发持久化 checkpoint 时，下载文件会出现静默的永久全零空洞；② 最终目标文件本身以 `.admpart` 结尾时存在与临时分片路径同名覆盖风险；③ 取消信号存在 `Notify::notify_waiters()` TOCTOU 竞态，可能丢失取消唤醒导致工作协程挂起。
- **2. 排查过程**：逐行追踪 `adm-core` 写盘路径发现：`RandomAccessFile::open_or_create` 使用 `set_len(size)` 稀疏预分配；`worker.rs:316` 收到网络 chunk 后**先**调用 `scheduler.commit_chunk(seg_id, len)` 推进 `seg.current`（到达 `end` 甚至直接标 `Completed`），**后**执行 `file.write_all_at(...)`。一旦写盘返回 `Err`，`release_on_error` 永不回滚 `seg.current`，`segmented.rs` 随即将已推进的游标写入 `.adm.json`；即使无错误，并发上报线程也可能持久化尚未落盘的游标。同理，`congestion.rs` 与 `worker.rs` 先检查 `is_cancelled()` 再等待 `cancelled_notified()`，两步间触发的 `notify_waiters()` 会直接丢失。
- **3. 方案讨论**：放弃事后在错误分支手动减回 `seg.current`（并发工作窃取下极易产生区间重叠）；最终采纳两阶段预留/提交协议保护在途区间。
- **4. 解决与验证**：在 `scheduler.rs` 实现两阶段 `reserve_chunk` / `confirm_chunk` / `cancel_reservation`（`claim_or_steal_for_worker` 按 `effective_current` 保护在途写区间），`worker.rs` 与 `ftp/segmented.rs` 改为写盘成功后才推进游标；`conflict.rs` 保证 `part_path_for` 始终追加 `.admpart` 并在 `finalize_part_file` 校验 `part_path != target_path`；`congestion.rs`/`worker.rs` 改为先 `pin!` + `enable()` 再检 `is_cancelled()`。补齐回归测试与 10 项 `proptest` 属性测试（`adm-core` 52 unit + 10 property 全绿，提交 `3f1cdaf` / `e3f002f`）。
- **预防措施**：持久化进度游标必须严格遵守“数据落盘成功后再提交游标”的不变量，绝不在 I/O 之前推进断点状态；使用 `tokio::sync::Notify::notify_waiters()` 搭配原子标志位时，必须先 `pin!` 并 `.enable()` 再读取原子标志位。
- 📎 摘录：[evidence.gz](./evidence.gz) → DATA-02

---

### DATA-03 · 畸形 MP4/批量模式/FTP 输入可触发 103 GiB OOM、Release 必崩与 RFC 4217 死锁

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` magent:01a25da3-8bda-7f81-a6fe-c516ac982e16 (orig L191-446, 2026-12-10) · magent:01a281bc-f924-7600-b026-94239271b327 (orig L3-121, 2026-12-17) · magent:01a281ba-e353-7860-8fe0-b435dc29b3c3 (orig L41-183, 2026-12-17)

- **1. 现象**：代码评审与形式化审计先后在解析层捕获多处边界崩溃与拒绝服务反例：
  - `adm-media`：16 字节畸形 `elst`（`count = u32::MAX`）直接触发 ~103 GiB OOM abort；32 字节 `free` + `size64 = u64::MAX - 7` 在 `parse_boxes` 中触发 `pos + box_len` 回绕，Release 构建 100% 切片逆序 panic；0 字节 `tkhd` 载荷越界索引 `payload[0]`；H.264 SPS / DASH / SIDX / HLS 存在多处整数下溢与无界分配。
  - `adm-ipc`：`batch_io.rs:191` 执行 `cur.checked_add(step as u8)`，传入 `[a-z:256]` 时 `step as u8 == 0` 陷入无限循环 OOM；数字区间 `((end - start) / step as u64) + 1` 在极大区间溢出。
  - `adm-core/src/ftp`：`USER`/`PASS`/`SIZE`/`RETR` 未过滤 `\r\n` 可注入 FTP 命令；每次读响应重建 `BufReader` 丢弃粘包缓冲；在发送 `RETR` 前即执行数据通道 TLS 握手违反 RFC 4217 易死锁；按字节切片非 ASCII UTF-8 响应触发 panic。
- **2. 排查过程**：逐一构造最小复现载荷核验源码算术与顺序：例如 `defrag/extract.rs:132` 在校验 `elst.payload.len()` 之前调用 `Vec::with_capacity(count)`；`ftp/protocol.rs` 在 `open_passive_data()` 提前做了 TLS 握手而非等服务端返回 `125`/`150` 后再升级数据连接。
- **3. 方案讨论**：统一按“不可信外部输入零 panic、零无界预分配、零未校验 `as` 截断”的原则系统性加固，并把所有历史算术与协议解析缺陷固化为 `proptest` 属性测试。
- **4. 解决与验证**：在 `adm-media` 全面改为 `usize::try_from`、`checked_add`/`checked_sub` 与按剩余字节数裁剪 `with_capacity`，并精确重算 64 位 fMP4 `moof`/`mdat` 偏移；`batch_io.rs` 改用 `u128` 计数与安全步长边界；`ftp/protocol.rs` 持久化 `BufReader`、拦截 `\r\n`、按 RFC 4217 将数据 TLS 移至 `RETR` 之后、改用 ASCII 字节校验。`adm-core`、`adm-media`、`adm-ipc` 全部单元与属性测试通过（`56232b7`、`3f1cdaf`）。
- **预防措施**：解析外部二进制/文本格式时，严禁直接拿不可信报文字段传入 `Vec::with_capacity` 或做无校验 `pos + len` / `as u8` 截断；处理 UTF-8 字符串严禁按字节下标切片；FTPS 显式数据通道 TLS 握手必须在收到 `RETR` 的 `125`/`150` 响应之后发起。
- 📎 摘录：[evidence.gz](./evidence.gz) → DATA-03

---

### DATA-04 · 热路径锁串行化与写放大：开启配额后每 Chunk 同步写 SQLite 且每请求重建 Boa JS VM

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` magent:01a281bc-f924-7600-b026-93fd8466690e (orig L3-103, 2026-12-17) · magent:01a281ba-e353-7860-8fe0-b435dc29b3c3 (orig L52-183, 2026-12-17)

- **1. 现象**：性能取证审计评估“百倍提速”时，先厘清了公网带宽与磁盘顺序读写受物理上限约束，同时在 7 条核心热路径抓出 10x–1000x 级别的真实性能退化：
  1. 开启 **Download Quota** 后，每个 8–16 KiB 网络 chunk 都在 Tokio 线程同步争抢 `TaskStore` 唯一 `Mutex<Connection>`，执行 1 次独立 autocommit `UPSERT` + 1 次范围 `SUM`（100 MB/s 下约 **6,400 次写事务/秒**）；即便关闭配额，每 chunk 仍加 `RwLock` 并克隆配置。
  2. PAC 代理评估每发一次请求都冷启动并重建整套 `boa_engine` JS VM。
  3. `adm-media` 的 `FragmentStore` 对分片索引做 $O(N^2)$ 全量重刷盘并逐片调用 `sync_data()`。
  4. WS 进度广播对每个订阅者重复全量克隆与序列化，SQLite 批量操作缺少事务合并。
- **2. 排查过程**：逐文件审阅 `queues/quota.rs`、`rate_limiter.rs`、`pac/eval.rs`、`fragment_store.rs`、`ws_server.rs` 与 `adm-store`，量化每条路径在高速下载与多连接并发下的锁争用与写放大次数。
- **3. 方案讨论**：放弃无差别微优化，聚焦 P0/P1 四条高倍收益热路径：配额改内存原子累加 + 周期批量刷盘、PAC 加缓存并复用 VM、分片存储改为追加日志（append-only journal）、WS 单次序列化扇出与 SQLite 批量事务化。
- **4. 解决与验证**：在轨道 C 中按子模块并行落地全部热路径优化，并跑通 `cargo check --workspace`、零 JIT 特性矩阵及全仓单元/属性测试（`3f1cdaf` / `e3f002f`）。
- **预防措施**：网络数据面热路径（每 chunk 回调）严禁直接持有全局 SQLite `Mutex` 执行同步事务或克隆配置结构，一律采用 `AtomicU64` 内存累加加后台定时刷盘；嵌入式脚本引擎（`boa_engine`）与 Wasm 模块必须复用预编译实例或按需缓存，避免按请求冷启动。
- 📎 摘录：[evidence.gz](./evidence.gz) → DATA-04

---

### AUTH-01 · 四类本地安全边界缺陷：Windows `cmd /C start` 注入、宽泛 WS Origin、凭据外泄与 Token 并发分裂

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` magent:01a266d2-38bf-7592-bdbe-dc1d0d38b61e (orig L3-142, 2026-12-11) · magent:01a266da-56c9-7f81-a96d-a3e73ff94067 (orig L3-333, 2026-12-11) · magent:01a281ba-e353-7860-8fe0-b435dc29b3c3 (orig L60-183, 2026-12-17) · magent:01a25da3-8bda-7f81-a6fe-c516ac982e16 (orig L191-446, 2026-12-10)

- **1. 现象**：多轮双轴安全审查与形式化审计定位出四类本地高危安全隐患：
  1. **Windows 命令注入**：`updater.rs` 使用 `Command::new("cmd").args(["/C", "start", "", url_str])` 打开远端 Release URL，URL 中合法的 `&`、`|`、`^`、`%` 会被 `cmd.exe` 当作命令分隔符执行。
  2. **本地 WS CSRF 放宽**：迁移至 Dioxus 0.7 后，`adm-ipc/src/auth.rs` 仍放行已弃用的 `tauri://localhost` 及任意 `http://localhost:*` / `http://127.0.0.1:*` Origin。
  3. **凭据与 Cookie 外泄**：`grabber/templates.rs` 将未脱敏 `cookie_header` 落盘并经 `GrabberTemplatesList` 广播；`AllowExternalResources` 模式将项目 `Cookie` 发往第三方外链；HTTP 跨源重定向未剥离 `COOKIE` 头；代理密码未脱敏直接进日志。
  4. **IPC Token 并发分裂与权限过宽**：`load_or_create_token` 先 `create_new(true)` 留下 0 字节文件，并发启动的另一进程读到 0 字节误判损坏并用 `.tmp` 覆盖，导致守护进程与客户端各自持有不同 Token，且 Unix 文件权限为 `0o644` 而非 `0o600`。
- **2. 排查过程**：通过自动化 Diff 静态扫描（`Command::new`、`tracing::`、敏感字段日志、Origin 白名单）及并发初始化竞态追踪逐一确认代码行并构造对应单测。
- **3. 方案讨论**：全面贯彻 ADR-0004（零无必要 Origin 白名单）与 ADR-0005（零明文凭据外泄），消除一切经 Shell 解释器启动外部 URL 的路径。
- **4. 解决与验证**：Windows 改用 `validate_release_url`（仅 `http://`/`https://` 且禁控制字符）+ `rundll32.exe url.dll,FileProtocolHandler`；`is_trusted_desktop_origin` 收紧为 `origin.is_none()`；模板保存/广播强制剥离 `cookie_header`，跨源重定向剥离 `COOKIE`，新增 `redact_proxy_url` 与自定义 `Debug`；`load_or_create_token` 改为写 `0o600` 唯一临时文件 + `hard_link` 原子发布（不支持平台回退 `create_new` 重试）。上述 4 类问题均补齐单元/E2E 回归测试并全绿通过（`56232b7`、`f6a9246`、`3f1cdaf`）。
- **预防措施**：打开外部 URL 或执行用户命令严禁经由 `cmd /C` / `sh -c` 拼接参数；涉及敏感字段的结构体（含代理 URL、Cookie、Batch 条目、模板）必须实现脱敏 `Debug` 并在广播前显式清除敏感字段；本地凭据文件必须用 `0o600` 临时文件写入后再原子发布，避免 0 字节窗口竞态。
- 📎 摘录：[evidence.gz](./evidence.gz) → AUTH-01

---

### DB-01 · 并行分支 SQLite 迁移版本分叉导致 `no such table: site_rules` 与 `u64 → i64` 截断隐患

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a262e6-db8c-76a3-b752-50e5afc79d9e (orig L883-1126, 2026-12-11..12) · magent:01a281ba-e353-7860-8fe0-b435dc29b3c3 (orig L60-183, 2026-12-17)

- **1. 现象**：将独立 worktree 分支 `feat/creator-publish-and-subtitles` 的改动合入 `main` 时，`adm-store` 的迁移测试 `migrates_v10_db_to_v11_and_persists_task_queue_template_and_quota_fields` 连续两次失败：先报 `SqliteFailure(..., Some("no such table: site_rules"))`，补表后又报 `assertion left == right failed: left: 5, right: 1`（预置站点规则行数与预期不符）。此外，形式化审计发现 `adm-store` 持久化计数字段直接执行 `u64 as i64`，超界时静默变成负数。
- **2. 排查过程**：比对 `main`（新增了 `v11..v13` 迁移与内置站点规则）与侧分支（基于旧基线 `5a49b51` 自行编排了 `v13..v15` 迁移）后，确认两路并行演进占用了重叠的 schema 版本号与初始化种子数据，导致旧迁移夹具缺少新表或种子数量叠加。`u64 as i64` 问题则通过审计 `tasks.rs`/`quota.rs` 绑定参数发现。
- **3. 方案讨论**：合并时必须把侧分支迁移严格重编号排在 `main` 最新版本之后（顺延为 `v14..v16`），并对旧版本夹具补全基线表与同步 `StoredTask` 新字段；持久化整型统一改用饱和钳制 `i64::try_from(v).unwrap_or(i64::MAX)`。
- **4. 解决与验证**：重排 `adm-store` 迁移版本至 `v14..v16` 并同步更新 `migration_and_recovery.rs` 与 `portable_and_update_e2e.rs`（`62a712c`）；在轨道 A 中将 `adm-store` 全部 `u64 -> i64` 转为饱和钳制并新增 `proptest` 属性测试（`3f1cdaf`），`adm-store` 10 unit + 2 property 与迁移测试全部通过。
- **预防措施**：并行开发涉及 SQLite 顺序版本号迁移时，合并前必须按线性时间顺序重排版本号并完整复跑历史版本升级夹具测试；SQLite 仅支持有符号 64 位整数，所有 Rust `u64` 入库必须做饱和钳制而非 `as i64` 强转。
- 📎 摘录：[evidence.gz](./evidence.gz) → DB-01
