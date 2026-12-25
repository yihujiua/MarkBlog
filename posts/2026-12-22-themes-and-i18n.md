+++
title = "换主题与多语言：逐文件回退的主题包和 i18n"
date = "2026-12-22"
description = "markblog 的主题不是黑盒：按文件回退模板与静态资源，再配合 i18n 文案表即可完成换肤与多语言。"
tags = ["markblog", "主题", "i18n"]
draft = false
+++

# 换主题与多语言

markblog 的主题系统刻意保持简单：**一个主题就是一个目录，按文件覆盖根目录的默认模板与静态资源**。

## 目录约定与逐文件回退

```text
templates/                默认模板（theme = default 时直接使用）
static/                   默认静态资源（含 uploads/）
themes/
  compact/
    templates/base.html
    static/style.css
  paper/
    templates/base.html
    static/style.css
i18n/
  zh-CN.toml
  en.toml
```

主题只需要提供想改的文件，其余文件自动沿用根目录默认版本。内置主题：

- `default`：默认主题，直接使用根目录 `templates/` 与 `static/`；
- `compact`：紧凑风格，覆盖 `base.html` 与 `style.css`；
- `paper`：暖色纸面风格，适合长文阅读。

`init` 引导生成的站点会同时带上 `compact` 与 `paper`，可以随时切换。

## 换主题

1. 预览前先改配置：

```bash
./scripts/markblog.sh config set theme paper
./scripts/markblog.sh config list | grep theme
```

2. 本地预览确认：

```bash
./scripts/markblog.sh serve
```

3. 正式构建并校验：

```bash
./scripts/markblog.sh build --base-url https://yihujiua.github.io/MarkBlog
./scripts/markblog.sh verify --base-url https://yihujiua.github.io/MarkBlog
```

`theme` 字段参与增量缓存键，换主题会触发重建，产物 digest 也会变化。

## 做一个自己的主题

在 `themes/mytheme/` 下按需放文件即可，例如只换基础模板与样式：

```text
themes/mytheme/templates/base.html
themes/mytheme/static/style.css
```

模板只做严格的 `{{key}}` 插值（缺 key 会直接报错），不提供循环/条件逻辑；循环与分支在 Rust 构建期生成好 HTML 再注入。可用的关键变量包括 `{{site_title}}`、`{{base_path}}`、`{{title}}`、`{{content}}`、`{{year}}`、`{{author}}` 以及 `{{i18n_*}}` 文案键。

样式推荐像内置主题一样用 CSS 变量集中管理颜色、字号、间距，方便后续再派生主题。

## 多语言 i18n

界面文案放在 `i18n/<language>.toml`，键名与模板里的 `{{i18n_xxx}}` 对应。文件缺失或缺少单个键时会回退内置中文默认表，不会因为缺翻译导致构建失败。

切换语言：

```bash
./scripts/markblog.sh config set language en
./scripts/markblog.sh build --json   # 报告里 language 会变为 en
```

要新增一门语言，只需新增 `i18n/<lang>.toml`，例如从 `i18n/en.toml` 复制后翻译各键，再执行 `config set language <lang>`。i18n 文件内容也参与输入指纹，改文案会触发增量缓存失效。

> 注意：`language` 字段只接受字母、数字、`-`、`_`，且对应文件必须位于 `i18n/` 下。

## 继续读

- [配置与命令：把 blog.toml 和退出码用明白](/posts/config-and-cli.html)
- [零安装开始写博客：Docker + 几个命令](/posts/getting-started.html)
- [构建、校验与发布：digest 门禁与 GitHub Pages](/posts/build-verify-publish.html)
