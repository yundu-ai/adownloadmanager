<!-- HIGHEST PRIORITY RULE -->

## 🔴 语言规则（最高优先级）

**必须用简体中文回答所有问题，无例外。**

- 代码注释可以用英文
- 所有解释、分析、建议必须是中文
- 即使用户用英文提问，也用中文回答

# AGENTS.md

Guidance for agents working in this repository.

## 仓库布局

- `.scratch/`：规格与工单；`docs/adr/`：架构决策；`docs/architecture/`：后端架构设计、模块映射、依赖方向规则与扩展指南；`docs/avoiding-pitfalls-guide/`：研发避坑指南；`GLOSSARY-MAP.md` 与 `docs/glossary/`：多上下文术语表。

## Working agreements

- **单文件行数上限（≤500 行）**：每个源文件或测试文件尽量不超过 500 行；超过时必须按职责（高内聚、低耦合）优化拆分为独立子模块或公共辅助组件（实在无法拆分的自动生成文件或大型快照文档除外）。同一职责的多文件子模块收敛进独立子目录（如 `interfaces/http/contract/`、`interfaces/http/boundary/`、`modules/upstream_config/providers/<provider>/`、`pages/models/directory/`），模块内单文件的配套测试使用同级 `<name>_tests.rs`（Rust）或 `<name>.test.ts`（前端）。
- **目录与文件命名（禁止 `A/A-B` 路径重复）**：文件夹名本身已代表集合/领域命名空间，内部文件**严禁重复父目录前缀**（采用 `A/B.ts` 而非 `A/A-B.ts`）。 


## AWS 指引与 Agent 工具清单

- AWS 指引：[aws-guidance](./docs/aws-guidance.md)
- 可用 Skills / CLI / MCP 清单：[agent-tools](./docs/agent-tools.md)


## AI agent 行为准则

# [CLAUDE.md](https://github.com/forrestchang/andrej-karpathy-skills/blob/main/CLAUDE.md)

Behavioral guidelines to reduce common LLM coding mistakes. Merge with project-specific instructions as needed.

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

## 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:

- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

## 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

## 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:

- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:

- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

## 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:

- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:

```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification.

---

**These guidelines are working if:** fewer unnecessary changes in diffs, fewer rewrites due to overcomplication, and clarifying questions come before implementation rather than after mistakes.

> ⚠️ Reminder: Always respond in Simplified Chinese.
