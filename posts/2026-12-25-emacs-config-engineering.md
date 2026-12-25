+++
title = "把 Emacs 配置做成工程：Omarchy 集成、模块化与 Git 子模块"
date = "2026-12-25"
description = "从 Omarchy 托管的默认配置出发，搭建可版本控制、模块化、可验证的个人 Emacs 工程：托管文件隔离、git submodule 插件管理、日常验证与恢复流程。"
tags = ["emacs", "配置", "git", "工作流"]
draft = false
+++

# 把 Emacs 配置做成工程：Omarchy 集成、模块化与 Git 子模块

Emacs 配置往往从一份 `init.el` 开始，几个月后长成几十个散落的插件、自写函数和互相冲突的钩子。在 Omarchy 上还有一层额外约束：桌面环境自带的 `omarchy-emacs` 会管理一部分文件，直接改这些文件，下一次更新就可能被覆盖。

这篇文章记录一次完整的重构：把 `~/.config/emacs` 变成一个 git 仓库，保留 Omarchy 的主题与字体同步，把个人配置拆成模块，用 git 子模块固定插件版本，最后补上可重复执行的检查与重载流程。

## 为什么默认配置需要工程化

Omarchy 的 `omarchy-emacs` 安装好之后，`~/.config/emacs` 大致是这样：

| 文件 | 归属 | 特点 |
| --- | --- | --- |
| `omarchy.el` | `omarchy-emacs` 托管 | 只是薄壳，加载 `/usr/share/omarchy-emacs/config/omarchy.el` |
| `themes/omarchy-theme.el` | `omarchy-emacs` 托管 | 每次运行 `omarchy-emacs-setup` 都会覆盖 |
| `init.el` | 用户 | 只在不存在时从模板复制 |
| `shell-bashrc` | 用户 | 只在不存在时复制，供 `shell-mode` 使用 |

真正实现主题同步、字体同步、文件监听、`server-start` 和 `shell-mode` 配置的代码在系统包 `/usr/share/omarchy-emacs/` 里。个人改动如果写进 `omarchy.el` 或主题文件，升级时就会被冲掉；如果没有 git，也很难回答“上个月能用的配置改了什么”。

重构后的目标很明确：

- Omarchy 继续负责主题、字体、`shell-mode` 和服务启动；
- 个人配置放进独立模块，可读、可 diff、可回滚；
- 插件版本由仓库锁定，不依赖启动时联网下载；
- 每次修改都有统一的检查和重启验证命令。

## 先划清边界：哪些文件不能改

第一步不是写配置，而是区分“系统托管”和“个人所有”。

- `omarchy.el`、`themes/omarchy-theme.el` 不手改，直接加入 `.gitignore`。
- 长期自定义只写进 `init.el` 和 `lisp/my-*.el`。
- 主题颜色由 Omarchy 生成到 `~/.local/state/omarchy/current/theme/omarchy-colors.el`，模板在 `~/.config/omarchy/themed/omarchy-colors.el.tpl`，不要编辑生成结果。
- `shell-bashrc` 只作为 Emacs `shell-mode` 的 bashrc（`explicit-bash-args` 带 `--noediting`），个人 shell 补充放 `~/.bashrc.emacs`。

这里有一个非常容易忽略的坑：**`~/.emacs.d` 目录不能存在**。Emacs 31 在选择配置目录时，只要发现 `~/.emacs.d` 存在（哪怕是个空目录），就会优先使用它而不是 `~/.config/emacs`。结果就是配置看起来“消失了”，Omarchy 集成也静默失效。删除这个空目录并重启 `emacs.service` 后，`~/.config/emacs` 才会重新生效。

## 目录结构与加载链

最终的项目结构如下：

```text
~/.config/emacs/
├── early-init.el          # 启动早期设置：GC、关闭 package.el 自动加载
├── init.el                # 入口：加载 Omarchy -> 注册路径 -> 加载模块
├── lisp/
│   ├── my-core.el         # 路径、备份/缓存、编码、基础交互
│   ├── my-ui.el           # 行号、括号高亮、最近文件、自动刷新
│   ├── my-completion.el   # Vertico / Consult / Corfu 等
│   ├── my-git.el          # Magit
│   ├── my-dev.el          # Eglot / project.el / Treesit / Flymake
│   ├── my-python.el       # Python 模式与 Eglot
│   ├── my-web.el          # JS / TS / CSS / HTML
│   ├── my-shell.el        # shell-mode / eshell / eat
│   ├── my-markdown.el     # Markdown（gfm-mode）
│   └── my-keys.el         # 快捷键与 which-key
├── site-lisp/             # 14 个插件 git 子模块
├── themes/
├── var/                   # 运行时生成：备份、custom.el、recentf、Tramp 历史
├── scripts/check.el       # 语法检查脚本
├── Makefile
├── shell-bashrc
├── README.md
└── AGENTS.md
```

`early-init.el` 负责两件事：关闭 `package-enable-at-startup`（因为插件不走 `package.el`），以及在启动阶段临时放宽 GC 阈值，启动完成后恢复。

`init.el` 是唯一入口，顺序固定：

1. 加载 `omarchy.el`（如果存在），保留 Omarchy 的全部集成；
2. 把 `lisp/` 加入 `load-path`；
3. 扫描 `site-lisp/*/`，把插件根目录以及其中的 `lisp/`、`extensions/` 子目录加入 `load-path`；
4. 设置 `custom-file` 为 `var/custom.el`；
5. 按顺序 `require` 十个 `my-*` 模块；
6. 最后加载 `var/custom.el`。

第 3 步的写法值得单独展示，因为它解决了一个实际踩到的坑：

```elisp
(dolist (dir (directory-files site-lisp t "\\`[^.]"))
  (when (file-directory-p dir)
    (add-to-list 'load-path dir)
    (dolist (sub-name '("lisp" "extensions"))
      (let ((sub (expand-file-name sub-name dir)))
        (when (file-directory-p sub)
          (add-to-list 'load-path sub))))))
```

不是所有插件都把 `.el` 文件放在仓库根目录：Magit、Transient、With-Editor 的源码在 `lisp/` 下；Corfu 新版把自动补全拆到了 `extensions/corfu-auto.el`。只把插件根目录加入 `load-path` 时，Emacs 启动会报 `Cannot open load file: corfu-auto`，守护进程直接起不来。

另外，模块统一使用 `my-` 前缀和同名 `(provide 'my-*)`。不要命名成 `python.el`、`shell.el`、`git.el` 这类文件：它们和 Emacs 内置库同名，会覆盖内置功能，导致其他包加载时拿到错误的 feature。

## 用 git 子模块管理插件

插件管理常见的方案是 `package.el`、`straight.el` 或系统包。这次选择了更朴素的方式：**每个插件一个 git 子模块，放在 `site-lisp/<插件名>/`**。

当前仓库锁定了 14 个插件：

| 用途 | 插件 |
| --- | --- |
| 补全 | `compat`、`vertico`、`consult`、`marginalia`、`orderless`、`corfu`、`cape` |
| Git | `magit`、`transient`、`with-editor`、`cond-let`、`llama` |
| 写作 | `markdown-mode` |
| 终端 | `eat` |

Emacs 31 自带的 `use-package`、`eglot`、`treesit`、`project.el`、`which-key`、`eshell` 等不需要额外安装。模块里统一写 `use-package ... :ensure nil`，明确禁止 `package.el` 在启动时联网安装。

常用操作：

```bash
# 新机器初始化或同步子模块
make deps

# 新增插件：同时记录 .gitmodules 和固定 commit
git submodule add <仓库地址> site-lisp/<插件名>

# 查看所有子模块状态
git submodule status --recursive

# 固定或回退某个插件的版本
git -C site-lisp/vertico checkout <commit>
git add site-lisp/vertico .gitmodules
git commit -m "chore: 固定 vertico 版本"
```

这样做的收益是版本明确：主仓库的每个 commit 对应一组确定的插件 commit，回滚配置时插件一起回滚。代价也要接受：新克隆仓库后必须先 `make deps`，否则 `use-package :ensure nil` 会因为找不到插件而报错。

## 模块划分与配置亮点

### 补全：小而完整的组合

`my-completion.el` 组合了 Vertico、Marginalia、Orderless、Consult、Corfu 和 Cape：

- Vertico 负责 minibuffer 候选列表；
- Orderless 提供分词匹配，文件补全仍保留 `basic` 和 `partial-completion`；
- Consult 提供缓冲区切换、搜索、最近文件等命令；
- Corfu 负责缓冲区内的自动补全，配合 Cape 的 `cape-dabbrev`、`cape-file`。

### Git 与开发

`my-git.el` 只启用 Magit，并把显示方式改成除 diff 外尽量复用当前窗口。

`my-dev.el` 配置 Emacs 内置能力：Eglot、project.el、Treesit、Eldoc、Flymake，并把 `read-process-output-max` 调到 1MB，减少 LSP 大输出时的卡顿。

语言模块遵循“有服务器才自动启用”的原则，避免没装语言服务器时每次打开文件都弹错误：

- Python：检测到 `pyright-langserver` 或 `pylsp` 才调用 `eglot-ensure`；
- JS/TS/TSX：检测到 `typescript-language-server` 才启用 Eglot；
- 缩进按语言单独设置，Python 4 空格，JS/CSS/HTML 2 空格。

### Shell、Markdown 与界面

- `my-shell.el` 不覆盖 Omarchy 已经配好的 `shell-mode`，只补充 comint 滚动、eshell 和纯 Elisp 的 Eat 终端；
- `my-markdown.el` 把 `.md` / `.markdown` 映射到 `gfm-mode`，启用原生代码块高亮和自动换行；
- `my-ui.el` 打开行号、列号、括号高亮、自动配对、外部修改自动刷新，并把 recentf 保存到 `var/`；
- `my-core.el` 把备份、自动保存、`custom.el`、Tramp 历史全部收进 `var/`，仓库根目录保持干净。

### 快捷键集中管理

所有个人快捷键以 `C-c` 为前缀，统一放在 `my-keys.el`：

| 按键 | 功能 |
| --- | --- |
| `C-c f` | 打开文件 |
| `C-c b` | 切换缓冲区（consult-buffer） |
| `C-c r` | 最近文件（consult-recent-file） |
| `C-c g` | 项目内搜索（consult-ripgrep） |
| `C-c l` | 当前文件搜索（consult-line） |
| `C-c m` | Magit 状态 |
| `C-c e` | Eat 终端 |
| `C-c p` | 项目内找文件（project-find-file） |
| `C-c c` | 编译（compile） |
| `C-c s` | shell-mode |

## 验证与重载工作流

配置工程最容易出问题的地方不是写代码，而是“改完不知道有没有生效”。仓库提供两个固定命令：

```bash
make check
make reload
```

`make check` 做两件事：

1. 用 `emacs --batch -Q -l scripts/check.el` 对 `early-init.el`、`init.el` 和 `lisp/*.el` 做括号/语法检查；
2. 用 `git submodule status --recursive` 检查是否有未初始化的子模块（输出以 `-` 开头就会失败）。

`make reload` 重启 systemd 用户单元 `emacs.service`，再执行 `emacsclient --eval t` 确认守护进程可连接。改完配置后的推荐流程是：

```bash
cd ~/.config/emacs
make check
make reload
systemctl --user status emacs.service --no-pager -n 30
```

最后一条命令很重要：`use-package` 的加载错误通常只出现在日志里，不一定会让 `emacsclient` 失败。之前 `corfu-auto` 找不到时，服务反复重启，答案就在 `systemctl --user status` 的输出里。

还要区分几个“重载”：

- `omarchy-restart-emacs`：只重新加载系统版 `omarchy.el` 并重应用主题/字体，不重载 `init.el`，也不重启守护进程；
- `emacsclient --eval '(load-file "~/.config/emacs/init.el")'`：重载 `init.el`，适合临时验证；
- `systemctl --user restart emacs.service`：完整重启，改了 minor mode 初始化或模块结构后优先用它。

## 新机器恢复与后续

配置仓库推送到私有远程后，新机器恢复只需要几步：

```bash
git clone <仓库地址> ~/.config/emacs
cd ~/.config/emacs
make deps
omarchy-emacs-setup
systemctl --user restart emacs.service
```

前提是系统已经安装 `omarchy-emacs`，并且确认 `~/.emacs.d` 不存在。`omarchy-emacs-setup` 会补回托管的 `omarchy.el` 和 `themes/omarchy-theme.el`，不会覆盖已经存在的 `init.el` 和 `shell-bashrc`。

开发相关的语言服务器和 Treesit 语法包是可选外部依赖：Python 可装 `pyright` 或 `pylsp`，前端可装 `typescript-language-server`，Treesit 语法包可以用 `M-x treesit-install-language-grammar` 安装。没有它们时，基础编辑和语法高亮仍然正常。

这次重构没有引入复杂的包管理器或宏框架，核心只有三件事：**不碰托管文件、用 git 子模块固定插件、用固定命令验证每次改动**。对个人配置来说，这已经足够可靠，也方便以后逐步增加新模块。

如果你也在用 markblog，可以继续看 [在 Emacs 里写 markblog](/posts/emacs-workflow.html)，把文章编辑、构建和发布也接进同一套 Emacs 工作流。
