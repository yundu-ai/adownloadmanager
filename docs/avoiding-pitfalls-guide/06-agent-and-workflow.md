# 06 · Agent 协作、工作区并发与工程流程

> 覆盖多会话并发覆写、子代理限流与磁盘爆满、本机 Git 凭据错配、旧进程误导与文件规范漂移。

---

### AGENT-01 · 多会话并发修改同一仓库覆写配置并推进 `main`，靠 `update_ref` CAS 拦下数据覆盖

`batch` 2026-12-20 · `severity` 高 · `status` 已验证解决 · `source` dsh:session-24164821-9fef-4290-9b18-fb2dbde440b2 (orig L1036-1426, 2026-12-13) · magent:01a25ea7-ce25-75c1-be45-ea7faa09218c (orig L756-804, 2026-12-12) · magent:01a262e6-db8c-76a3-b752-50e5afc79d9e (orig L130, 2026-12-11)

- **1. 现象**：多次在同一个仓库主目录同时运行两个以上 Agent 会话，引发三起直接碰撞：① DSH 会话刚修好的 `apps/web/vite.config.ts` 端口配置被另一并行进程静默覆盖，且根 `package.json` 的 `private` 被外部进程从 `true` 改成 `false` 并提前 `git add` 暂存；② 线性化 Git 历史准备原子更新 `refs/heads/main` 时，被 Git 拦截报错 `fatal: update_ref failed for ref 'refs/heads/main': cannot lock ref 'refs/heads/main': is at 0b1a594... but expected f6a9246...`；③ 创作者发布工单开工前探测到主目录 15 个核心 Rust 文件在几分钟内正被另一个终端持续改写。
- **2. 排查过程**：通过对比 `git status`、文件 mtime 与 reflog 确认并非单会话自冲突，而是用户在不同终端/会话窗口并行推进多个独立特性。尤其在第二起事故中，若改用无前置 OID 校验的 `git reset --hard` 或无条件 `update-ref`，将直接抹掉另一会话刚提交的 `0b1a594` 与 70+ 个未提交改动；得益于 compare-and-swap（CAS）预期旧 OID 校验，操作在写入前瞬间中止。
- **3. 方案讨论**：同一仓库同时推进多条任务线时，必须使用独立 `git worktree` 隔离文件树；提交时采用精确路径 `git commit --only -- <paths>` 避免误把并行进程暂存的无关改动混入同一提交；任何历史改写或 ref 推进必须带预期旧 OID 做 CAS 校验。
- **4. 解决与验证**：DSH 会话重新补回 `vite.config.ts` 并按职责拆分为 3 个独立提交，明确提醒用户复核 `private: false`；线性化会话中止写入并清理临时目录，待另一会话提交完 `0b1a594..1ac55ed` 后核验 102 个文件全量覆盖，再移除多余 worktree 与分支收口为单一笔直 `main`（树哈希逐字节一致，0 merge commit）。
- **预防措施**：严禁两个活跃写入会话共享同一个主工作区目录；并行开发一律开独立 `git worktree`；执行 `git update-ref` 或任何分支指针改写前必须传入预期旧 OID 做 CAS 保护；在有并发痕迹的仓库提交代码时必须显式列出路径，并先检查 `git diff --cached` 避免误带外部暂存改动。
- 📎 摘录：[evidence.gz](./evidence.gz) → AGENT-01

---

### AGENT-02 · 高并发派发重型子代理密集触发小时级 429 限流，多 Worktree 编译撑爆本机磁盘（`os error 28`）

`batch` 2026-12-20 · `severity` 中 · `status` 仅缓解 · `source` magent:01a28216-23c8-7790-927e-bdd1a1e139be (orig L105, 2026-12-17) · magent:01a25ea7-ce25-75c1-be45-ea7faa09218c (orig L253, 395, 628, 2026-12-10..11) · magent:01a281ba-e353-7860-8fe0-b435dc29b3c3 (orig L162, 2026-12-17)

- **1. 现象**：两次批量迁移与实现任务同时派发 6–8 个高轮次子代理，批量遭遇 `API error (status 429 Too Many Requests): 当前小时请求过于频繁，请下个整点重试`（部分单子代理高达 35 轮调用、累计千万级 input tokens，在本次 `2026-12-20` 考古会话中同时拉起 8 个审阅子代理也复现了同样全军 429 失败）；此外，在连续编译多个 Rust crate 与独立 worktree 后，本地 `cargo test` 触发 `No space left on device (os error 28)`，连增量缓存 `target/debug/incremental/.../query-cache.bin` 都无法写入。
- **2. 排查过程**：复盘多个失败子代理用量统计，发现并行子代理会成倍放大单位小时内的模型请求频次——即便单个子代理只跑 5–8 轮，8 路并发也会在几分钟内集中打穿小时级速率配额；磁盘满则源于 Rust 多 worktree 各自维护独立的 GB 级 `target/` 编译目录（且包含 `wasmtime` / `cranelift` / `dioxus` 重依赖），未清理旧 worktree 产物迅速耗尽卷空间。
- **3. 方案讨论**：只读分析、全量扫描或批量文本提取优先通过确定性脚本（如离线 Python 摘要 / `rg` / Rust CLI）在主会话收敛上下文后再读，控制并发子代理数量在 2–4 个以内并限制单子代理任务粒度；Rust 多 worktree 场景下及时清理已合并 worktree 或共享 `CARGO_TARGET_DIR` 并定期清理无用增量产物。
- **4. 解决与验证**：各会话均通过减少并发度、改用分批串行/确定性预处理脚本及清理磁盘临时编译产物恢复运行并完成交付；平台小时级 429 与磁盘配额仍属外部约束，需要长期遵守编排纪律。
- **预防措施**：不要把可以用本地确定性脚本压缩处理的只读分析拆成 6–8 个重型并发子代理；确需并行写入时将并发上限控制在 2–4 路以内并避免盲目全量重试；使用完临时 `git worktree` 后立即 `git worktree remove` 释放其下数 GB 的 Rust `target/` 目录。
- 📎 摘录：[evidence.gz](./evidence.gz) → AGENT-02

---

### AGENT-03 · `gh auth status` 显示有管理员权限却无法 `git push`：macOS `osxkeychain` 缓存旧账号抢占凭据

`batch` 2026-12-20 · `severity` 中 · `status` 已定位待复验 · `source` magent:01a25da3-8bda-7f81-a6fe-c516ac982e16 (orig L447-457, 2026-12-10)

- **1. 现象**：用户执行 `git push` 遭拒后提问：「我没有权限吗？为什么我推送不上去？？？`gh auth status` 明明就是 `cyrus-doyle` 啊」。
- **2. 排查过程**：先用 `gh api repos/yundu-ai/adownloadmanager` 核实 `cyrus-doyle` 确实拥有 `admin: true`、`push: true`、`maintain: true` 完整权限；接着执行 `git config --show-origin --get-all credential.helper` 与 `printf "protocol=https\nhost=github.com\n\n" | git credential fill | grep -v '^password='`，查出系统 `/Library/Developer/CommandLineTools/usr/share/git-core/gitconfig` 默认配置了 `credential.helper=osxkeychain`，而 macOS 钥匙串里缓存的是另一个旧账号 `username=Mt-Youya`——`git` 根本没有走 `gh` 的凭据托管。
- **3. 方案讨论**：手动去 macOS 钥匙串删除旧条目在多账号切换场景下仍易反复；运行 `gh auth setup-git` 可把 `https://github.com` 的 Git 凭据代理交给 `gh` 托管并覆盖系统默认 `osxkeychain`，之后使用 `gh auth switch` 时 `git push` 自动联动生效。
- **4. 解决与验证**：诊断命令已完整定位权限与实际发送用户名差异，并向用户提供 `gh auth setup-git` 与 `git credential fill` 验真命令（会话在该答复后结束，未在会话内直接代为修改用户全局 Git 配置）。
- **预防措施**：遇到 `gh` 权限正常但 `git push` 报 403/无权限时，第一时间用 `git credential fill`（过滤 `password=` 行，切勿打印密钥）和 `git config --show-origin --get-all credential.helper` 检查实际生效的 Git 凭据来源，而非反复怀疑仓库权限；macOS 多 GitHub 账号环境统一使用 `gh auth setup-git` 托管。
- 📎 摘录：[evidence.gz](./evidence.gz) → AGENT-03

---

### AGENT-04 · 只跑 `cargo test` 未重编重启运行中进程导致用户看到旧界面；机械照搬 Skill 资产与跨语言脚本污染仓库

`batch` 2026-12-20 · `severity` 中 · `status` 已验证解决 · `source` magent:01a26b2f-3ebe-7260-9697-0b74719d426d (orig L636-691, 2026-12-12) · magent:01a2725c-a2e3-7692-bea9-8de8f63de657 (orig L684-804, 2026-12-14) · magent:01a26d80-dde6-7382-a78d-e44093fd8354 (orig L291-356, 2026-12-13)

- **1. 现象**：三起典型 Agent 交付与工程洁癖误判均由用户直接点破：
  1. 统一插件系统全部单测通过并提交后，用户打开本机应用追问「为什么不动弹？插件在他妈哪呢？」——后台仍在跑 00:59 启动的旧 `target/debug/adm-daemon`（不认识新插件 IPC），前台仍在跑 10:24 的旧 `adm-desktop`，因为此前只跑了 `cargo test`（编测试产物）而未重编可执行二进制，更未提示用户重启旧进程。
  2. Agent 机械照搬 `design-taste-frontend` 技能目录里的整套静态运行时脚本/样式原样拷贝进 `apps/web/public/assets/`，用户检查目录后直接质问「`@apps/web/public/assets` 这他吗都是干嘛的？是你写的？」。
  3. Agent 在纯 Rust 仓库的插件 Skill 中塞入 6 个 Python 脚本（还手写了一份 300 多行的 `stdlib_schema.py` 重复维护校验逻辑），用户直接纠正「不建议用 python 吧？rust 仓库你用什么 python 啊？？」。
- **2. 排查过程**：① 通过 `ps` / 二进制时间戳核查确认 `target/debug/adm-*` 与运行中 PID 停留在改动前；② 核对 `apps/web` 已全面使用 Tailwind CSS v4 + shadcn/ui + React，静态套件里仅 16 个真实品牌 SVG 图标被实际引用，其余全部冗余且与 Tailwind 冲突；③ 审计全仓确认仅存这 6 个 `.py` 文件，且无法真正校验 TypeScript 语法或 Wasm Component 二进制。
- **3. 方案讨论**：三处一律回归仓库原生技术栈与诚实交付边界：改完守护进程/桌面端后明确重编二进制并告知生效步骤；删除冗余 `public/assets/` 仅迁出 16 个真实图标到 `public/icons/`；用 `crates/adm-plugin` 原生 Rust CLI（`init` / `validate`，复用真实 Draft 2020-12 + Oxc + Wasmtime 内核作为单一事实来源）彻底取代 6 个 Python 脚本。
- **4. 解决与验证**：补齐桌面侧栏直达「插件」入口并重编最新二进制；彻底删除 `apps/web/public/assets/` 并经 `ego-browser` 验证 30 张图片 0 断图；落地 `adm-plugin` 原生 Rust CLI 并删除全仓全部 `.py` 文件，通过 `cargo test -p adm-plugin`（8 unit + 2 CLI E2E）与 `cargo clippy` 零告警验收。
- **预防措施**：`cargo test` 通过不等于用户本机正在运行的桌面端/守护进程/浏览器扩展已更新，交付时必须同步构建可执行产物并明确提示重启进程与重载扩展；使用外部 Skill 或模板时严禁盲目整包拷贝无关运行时资产进仓库；在纯 Rust 仓库新增配套脚手架与校验工具优先直接写成 Rust 子命令复用内核单一事实来源，不引入异构脚本运行时。
- 📎 摘录：[evidence.gz](./evidence.gz) → AGENT-04

---

### AGENT-05 · 增量改动反复突破单文件 500 行硬红线，以及 Dioxus `rsx!` 格式化插值与 `oxc_str::JSStr` 语法细节

`batch` 2026-12-20 · `severity` 低 · `status` 已验证解决 · `source` magent:01a26b2f-3ebe-7260-9697-0b74719d426d (orig L362, 730, 848, 2026-12-12..13) · magent:01a262e6-db8c-76a3-b752-50e5afc79d9e (orig L1586, 2026-12-12) · magent:01a26d80-dde6-7382-a78d-e44093fd8354 (orig L166, 2026-12-13) · magent:01a28c2a-0ea0-7671-84e8-715eff549632 (orig L118, 2026-12-19)

- **1. 现象**：跨四个独立会话反复出现两类高频小坑：① 增量修 Bug 或抽取共享层时未做行数复核，导致多个文件悄悄越过 `AGENTS.md` 规定的 ≤500 行红线（`manager/mod.rs` 504 行、`extension/media/filter.js` 515 行、`content/document.js` 547 行、`content/shadow_panel.js` 511 行、`adm-desktop-core` 5 个文件 502–534 行）；② Rust 生态新语法编译坑——Dioxus `rsx!` 文本插值里写 `"{if item.is_dir { \"📁 \" } else { \"\" }}{item.path}"` 报错 `Failed to parse formatted segment: Expected Ident or Expression`；接入 Oxc 0.162 时直接把 `oxc_str::JSStr<'_>` 放进 `format!("{}")` 报 `error[E0277]: 'oxc_str::js_str::JSStr<'_>' doesn't implement 'std::fmt::Display'`。
- **2. 排查过程**：行数问题均在提交前的全仓 `wc -l` 审计或双轴 Standards 审查中被抓出；Dioxus `rsx!` 插值宏仅支持简单标识符或无嵌套花括号的表达式，含 `if { ... } else { ... }` 块时宏解析器直接中断；`oxc_str::JSStr` 在 Oxc 0.162 中出于编码语义未实现 `Display`，需改用 `as_str()` 或 `{:?}`。
- **3. 方案讨论**：每次改动逼近 460+ 行的文件时提前按职责拆出同目录子模块（不重复父目录前缀）；Dioxus `rsx!` 复杂分支一律先在 `rsx!` 外部绑定为局部变量 `let prefix = ...;` 再插值；`oxc_str::JSStr` 格式化统一先转换或用 `as_str()` / `{:?}`。
- **4. 解决与验证**：分别将超限文件拆出 `content/enrichment_view.js`、`content/mse_hook.js` 及独立 Rust 子模块并重跑全仓行数检查与对应测试全部通过（`adm-desktop-core` 5 处超限在后续 `5915f00` 拆分）。
- **预防措施**：提交前务必对本次所有新增与修改文件执行 `wc -l` 校验，逼近 460 行即主动按职责拆分；Dioxus `rsx!` 字符串插值只放简单变量或轻量表达式，条件分支提前绑定在 `rsx!` 块外；使用 Oxc AST 字符串节点格式化错误信息时先核查是否实现 `Display`（优先 `.as_str()` 或 `{:?}`）。
- 📎 摘录：[evidence.gz](./evidence.gz) → AGENT-05
