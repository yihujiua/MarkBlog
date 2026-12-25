# 配置（blog.toml）

配置保存在站点根目录 `blog.toml`。优先级：`默认值 < blog.toml < CLI --base-url`（`--base-url` 只影响本次命令，不落盘）。

## 字段（由 `CONFIG_SCHEMA` 统一声明）

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `title` | string | `My Blog` | 站点标题 |
| `description` | string | `Written in Markdown` | 站点描述 |
| `author` | string | `Anonymous` | 作者 |
| `base_url` | url | `http://localhost:8080` | RSS/sitemap/robots 的绝对地址；可带子路径如 `https://user.github.io/blog` |
| `language` | enum | `zh-CN` | 加载 `i18n/<language>.toml`（自带 `zh-CN`、`en`） |
| `page_size` | int | `10` | 首页每页文章数 |
| `theme` | enum | `default` | `themes/<name>/`，逐文件回退到根目录模板/静态资源（自带 `compact`、`paper`、`console`；`console` 为工业控制台风格首页（Hero 双栏 + 构建管线终端卡片 + 核心能力图标卡 + 文章卡片网格）、品牌 Logo/Favicon 与图标 sprite、支持昼夜主题与浅/深色文章阅读面板；自托管 SIL OFL 字体 Syne（`static/fonts/syne-latin-variable.woff2` + `OFL-Syne.txt`，仅 Latin 子集，中文回退系统字体）） |
| `utc_offset` | string | `+08:00` | 固定本地时区偏移，决定 `new` 默认日期与页脚年份 |
| `tag_page_size` | int | `0` | 标签页每页文章数；`0` = 不分页（旧行为）；推荐大站点设为 `10` |
| `archive_layout` | enum | `single` | 归档布局：`single` = 单页全部年份（旧行为）；`year` = `/archive/` 年份索引 + `/archive/YYYY/` 每年页面；推荐 `year` |
| `search_excerpt_chars` | int | `600` | 搜索索引每篇正文摘录的字符上限；越小索引越轻；推荐 `200` |
| `toc` | enum | `off` | 文章目录：`off` = 不生成（旧行为）；`on` = 为 `h2`/`h3` 生成锚点与右侧滚动高亮 TOC；推荐 `on` |

> 新字段的默认值刻意保持旧行为（`0` / `single` / `600` / `off`），因此升级不会改变既有站点的产物 digest；`init` 生成的 `blog.toml` 会直接写入推荐值（`10` / `year` / `200` / `on`）。启用后：标签云按文章数倒序、标签与年份归档自动分页，分页导航使用窗口式渲染，`sitemap.xml` 同步包含新增页面。

## 命令

```bash
./scripts/markblog.sh config list          # 表格：key = value (type, source)
./scripts/markblog.sh config list --json   # 结构化：fields[{key,value,type,source,affects_cache,...}]
./scripts/markblog.sh config get title
./scripts/markblog.sh config set title "我的博客" --dry-run   # 只打印 old -> new，不落盘
./scripts/markblog.sh config set title "我的博客"             # schema 校验通过后原子写 blog.toml
```

- `config set` 采用行级更新，保留 `blog.toml` 中的注释；写入走「暂存 → 备份 → rename → 回滚」。
- 非法键或非法值退出码为 `2`，文件不变。
- 所有字段都参与增量缓存键（`affects_cache = true`），改回基线值后构建 digest 复原。
