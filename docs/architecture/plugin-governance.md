# ADM 插件生态治理与供应链安全规范

本文档定义 A Download Manager（ADM）插件体系的信任分级、权限审批与变更回退、RFC 治理流程、安全响应与 Yanking 机制，以及 API/插件废弃周期政策。对应核心实现位于 `crates/kernel/adm-plugin/src/supply_chain/` 与 `crates/kernel/adm-plugin/src/permissions.rs`，Registry 契约见 `schemas/plugin/registry.openapi.yaml`。

---

## 1. 三级信任分级（Trust Tiers）

ADM 插件生态按发布者身份、可复现构建与供应链证明完备度划分为三个信任等级：

| 维度 | `Official`（官方） | `Verified`（认证发布者） | `Community`（社区 / 本地导入） |
| --- | --- | --- | --- |
| **来源** | 内置一等插件或 ADM 官方组织发布 | 通过身份与仓库绑定验证的第三方维护者 | 开放社区 Registry 或用户本地 `.admpkg` / 目录导入 |
| **包格式与完整性** | 确定性 `.admpkg` + `INTEGRITY.sha256` + `sbom.spdx.json` | 确定性 `.admpkg` + `INTEGRITY.sha256` + `sbom.spdx.json` | `.admpkg` 强校验完整性；本地目录导入仍受路径穿越与大小上限约束 |
| **TUF 与 SLSA 要求** | 强制 TUF 全链验证 + SLSA v1.0（白名单 CI Builder） | 强制 TUF 全链验证 + SLSA v1.0 | Registry 分发强制 TUF 校验；SLSA 可选（客户端明确标示） |
| **SPDX 许可证** | 强制合法 SPDX License Expression | 强制合法 SPDX License Expression | 建议合法 SPDX 表达式（缺失时标记 `NOASSERTION`） |
| **敏感权限策略** | 内置插件默认 `Active`；外部官方包首次敏感权限需提示确认 | 必须经过用户显式审批（`PendingApproval` -> `Active`） | 必须经过用户显式审批，且 UI 显著提示“未认证来源” |
| **UI 徽章** | 官方认证徽章（Official） | 蓝标认证发布者（Verified） | 社区/本地标签（Community / Local） |

### 晋升与降级规则
- **晋升为 `Verified`**：发布者需完成 GitHub/OIDC 组织身份验证、启用确定性构建与 SLSA v1.0 Provenance 流水线、连续 2 个稳定版本无安全违规，并通过 ADM 生态维护团队复核。
- **自动降级**：若 `Verified` 发布者关闭 SLSA 构建、私钥泄露未按期轮转或违反权限最小化原则，Registry 将自动降级至 `Community` 并在下次 TUF 同步时下发状态更新。

---

## 2. 权限审批与变更回退

ADM 在 `crates/kernel/adm-plugin/src/permissions.rs` 中强制实施“声明即边界”的最小权限模型（`network.domains`、`fs.plugin_data`、`fs.download_artifacts`、`process.programs`、`publish.platforms`）：

1. **权限指纹与覆盖判定**：
   - 每个插件的权限集合经规范化（去重、排序、小写化）后计算确定性 SHA-256 指纹 `permissions_hash`。
   - 仅当当前声明权限的哈希与用户已批准哈希一致，或已批准集合通过 `permissions_cover` 严格覆盖当前声明权限时，插件方可进入 `Active` 状态。
2. **版本升级新增敏感权限自动挂起**：
   - 插件更新时若请求任何未被覆盖的新敏感权限（例如新增外部域名、请求 `process.programs` 或 `fs.download_artifacts`），`evaluate_plugin_status` 会自动将其状态回退为 `PendingApproval` 并禁用执行，直到用户审查权限 Diff 并重新点击批准。
   - 若升级仅收紧或移除权限（已批准权限仍覆盖新权限），则无缝保持 `Active`，不打扰用户。
3. **一键撤销与安全回退**：
   - 用户可随时调用 `revoke_permissions` 清空已批准哈希并立即将插件置为 `Disabled`。
   - 若插件在运行时触发沙箱违规、超时或高危诊断错误，宿主机将记录 `last_diagnostic` 并支持回退至上一已验证版本（TUF 仅允许显式用户降级操作，默认自动更新严格禁止版本回滚）。

---

## 3. RFC 流程（Request for Comments）

任何影响插件跨版本契约或安全边界的变更必须经过 RFC 流程，包括但不限于：
- 新增或变更 `manifest.json` 的 `schema_version` 与核心字段；
- 新增 `PluginCapability`、Host Bridge 接口或敏感权限类别；
- 变更 `.admpkg` 打包规范、TUF 角色拓扑或 SLSA 白名单策略。

### 标准生命周期
1. **提案（Draft）**：在 `docs/adr/` 或 `rfcs/` 提交标准模板文档，明确背景、威胁模型、向后兼容性、迁移路径与替代方案。
2. **公开评审（Review，≥ 7 个自然日）**：由核心内核维护者、安全负责人及社区插件作者共同评审，记录关键争议与修订。
3. **最终意见期（FCP，5 个工作日）**：至少 2 名核心维护者 Sign-off 且无阻塞性安全异议时进入 FCP；期间无新阻塞意见即自动通过（`Accepted`）。
4. **落地与归档（Implemented / Superseded）**：关联 PR 与单元测试落地后标记 `Implemented`，后续重大演进通过新 RFC 标记替代关系。

---

## 4. 安全响应与 Yanking 机制

### 4.1 漏洞上报与响应 SLA
- 统一安全响应渠道：`security@adm.dev`（支持 PGP 加密）及 GitHub Private Security Advisory。
- 响应时效：
  - **Critical（CVSS ≥ 9.0，如沙箱逃逸、恶意窃取凭证、路径穿越 RCE）**：4 小时内确认，24 小时内完成紧急 Yank 与 TUF 元数据轮转。
  - **High（CVSS 7.0–8.9）**：24 小时内确认，72 小时内完成修复发布或 Yank。
  - **Medium / Low（CVSS < 7.0）**：5 个工作日内评估并纳入常规版本修复。

### 4.2 安全撤回（Yanking）流程
1. **触发条件**：确认恶意代码、供应链投毒、严重权限绕过、或导致宿主崩溃的损坏包（对应 OpenAPI `YankRequest.severity`）。
2. **Registry 与 TUF 联动**：
   - 调用 `POST /v1/plugins/{pluginId}/versions/{version}/yank` 记录 `severity`、`reason`、`advisory_id` 与 `force_client_disable`。
   - Registry 立即从新安装推荐列表中剔除该版本，并递增 TUF `targets.json`、`snapshot.json` 与 `timestamp.json` 版本号重新签名发布。
3. **客户端处置策略**：
   - 普通 Yank（`force_client_disable: false`）：阻止新安装，对已安装用户展示升级提醒。
   - 安全强制 Yank（`force_client_disable: true`）：客户端下次拉取 TUF 元数据校验通过后，自动禁用受影响版本、清除运行时实例并弹出安全公告与安全版本升级引导。
4. **恢复限制**：`critical_security` 与 `high_security` 级别的 Yank **不可撤销**（`DELETE .../yank` 返回 `403`），修复必须发布新 SemVer 版本。

---

## 5. 废弃周期政策（Deprecation & Sunset）

为保障插件开发者与终端用户的可预期性，ADM 对插件 API、Runtime 及 Registry 插件版本实行三阶段废弃周期：

| 阶段 | 状态标识 | 最低持续窗口 | 行为约定 |
| --- | --- | --- | --- |
| **1. 废弃公告** | `Deprecated` | 插件 API/Hook：≥ 2 个次版本（且 ≥ 90 天）<br>独立插件版本：≥ 30 天 | 文档、OpenAPI 响应与 CLI/UI 展示 `deprecation_notice` 与迁移指南；现有功能保持完全可用。 |
| **2. 日落警告** | `Sunset` | ≥ 30 天 | 打包与校验工具输出强制告警，Registry 降低搜索权重并停止接受依赖旧 `schema_version` 的新插件提交。 |
| **3. 正式移除** | `Removed` | 仅限主版本或重大安全事件 | 宿主机不再加载已移除的旧协议版本，引导用户升级至兼容版本；历史元数据保留只读审计记录。 |

### 例外条款
若某项 API 或运行时特性存在无法通过补丁缓解的系统性安全缺陷，经安全响应团队与至少 2 名核心维护者联合批准，可缩短废弃窗口并立即发布安全公告与迁移脚本。
