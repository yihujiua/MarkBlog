+++
title = "在 Emacs 里写 markblog：单文件零依赖集成"
date = "2026-12-25"
description = "用 editors/emacs/markblog.el 在 Emacs 内完成新建、列表、构建、预览、发布、配置与图片插入。"
tags = ["markblog", "emacs", "工作流"]
draft = false
+++

# 在 Emacs 里写 markblog

Emacs 是 markblog 的首要编辑工具。仓库自带 `editors/emacs/markblog.el`：**单文件、零外部包依赖**（建议 Emacs 28.1+，不需要 MELPA），只用 Emacs 内置能力，Emacs 运行在宿主机，通过同一套 CLI / 容器封装调用 markblog。

## 安装配置

```elisp
(use-package markblog
  :load-path "/path/to/MarkBlog/editors/emacs"
  :mode ("/posts/.*\\.md\\'" . markblog-mode)
  :custom
  ;; 站点不在 MarkBlog 仓库内时，显式指向仓库的容器封装：
  ;; (markblog-command '("bash" "/path/to/MarkBlog/scripts/markblog.sh"))
  (markblog-base-url "https://yihujiua.github.io/MarkBlog")
  (markblog-validate-on-save t)
  :bind ("C-c m" . markblog-menu))
```

不用 `use-package` 时：

```elisp
(add-to-list 'load-path "/path/to/MarkBlog/editors/emacs")
(require 'markblog)
(add-to-list 'auto-mode-alist '("/posts/.*\\.md\\'" . markblog-mode))
```

- 项目根通过向上查找 `blog.toml` 自动定位；
- 命令默认优先调用项目里的 `scripts/markblog.sh`（自动设置 `MARKBLOG_WORKSPACE`），否则回退 `markblog` 可执行文件；`markblog-command` 可覆盖为字符串或列表；
- 已有 Markdown 配置的用户可叠加 `markblog-frontmatter-mode`（minor mode），只负责 `+++` TOML frontmatter 高亮与校验。

## 常用命令

| 命令 | 作用 |
| --- | --- |
| `markblog-new` | 新建草稿并打开文件 |
| `markblog-list` | 文章列表（`*markblog-list*`：`RET` 打开、`d` 删除、`g` 刷新） |
| `markblog-show` / `markblog-edit` | 查看 / 打开指定 id 的文章 |
| `markblog-build` | 异步构建；`C-u` 可临时输入 `--base-url` |
| `markblog-verify` | 异步校验产物 |
| `markblog-preview-start` / `markblog-preview-stop` | 启动/停止 `serve` 预览并打开浏览器 |
| `markblog-publish` | 先运行 `publish --dry-run` 展示摘要并确认，再真正发布；目标来自 `doctor --json` |
| `markblog-config-get` / `markblog-config-set` | 读取配置；修改前显示 `--dry-run` diff 并确认 |
| `markblog-assets-add` | 上传图片到 `static/uploads/` 并在光标处插入 Markdown 引用 |
| `markblog-validate-buffer` | 校验当前 buffer（`markblog-validate-on-save` 可保存时自动执行） |
| `markblog-doctor` | 诊断版本、配置、主题、i18n、发布目标 |
| `markblog-menu` | 菜单（内置 `transient` 可用时显示面板，否则退回 `completing-read`） |

`markblog-mode` 下的建议键位：

```text
C-c C-b  build          C-c C-v  verify
C-c C-p  启动预览       C-c C-k  停止预览
C-c C-u  publish        C-c C-i  插入图片资源
C-c C-t  校验 buffer    C-c C-m  markblog-menu
```

## 从编辑到发布

1. `markblog-new` 新建草稿并打开；
2. 写正文，`markblog-assets-add` 插入图片引用；
3. `markblog-preview-start` 在浏览器里看草稿效果；
4. 把 frontmatter 的 `draft` 改为 `false`；
5. `markblog-build` + `markblog-verify`（`C-u` 可临时指定 base URL）；
6. `markblog-publish` 先看 dry-run 摘要，确认后发布。

## 无外部包的 ERT 回归

```bash
bash scripts/test_emacs.sh
# 等价：
emacs --batch -Q -L editors/emacs -l editors/emacs/test/markblog-test.el -f ert-run-tests-batch-and-exit
```

现有 8 个 ERT 测试覆盖 frontmatter 边界解析、文章列表 JSON 解析、配置字段解析、项目根定位、命令调用与 `MARKBLOG_WORKSPACE` 注入、非零退出码、发布 dry-run 流程和 `assets add` 插入引用。

## 继续读

- [写文章：frontmatter、草稿、图片与 Markdown](/posts/writing-and-assets.html)
- [零安装开始写博客：Docker + 几个命令](/posts/getting-started.html)
