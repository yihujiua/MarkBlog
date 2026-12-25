+++
title = "配置与命令：把 blog.toml 和退出码用明白"
date = "2026-12-21"
description = "blog.toml 的八个字段、config 命令的原子写与 diff、参数优先级、退出码约定和 JSON 输出。"
tags = ["markblog", "配置", "cli"]
draft = false
+++

# 配置与命令

站点配置只有一个事实来源：站点根目录的 `blog.toml`。所有命令共享同一套配置读取、校验与缓存键逻辑。

## 八个配置字段

字段由 `src/config.rs` 的 `CONFIG_SCHEMA` 统一声明，同时驱动校验、`config list` 与增量缓存键：

| 字段 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `title` | string | `My Blog` | 站点标题 |
| `description` | string | `Written in Markdown` | 站点描述，也用于首页/文摘 |
| `author` | string | `Anonymous` | 作者，显示在页脚 |
| `base_url` | url | `http://localhost:8080` | RSS / sitemap / robots 需要的绝对地址，可带子路径 |
| `language` | enum | `zh-CN` | 加载 `i18n/<language>.toml` |
| `page_size` | int | `10` | 首页每页文章数；超过后生成 `page/N.html` |
| `theme` | enum | `default` | 主题目录名：`themes/<theme>/` |
| `utc_offset` | string | `+08:00` | 固定本地时区偏移，决定 `new` 的默认日期与页脚年份 |

优先级只有三层：

```text
默认值  <  blog.toml  <  CLI --base-url（仅本次命令临时覆盖，不落盘）
```

`--base-url` 的优先级由测试锁定：覆盖会改变最终生效值、产物身份与增量缓存键，但不会改写 `blog.toml`。

## config 命令

```bash
./scripts/markblog.sh config list            # 表格：key = value (类型, 来源层)
./scripts/markblog.sh config list --json     # fields[{key,value,default,type,source,affects_cache,...}]
./scripts/markblog.sh config get title
./scripts/markblog.sh config set title "顶层视野" --dry-run
./scripts/markblog.sh config set title "顶层视野"
```

`config set` 的行为：

- 先按 schema 校验键和值，非法键/值返回退出码 2，**文件保持不变**；
- 写入采用行级更新，保留 `blog.toml` 里的注释与其他行；
- 通过暂存 → 备份 → rename 原子提交，失败回滚；
- 改回基线值后，产物 digest 也会回到基线（缓存键取的是最终生效值）；
- 所有字段都标记 `affects_cache = true`。

常用示例：把部署地址和主题切换成线上配置。

```bash
./scripts/markblog.sh config set base_url https://yihujiua.github.io/MarkBlog
./scripts/markblog.sh config set theme paper
```

## 退出码约定

| 退出码 | 含义 |
| --- | --- |
| `0` | 成功 |
| `1` | 运行时 / 发布适配器失败 |
| `2` | 输入或配置校验错误（未知参数、非法配置、非法资源等） |
| `3` | 前置条件 / verify / 契约冲突（含本地地址产物、子路径链接错误） |
| `4` | 未注册的发布目标 |

未知参数会被参数白名单拒绝并返回退出码 2，避免拼错命令时静默执行。

## 机器可读输出

需要脚本或编辑器集成时，多数命令支持 `--json`，输出为单行 JSON：

```bash
./scripts/markblog.sh list --json
./scripts/markblog.sh show why-static --json
./scripts/markblog.sh config list --json
./scripts/markblog.sh doctor --json
./scripts/markblog.sh publish --target netlify --dry-run --json
```

`doctor --json` 汇总版本、扩展接口（E1/E2/E7）、配置生效值、主题列表、i18n 列表与发布目标状态（`required_env` 只返回变量名与 `ready`，绝不返回值）。

## 继续读

- [换主题与多语言：逐文件回退的主题包和 i18n](/posts/themes-and-i18n.html)
- [构建、校验与发布：digest 门禁与 GitHub Pages](/posts/build-verify-publish.html)
- [写文章：frontmatter、草稿、图片与 Markdown](/posts/writing-and-assets.html)
