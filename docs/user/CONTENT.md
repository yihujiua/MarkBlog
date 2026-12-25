# 内容：文章格式与命令

文章位于 `posts/*.md`，文件名 `YYYY-MM-DD-<slug>.md`，slug（id）由文件名去掉日期前缀后经 ASCII 规范化派生，稳定不变。

## Frontmatter

```markdown
+++
title = "标题"
date = "2026-12-22"
description = "一句话摘要"
tags = ["rust", "架构"]
draft = true
+++

# 正文
```

- `title` 必填；`date` 必须是真实存在的 `YYYY-MM-DD`；`tags` 不能有空项。
- `draft = true` 的文章不出现在正式构建（`build`）里，但会出现在 `serve` 预览（`--drafts`）中。
- 坏输入 fail fast，报错带完整文件路径。

## 命令

| 命令 | 作用 |
| --- | --- |
| `markblog new <slug> [--draft]` | 新建草稿（`YYYY-MM-DD-<slug>.md`，默认 `draft = true`） |
| `markblog list [--json]` | 列出文章（含草稿）；`--json` 输出 `posts` 数组 |
| `markblog show <id> [--json]` | 查看元数据与正文 |
| `markblog edit <id>` | 用 `$EDITOR` / `$VISUAL` 打开文章 |
| `markblog validate <file> [--json]` | 只校验 frontmatter / 内容，不构建（适合保存钩子） |
| `markblog delete <id> --yes` | 删除文章，必须显式 `--yes` |
| `markblog assets add <file> [--json]` | 复制图片到 `static/uploads/` 并输出 Markdown 引用 |
| `markblog assets list [--json]` | 列出已上传资源 |
| `markblog assets rm <id> --yes` | 删除已上传资源 |

所有命令通过容器执行，例如 `./scripts/markblog.sh list --json`。`--json` 输出为单行 JSON，便于脚本与 Emacs 集成解析。

## 草稿与预览流程

1. `markblog new my-post` 生成草稿；
2. 编辑正文，`markblog serve` 实时预览（含草稿，产出 `preview/`，不覆盖 `dist/`）；
3. 把 frontmatter 改为 `draft = false`；
4. `markblog build --base-url <域名>` → `markblog verify --base-url <域名>` → 上传 `dist/` 或 `markblog publish`。

## 图片与静态资源

资源放在 `static/uploads/`，构建时随 `static/` 一起进入 `dist/static/uploads/`。

- 扩展名白名单：`png` `jpg` `jpeg` `webp` `gif`（不允许 `svg`），单文件上限 5MB；
- 拒绝路径穿越；文件写入走暂存 → rename 原子提交；同名不同内容自动追加内容哈希后缀；
- `assets add` 会按当前配置的 `base_path` 输出可直接粘贴的 Markdown 引用（如 `![photo](/static/uploads/photo.png)`）。

> `preview/` 含草稿且是本地地址，永远不要作为发布产物上传。
