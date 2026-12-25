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
| `theme` | enum | `default` | `themes/<name>/`，逐文件回退到根目录模板/静态资源（自带 `compact`、`paper`） |
| `utc_offset` | string | `+08:00` | 固定本地时区偏移，决定 `new` 默认日期与页脚年份 |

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
