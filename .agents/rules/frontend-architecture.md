---
name: frontend-architecture
description: ADM 前端官网（apps/web/）与共享 TS 包（packages/）目录分层、职责领域子目录收敛、文件命名规范（禁止 A/A-B 重复目录前缀）、SSR 边界与门禁约定。在修改或新增前端 TypeScript/React 代码时遵守。
---

# 前端架构与文件命名规范（`apps/web/` & `packages/`）

## 1. 目录职责分层与领域子目录

```txt
apps/web/src/
├── routes/                         # TanStack Start 文件路由（仅做 validateSearch / loader 与挂载页面入口）
├── pages/<domain>/                 # 按业务领域组织的页面视图（主入口统一为 page.tsx，子职责收敛进子目录）
│   ├── home/
│   │   ├── page.tsx                # 官网首页（/）主入口
│   │   ├── hero/                   # 首屏 Hero 舞台：section.tsx
│   │   ├── workbench/              # 实时工作台演示与数据：{section.tsx,data.ts}
│   │   ├── architecture/           # 架构卡片矩阵：{section,work-stealing-card,remux-terminal-card,sandbox-permissions-card,portable-files-card}.tsx
│   │   └── sections/               # 叙事章节：{pipeline-statement,platforms,plugin-hub,faq}.tsx
│   ├── download/                   # 下载中心：{page,pending-view,platform-icon}.tsx
│   ├── plugins/                    # 插件市场：{page,pending-view,detail-page,detail-pending-view,card,search-form,settings-schema-preview}.tsx
│   ├── submit/                     # 插件提交与审核：{page,pending-view,review-queue-panel,upload-card,sample-archive}.ts(x)
│   └── docs/                       # 文档中心：{page,detail-page}.tsx
├── components/                     # 跨页面复用的应用级组件（顶层零散落文件，全部按职责归入子目录）
│   ├── layout/
│   │   └── shell/                  # 顶层页面壳层：{app-shell,navbar,footer,root-document,not-found}.tsx
│   ├── common/
│   │   ├── brand/                  # 品牌标识：logo.tsx
│   │   ├── feedback/               # 路由加载与进度条：{route-pending-fallback,route-progress-bar}.tsx
│   │   ├── motion/                 # 页面转场与链接：{page-transition,transition-link}.tsx
│   │   └── plugins/                # 插件权限徽章：permission-badges.tsx
│   └── ui/                         # shadcn Base UI 基础组件
├── server/                         # SSR 服务端专用模块（{auth,auth-utils,auth.test,fns,releases,runtime,storage}.ts）
├── lib/                            # 纯函数与通用工具库（docs/、i18n/、gsap.ts、utils.ts）
├── stores/                         # Zustand 状态存储（download/、locale/、plugins/、workbench/）
├── locales/                        # i18next 懒加载 JSON 语言包（en/、zh-CN/）
└── styles/                         # 全局样式与视图过渡（app.css、view-transitions.css）

packages/
├── db/                             # Drizzle ORM Schema、迁移与查询
└── plugin-contract/                # 插件 Manifest/Schema 校验与风险评估契约
```

## 2. 文件命名规范（`A/B` 原则，严禁 `A/A-B` 路径重复）

1. **页面主入口统一为 `page.tsx`**（详情页为 `detail-page.tsx`），全站源文件与目录统一采用 `kebab-case`。
2. **去父目录前缀**：文件夹名本身已代表领域命名空间，严禁重复父目录前缀（如使用 `pages/plugins/card.tsx` 而非 `PluginCard.tsx`，使用 `lib/i18n/locale.test.ts` 而非 `i18n.test.ts`）。
3. **测试伴生同级**：单文件测试命名为 `<name>.test.ts(x)` 并与实现文件同级存放。
4. **单文件行数硬红线（严格 ≤ 500 行）**：任何源文件或测试文件超过 500 行时，按高内聚职责拆分为同目录子模块或独立子目录。

## 3. 提交前校验

- TypeScript 类型检查：`./node_modules/.bin/tsc --noEmit -p apps/web/tsconfig.json`（或 `pnpm typecheck`）
- 单元测试：`cd apps/web && ./node_modules/.bin/vitest run`（或 `pnpm test`）
- 代码检查与格式化：`pnpm lint` / `pnpm fmt:check`（自动修复：`pnpm lint:fix` / `pnpm fmt`）
