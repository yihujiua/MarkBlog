# Emacs 适配

`editors/emacs/markblog.el` 是单文件、零外部包依赖的 Emacs 集成（建议 Emacs 28.1+，只在 `emacs -Q` 下验证，不需要 MELPA）。
Emacs 运行在宿主机，所有操作通过 `markblog` 命令 / `scripts/markblog.sh` 容器封装完成。

## 安装配置

```elisp
(use-package markblog
  :load-path "/path/to/MarkBlog/editors/emacs"
  :mode ("/posts/.*\\.md\\'" . markblog-mode)
  :custom
  ;; 站点目录没有 scripts/markblog.sh 时，显式指向仓库里的容器封装：
  ;; (markblog-command '("bash" "/path/to/MarkBlog/scripts/markblog.sh"))
  (markblog-base-url "https://your.domain")
  (markblog-validate-on-save t)
  :bind ("C-c m" . markblog-menu))
```

不用 `use-package` 时：

```elisp
(add-to-list 'load-path "/path/to/MarkBlog/editors/emacs")
(require 'markblog)
(add-to-list 'auto-mode-alist '("/posts/.*\\.md\\'" . markblog-mode))
```

- 已有 Markdown 配置的用户可叠加 `markblog-frontmatter-mode`（minor mode），它只负责 `+++` TOML frontmatter 高亮与校验，不替换你的 `markdown-mode` 设置。
- 默认命令解析：项目根目录有 `scripts/markblog.sh` 时用 `bash scripts/markblog.sh`（容器封装，自动设置 `MARKBLOG_WORKSPACE`），否则回退为 `markblog` 可执行文件；可用 `markblog-command` 覆盖为字符串或列表。
- 项目根通过向上查找 `blog.toml` 自动定位。

## 命令（`M-x`）

| 命令 | 作用 |
| --- | --- |
| `markblog-new` | 新建草稿并打开文件 |
| `markblog-list` | 文章列表（`*markblog-list*`：`RET` 打开、`d` 删除、`g` 刷新） |
| `markblog-show` / `markblog-edit` | 查看 / 打开指定 id 的文章 |
| `markblog-build` | 异步构建；`C-u` 可临时输入 `--base-url` |
| `markblog-verify` | 异步校验产物 |
| `markblog-preview-start` / `markblog-preview-stop` | 启动/停止 `serve` 预览并打开浏览器 |
| `markblog-publish` | 先 `publish --dry-run` 展示摘要并确认，再真正发布；目标来自 `doctor --json` |
| `markblog-config-get` / `markblog-config-set` | 读取配置；修改前显示 `--dry-run` diff 并确认 |
| `markblog-assets-add` | 选择图片上传到 `static/uploads/` 并在光标处插入 Markdown 引用 |
| `markblog-validate-buffer` | 校验当前 buffer（`markblog-validate-on-save` 可保存时自动校验） |
| `markblog-doctor` | 诊断版本、配置、主题、i18n、发布目标就绪 |
| `markblog-menu` | 菜单（内置 `transient` 可用时显示面板，否则退回 `completing-read`） |

`markblog-mode` 下的建议键位：`C-c C-b` build、`C-c C-v` verify、`C-c C-p` 启动预览、`C-c C-k` 停止预览、`C-c C-u` publish、`C-c C-i` 插入图片资源、`C-c C-t` 校验 buffer、`C-c C-m` 菜单。

## 无外部包的 ERT 回归

```bash
bash scripts/test_emacs.sh
# 等价:
emacs --batch -Q -L editors/emacs -l editors/emacs/test/markblog-test.el -f ert-run-tests-batch-and-exit
```

## 人工验收清单（6 个核心动作）

- [ ] `markblog-new` 新建草稿并打开文件
- [ ] `markblog-list` 列出文章，可 `RET` 打开、`d` 删除
- [ ] `markblog-build` 异步完成并输出构建报告
- [ ] `markblog-preview-start` 打开本地预览，`markblog-preview-stop` 停止
- [ ] `markblog-publish` 先显示 dry-run 摘要，确认后完成发布
- [ ] `markblog-config-set` 先显示 diff，确认后写入 `blog.toml`
