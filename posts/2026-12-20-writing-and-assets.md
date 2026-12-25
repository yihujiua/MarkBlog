+++
title = "写文章：frontmatter、草稿、图片与 Markdown"
date = "2026-12-20"
description = "从 frontmatter 校验规则、草稿工作流到图片资源管理与子路径链接，一次讲清写文章的全部细节。"
tags = ["markblog", "写作", "markdown"]
draft = false
+++

# 写文章：frontmatter、草稿、图片与 Markdown

markblog 的文章就是 `posts/*.md` 文件：TOML frontmatter + Markdown 正文。文件名约定为 `YYYY-MM-DD-<slug>.md`，id（slug）由文件名去掉日期前缀后经 ASCII 规范化得到，稳定不变。

## Frontmatter

```markdown
+++
title = "标题"
date = "2026-12-20"
description = "一句话摘要"
tags = ["markblog", "写作"]
draft = true
+++

# 正文
```

校验规则（坏输入 fail fast，报错带完整文件路径）：

- `title` 必填；
- `date` 必须是真实存在的 `YYYY-MM-DD`（会检查闰年、月份天数）；
- `tags` 中不能有空标签；
- `draft = true` 的文章不会进入正式 `build` 产物，但 `markblog serve` 预览时会显示。

## 草稿工作流

```bash
./scripts/markblog.sh new my-draft          # 生成 posts/YYYY-MM-DD-my-draft.md，draft = true
./scripts/markblog.sh serve                 # 预览包含草稿，产物写 preview/
./scripts/markblog.sh validate posts/2026-12-25-my-draft.md
# 把 draft = true 改成 draft = false
./scripts/markblog.sh build --base-url https://yihujiua.github.io/MarkBlog
```

## 内容命令

| 命令 | 说明 |
| --- | --- |
| `markblog list [--json]` | 列出文章（含草稿）；`--json` 输出单行结构化结果 |
| `markblog show <id> [--json]` | 查看文章元数据与正文 |
| `markblog edit <id>` | 用 `$EDITOR` / `$VISUAL` 打开文件 |
| `markblog validate <file> [--json]` | 只做 frontmatter/内容校验，适合保存钩子 |
| `markblog delete <id> --yes` | 删除文章，必须显式 `--yes` |

`list --json` 的字段（`id`、`title`、`date`、`description`、`tags`、`draft`）也是 Emacs 集成解析的数据来源。

## 图片与静态资源

资源统一放在 `static/uploads/`，构建时会随 `static/` 一起复制到 `dist/static/uploads/`。

```bash
./scripts/markblog.sh assets add ./photo.png
# 输出：
# 已添加资源: static/uploads/photo.png
# Markdown: ![photo](/static/uploads/photo.png)

./scripts/markblog.sh assets add ./photo.png --json   # 结构化输出 id/file/size/markdown
./scripts/markblog.sh assets list [--json]
./scripts/markblog.sh assets rm photo.png --yes       # 必须显式 --yes
```

安全与边界：

- 扩展名白名单：`png` / `jpg` / `jpeg` / `webp` / `gif`，**不允许 `svg`**；
- 单文件上限 5MB；
- 只允许落在 `static/uploads/` 单层文件名，拒绝路径穿越；
- 写入走暂存 → rename 原子提交；同名但内容不同会自动追加内容哈希后缀，不覆盖已有资源；
- 删除后重新构建，对应文件会从 `dist/` 消失。

## Markdown 支持

渲染使用 `pulldown-cmark`，开启了表格、脚注、任务列表、删除线、标题属性和智能标点。例如：

- [x] 表格与脚注
- [x] 任务列表
- [ ] 代码高亮留给读者自行接入

```rust
fn main() {
    println!("hello, markblog");
}
```

> 注意：Markdown 默认放行原始 HTML，正文里的 `<script>` 会原样进入页面。单人博客可以接受，多作者场景需要额外过滤。

## 子路径部署下的站内链接

GitHub Pages 项目页部署在 `/MarkBlog/` 这样的子路径下。正文里直接写站内根相对链接即可：

```markdown
[配置命令](/posts/config-and-cli.html)
![图片](/static/uploads/photo.png)
```

构建期会自动补上 `base_path` 前缀；已经带 `/MarkBlog/` 前缀的不会重复添加，`https://…` 外链不改写。`verify` 会检查每条站内链接都有对应产物，写错链接会在构建/校验时被拦住。

## 继续读

- [配置与命令：把 blog.toml 和退出码用明白](/posts/config-and-cli.html)
- [构建、校验与发布：digest 门禁与 GitHub Pages](/posts/build-verify-publish.html)
- [在 Emacs 里写 markblog](/posts/emacs-workflow.html)
