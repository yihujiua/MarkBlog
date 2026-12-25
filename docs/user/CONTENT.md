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




## 代码块高亮与复制

正文里的围栏代码块（```` ```语言 ````）会在浏览器端渐进增强：

- 语法高亮：使用仓库内 `static/code.js` 的轻量 tokenizer，不走任何 CDN、不引入外部库，也不修改构建出的 HTML；
  支持 `bash`/`sh`、`rust`、`toml`、`elisp`、`markdown`、`json`/`js`/`python` 等常用语言，`text` 与未知语言保持纯文本；
- 每个代码块左上角显示语言名，右上角有「复制」按钮：优先 `navigator.clipboard`，不可用时回退 `execCommand`，
  成功显示「已复制」、失败显示「复制失败」并短暂恢复；
- 高亮使用 `textContent` + DOM 节点生成 `<span class="tok-*">`，不使用 `innerHTML`，代码内容中的 HTML 不会被当作标签执行；
- 禁用 JavaScript 时仍是标准 `<pre><code>`，可正常阅读和手动复制。

## 文章目录（TOC）

`blog.toml` 设置 `toc = "on"`（`init` 生成的站点默认开启）后：

- 构建期给正文里的 `h2` / `h3` 注入稳定锚点 id（`sec-<slug>`；重复标题自动追加 `-2`、`-3`；已有 `id` 属性不覆盖）；
- 文章页生成右侧目录（桌面端 sticky 侧栏，窄屏折叠块置于正文上方）；
- 点击目录平滑滚动到章节，滚动文章时自动高亮当前阅读位置（`aria-current="location"`）；
- 配置为 `toc = "off"`（默认值）时保持旧输出，不生成额外锚点与目录。

## 双语文章（`-zh` / `-en`）

同一篇文章提供中英文两个版本时，使用统一命名：

```text
posts/2026-12-21-ssh-vs-gpg-github-zh.md   # 中文版，slug 以 -zh 结尾
posts/2026-12-21-ssh-vs-gpg-github-en.md   # 英文版，同 base，slug 以 -en 结尾
```

- 两个文件同时存在时自动配对，文章页右上角出现手动切换：`中文 / English`；
- **默认语言跟随 `blog.toml` 的 `language`**（`zh-CN` → 默认 `zh`）：默认语言版本出现在首页、归档、标签云、搜索索引与 RSS 中；
- 另一种语言的详情页仍然生成并可通过右上角切换访问，也包含在 sitemap 中，但不进入列表/归档/搜索/RSS，避免首页出现重复文章；
- 译文里独有的标签不会出现在标签云，但会生成对应的标签页，保证页内标签链接不失效；
- 把 `language` 改成 `en` 后默认展示英文版本，切回 `zh-CN` 即恢复中文默认。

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
