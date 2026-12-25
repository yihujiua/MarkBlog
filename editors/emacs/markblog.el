;;; markblog.el --- Emacs integration for the markblog CLI  -*- lexical-binding: t; -*-

;; Version: 0.7.0
;; Package-Requires: ((emacs "28.1"))
;; Keywords: tools, markdown, blog
;; URL: https://example.invalid/markblog

;;; Commentary:
;; Single-file, zero-external-dependency integration for markblog（纯 CLI）。
;; All operations shell out to the `markblog` command (default: project's
;; scripts/markblog.sh which runs the Docker wrapper; falls back to `markblog`).
;; Emacs runs on the host; containers are one-shot via the CLI wrapper.

;;; Code:

(require 'json)
(require 'tabulated-list)
(require 'subr-x)
(require 'seq)

(defgroup markblog nil
  "Emacs integration for markblog."
  :group 'tools
  :prefix "markblog-")

(defcustom markblog-command nil
  "Command prefix used to invoke markblog.
Nil means auto-detect: prefer `<project>/scripts/markblog.sh` (run with bash),
otherwise fall back to an executable named `markblog`.
May be a list of strings or a single shell-like string."
  :type '(choice (const :tag "Auto-detect" nil)
                 (string :tag "Command string")
                 (repeat :tag "Command list" string)))

(defcustom markblog-base-url nil
  "Default `--base-url` passed to build/verify/publish commands.
When nil, no base URL flag is added by default (use prefix arg to prompt)."
  :type '(choice (const :tag "None" nil) string))

(defcustom markblog-validate-on-save nil
  "When non-nil, validate the buffer with `markblog validate` after saving."
  :type 'boolean)

(defvar markblog--preview-process nil
  "Current preview `serve` process started from Emacs.")

(defvar-local markblog--list-root nil
  "Project root for the current `markblog-list-mode` buffer.")

;;;; JSON and command helpers

(defun markblog--parse-json (text)
  "Parse single-line JSON TEXT into alist/list structures."
  (json-parse-string (string-trim text)
                     :object-type 'alist
                     :array-type 'list
                     :null-object nil
                     :false-object :false))

(defun markblog-project-root (&optional directory)
  "Locate the markblog project root containing blog.toml above DIRECTORY."
  (let* ((start (or directory
                    (and buffer-file-name (file-name-directory buffer-file-name))
                    default-directory))
         (dir (locate-dominating-file start "blog.toml")))
    (when dir (file-name-as-directory (expand-file-name dir)))))

(defun markblog--root-or-error (&optional directory)
  (or (markblog-project-root directory)
      (user-error "未找到 blog.toml：请先 markblog init，或在站点目录内使用")))

(defun markblog--command-prefix (root)
  "Resolve the command prefix for ROOT."
  (cond
   ((and markblog-command (listp markblog-command)) markblog-command)
   ((stringp markblog-command) (split-string-and-unquote markblog-command))
   ((file-executable-p (expand-file-name "scripts/markblog.sh" root))
    (list "bash" (expand-file-name "scripts/markblog.sh" root)))
   (t (list "markblog"))))

(defun markblog--environment (root)
  "Return `process-environment` with MARKBLOG_WORKSPACE set to ROOT."
  (let* ((entry (concat "MARKBLOG_WORKSPACE=" (directory-file-name root)))
         (rest (seq-remove (lambda (e) (string-prefix-p "MARKBLOG_WORKSPACE=" e))
                           process-environment)))
    (cons entry rest)))

(defun markblog--call (root args)
  "Synchronously run markblog ARGS in ROOT.
Returns a cons (EXIT-CODE . OUTPUT-TEXT)."
  (let* ((argv (append (markblog--command-prefix root) args))
         (buf (generate-new-buffer " *markblog-call*"))
         (default-directory (file-name-as-directory root))
         (process-environment (markblog--environment root))
         (code nil))
    (unwind-protect
        (progn
          (setq code (apply #'call-process (car argv) nil (list buf t) nil (cdr argv)))
          (cons (if (integerp code) code 1)
                (with-current-buffer buf (buffer-string))))
      (kill-buffer buf))))

(defun markblog--call-ok (root args)
  "Run ARGS in ROOT; signal `user-error` with output on failure; return output."
  (let* ((result (markblog--call root args))
         (code (car result))
         (out (cdr result)))
    (if (eq code 0)
        out
      (user-error "markblog %s 失败（退出码 %s）: %s"
                  (string-join args " ") code
                  (string-trim (if (string-empty-p (string-trim out))
                                   "无输出" out))))))

(defun markblog--start-async (root args buffer-name &optional sentinel)
  "Start markblog ARGS in ROOT asynchronously into BUFFER-NAME.
SENTINEL defaults to a display-and-message sentinel."
  (let* ((argv (append (markblog--command-prefix root) args))
         (buf (get-buffer-create buffer-name))
         (default-directory (file-name-as-directory root))
         (process-environment (markblog--environment root)))
    (with-current-buffer buf
      (erase-buffer)
      (insert (format "$ %s\n\n" (string-join argv " "))))
    (make-process
     :name "markblog"
     :buffer buf
     :command argv
     :connection-type 'pipe
     :sentinel (or sentinel
                    (lambda (proc _event)
                      (when (memq (process-status proc) '(exit signal))
                        (message "markblog: %s（退出码 %s）"
                                 (if (eq (process-status proc) 'exit)
                                     (if (zerop (process-exit-status proc)) "完成" "失败")
                                   "被终止")
                                 (process-exit-status proc)))))
     :noquery t)
    (display-buffer buf)
    buf))

(defun markblog--run-sync-and-show (root args buffer-name)
  "Run ARGS in ROOT synchronously and show output in BUFFER-NAME."
  (let ((result (markblog--call root args)))
    (with-current-buffer (get-buffer-create buffer-name)
      (erase-buffer)
      (insert (format "$ markblog %s\n\n%s" (string-join args " ") (cdr result)))
      (display-buffer (current-buffer)))
    (when (/= (car result) 0)
      (user-error "markblog %s 退出码 %s" (string-join args " ") (car result)))
    (cdr result)))

;;;; Frontmatter detection / font-lock

(defun markblog--frontmatter-bounds ()
  "Return (BEG . END) of the `+++` frontmatter block, or nil."
  (save-excursion
    (goto-char (point-min))
    (when (looking-at-p "\\`\\+\\+\\+\\(?:\r?\n\\)")
      (let ((beg (line-beginning-position)))
        (forward-line 1)
        (when (re-search-forward "^\\+\\+\\+[ \t]*$" nil t)
          (cons beg (match-end 0)))))))

(defun markblog--fontify-frontmatter (limit)
  "Font-lock matcher for TOML keys inside the frontmatter block."
  (let ((bounds (markblog--frontmatter-bounds)))
    (when (and bounds (>= (point) (car bounds)) (< (point) (cdr bounds)))
      (let ((end (min limit (cdr bounds))))
        (if (re-search-forward "^\\([A-Za-z_][A-Za-z0-9_-]*\\)[ \t]*=" end t)
            (progn
              (set-match-data (list (match-beginning 1) (match-end 1)))
              t)
          nil)))))

(defun markblog--setup-frontmatter ()
  (font-lock-add-keywords nil '((markblog--fontify-frontmatter . font-lock-variable-name-face)) t)
  (font-lock-add-keywords nil '(("\\`\\+\\+\\+$\\|^\\+\\+\\+[ \t]*$" . font-lock-preprocessor-face)) t))

(define-minor-mode markblog-frontmatter-mode
  "Minor mode: highlight markblog TOML frontmatter on top of your Markdown setup."
  :lighter " MB"
  (if markblog-frontmatter-mode
      (markblog--setup-frontmatter)
    (font-lock-remove-keywords nil '((markblog--fontify-frontmatter . font-lock-variable-name-face)))))

(defun markblog--mode-body ()
  (markblog--setup-frontmatter)
  (when markblog-validate-on-save
    (add-hook 'after-save-hook #'markblog-validate-buffer nil t))
  (setq-local font-lock-multiline t)
  (font-lock-ensure))

(if (fboundp 'markdown-mode)
    (define-derived-mode markblog-mode markdown-mode "MarkBlog"
      "Major mode for markblog posts (Markdown + TOML frontmatter)."
      (markblog--mode-body))
  (define-derived-mode markblog-mode text-mode "MarkBlog"
    "Major mode for markblog posts (Markdown + TOML frontmatter)."
    (markblog--mode-body)))

(with-eval-after-load 'files
  (add-to-list 'auto-mode-alist '("/posts/.*\\.md\\'" . markblog-mode)))

;;;; Content commands

(defun markblog--post-file (root id)
  "Find the post file for ID under ROOT/posts."
  (let ((dir (expand-file-name "posts" root)))
    (when (file-directory-p dir)
      (seq-find (lambda (f)
                  (or (string-suffix-p (concat "-" id ".md") f)
                      (string= (file-name-nondirectory f) (concat id ".md"))))
                (directory-files dir t "\\.md\\'")))))

(defun markblog-new (slug &optional draft)
  "Create a new post with SLUG (default draft)."
  (interactive (list (read-string "Slug: ")
                     (or current-prefix-arg t)))
  (let* ((root (markblog--root-or-error))
         (out (markblog--call-ok root (append (list "new" slug) (when draft '("--draft")))))
         (file (and (string-match "^已创建: \\(.+\\)$" out) (match-string 1 out))))
    (message "%s" (string-trim out))
    ;; `new` creates a draft by default; --draft is accepted explicitly for clarity.
    (if (and file (file-exists-p file))
        (find-file file)
      (when-let* ((f (markblog--post-file root slug)))
        (find-file f)))
    slug))

(defun markblog--find-field (alist key)
  (cdr (assq key alist)))

(defun markblog--parse-post-list (text)
  "Return list of post alists from `markblog list --json` output TEXT."
  (let* ((obj (markblog--parse-json text))
         (posts (markblog--find-field obj 'posts)))
    (mapcar (lambda (p)
              (list (cons 'id (or (cdr (assq 'id p)) ""))
                    (cons 'title (or (cdr (assq 'title p)) ""))
                    (cons 'date (or (cdr (assq 'date p)) ""))
                    (cons 'description (or (cdr (assq 'description p)) ""))
                    (cons 'draft (eq t (cdr (assq 'draft p))))))
            posts)))

(defun markblog-list-open ()
  "Open the post at point in `markblog-list-mode`."
  (interactive)
  (let* ((id (aref (tabulated-list-get-entry) 0))
         (file (markblog--post-file markblog--list-root id)))
    (if file (find-file file) (user-error "找不到文章文件: %s" id))))

(defun markblog-list-delete ()
  "Delete the post at point (requires confirmation)."
  (interactive)
  (let* ((id (aref (tabulated-list-get-entry) 0)))
    (when (yes-or-no-p (format "删除文章 %s？不可恢复 " id))
      (markblog--call-ok markblog--list-root (list "delete" id "--yes"))
      (markblog-list-refresh))))

(defvar markblog-list-mode-map
  (let ((map (make-sparse-keymap)))
    (set-keymap-parent map tabulated-list-mode-map)
    (define-key map (kbd "RET") #'markblog-list-open)
    (define-key map (kbd "d") #'markblog-list-delete)
    (define-key map (kbd "g") #'markblog-list-refresh)
    map))

(define-derived-mode markblog-list-mode tabulated-list-mode "MarkBlog-List"
  "Major mode for listing markblog posts."
  (setq tabulated-list-format [("ID" 26 t) ("DATE" 12 nil) ("STATUS" 10 nil) ("TITLE" 0 t)])
  (setq tabulated-list-sort-key '("DATE" . t))
  (tabulated-list-init-header))

(defun markblog-list-refresh ()
  "Refresh the `*markblog-list*` buffer from `markblog list --json`."
  (interactive)
  (let* ((root (or markblog--list-root (markblog--root-or-error)))
         (posts (markblog--parse-post-list
                 (markblog--call-ok root '("list" "--json")))))
    (with-current-buffer (get-buffer-create "*markblog-list*")
      (markblog-list-mode)
      (setq markblog--list-root root)
      (setq tabulated-list-entries
            (mapcar (lambda (p)
                      (let ((id (cdr (assq 'id p))))
                        (list id
                              (vector id
                                      (cdr (assq 'date p))
                                      (if (cdr (assq 'draft p)) "draft" "published")
                                      (cdr (assq 'title p))))))
                    posts))
      (tabulated-list-print t)
      (display-buffer (current-buffer)))))

(defun markblog-list ()
  "List markblog posts (including drafts) in a tabulated buffer."
  (interactive)
  (let ((root (markblog--root-or-error)))
    (with-current-buffer (get-buffer-create "*markblog-list*")
      (setq markblog--list-root root))
    (markblog-list-refresh)))

(defun markblog-show (id)
  "Show post ID in a buffer."
  (interactive "sPost id: ")
  (let ((root (markblog--root-or-error)))
    (markblog--run-sync-and-show root (list "show" id) "*markblog-show*")))

(defun markblog-edit (id)
  "Open post ID in the current Emacs buffer."
  (interactive "sPost id: ")
  (let* ((root (markblog--root-or-error))
         (file (markblog--post-file root id)))
    (if file (find-file file) (user-error "找不到文章: %s" id))))

;;;; Build / verify / preview / publish

(defun markblog--base-url-args ()
  (if markblog-base-url (list "--base-url" markblog-base-url) '()))

(defun markblog-build (&optional base-url)
  "Build the site asynchronously.  With prefix arg, prompt for BASE-URL."
  (interactive
   (list (cond (current-prefix-arg (read-string "Base URL: " markblog-base-url))
               (t markblog-base-url))))
  (let* ((root (markblog--root-or-error))
         (args (append '("build") (if base-url (list "--base-url" base-url) '()))))
    (markblog--start-async root args "*markblog-build*")
    (message "markblog build 已启动：%s" (string-join args " "))))

(defun markblog-verify (&optional base-url)
  "Verify built artifacts asynchronously."
  (interactive
   (list (cond (current-prefix-arg (read-string "Base URL: " markblog-base-url))
               (t markblog-base-url))))
  (let* ((root (markblog--root-or-error))
         (args (append '("verify") (if base-url (list "--base-url" base-url) '()))))
    (markblog--start-async root args "*markblog-verify*")
    (message "markblog verify 已启动")))

(defun markblog-preview-start ()
  "Start `markblog serve` in the background and open the preview in a browser."
  (interactive)
  (let ((root (markblog--root-or-error)))
    (when (and markblog--preview-process (process-live-p markblog--preview-process))
      (user-error "预览进程已在运行（先 markblog-preview-stop）"))
    (let* ((argv (append (markblog--command-prefix root) '("serve")))
           (buf (get-buffer-create "*markblog-preview*"))
           (default-directory root)
           (process-environment (markblog--environment root)))
      (with-current-buffer buf
        (erase-buffer)
        (insert (format "$ %s\n\n" (string-join argv " "))))
      (setq markblog--preview-process
            (make-process
             :name "markblog-preview"
             :buffer buf
             :command argv
             :connection-type 'pipe
             :sentinel (lambda (proc _event)
                         (when (memq (process-status proc) '(exit signal))
                           (message "markblog preview 已停止（%s）" (process-status proc))))
             :noquery t))
      (display-buffer buf)
      (message "预览地址: http://127.0.0.1:8080/（Ctrl+C 由 markblog-preview-stop 停止进程）")
      (run-at-time 0.5 nil (lambda () (browse-url "http://127.0.0.1:8080/"))))))

(defun markblog-preview-stop ()
  "Stop the preview process started by `markblog-preview-start`."
  (interactive)
  (if (and markblog--preview-process (process-live-p markblog--preview-process))
      (progn
        (delete-process markblog--preview-process)
        (setq markblog--preview-process nil)
        (message "markblog preview 已停止"))
    (progn (setq markblog--preview-process nil)
           (message "没有正在运行的 preview 进程"))))

(defun markblog--doctor-object (root)
  (markblog--parse-json (markblog--call-ok root '("doctor" "--json"))))

(defun markblog--target-names (root)
  "Return list of publish target names from `doctor --json`."
  (let* ((doctor (markblog--doctor-object root))
         (targets (markblog--find-field doctor 'targets)))
    (mapcar (lambda (tgt) (cdr (assq 'name tgt))) targets)))

(defun markblog-publish (target)
  "Publish after a dry-run summary and confirmation."
  (interactive
   (let* ((root (markblog--root-or-error))
          (names (condition-case nil (markblog--target-names root) (error '("dist")))))
     (list (completing-read "发布目标: " names nil t nil nil (car names)))))
  (let* ((root (markblog--root-or-error))
         (dry-args (append (list "publish" "--target" target "--dry-run" "--json")
                           (markblog--base-url-args)))
         (summary (markblog--call-ok root dry-args))
         (buf (get-buffer-create "*markblog-publish*")))
    (with-current-buffer buf
      (erase-buffer)
      (insert (format "发布预演（%s）:\n%s\n" target summary)))
    (display-buffer buf)
    (if (yes-or-no-p (format "确认发布到 %s？ " target))
        (let ((real-args (append (list "publish" "--target" target)
                                 (markblog--base-url-args))))
          (markblog--start-async root real-args "*markblog-publish*")
          (message "markblog publish 已启动: %s" target))
      (message "已取消发布"))))

;;;; Config / validate / doctor / menu

(defun markblog--parse-config-fields (text)
  (let* ((obj (markblog--parse-json text))
         (fields (markblog--find-field obj 'fields)))
    (mapcar (lambda (f)
              (list (cons 'key (cdr (assq 'key f)))
                    (cons 'value (cdr (assq 'value f)))
                    (cons 'source (cdr (assq 'source f)))))
            fields)))

(defun markblog--config-fields (root)
  (markblog--parse-config-fields
   (markblog--call-ok root '("config" "list" "--json"))))

(defun markblog-config-get (key)
  "Get config KEY."
  (interactive
   (let* ((root (markblog--root-or-error))
          (keys (mapcar (lambda (f) (cdr (assq 'key f))) (markblog--config-fields root))))
     (list (completing-read "配置项: " keys nil t))))
  (let* ((root (markblog--root-or-error))
         (value (string-trim (markblog--call-ok root (list "config" "get" key)))))
    (message "%s = %s" key value)
    value))

(defun markblog-config-set (key value)
  "Set config KEY to VALUE after showing dry-run diff and confirming."
  (interactive
   (let* ((root (markblog--root-or-error))
          (fields (markblog--config-fields root))
          (key (completing-read "配置项: " (mapcar (lambda (f) (cdr (assq 'key f))) fields) nil t))
          (cur (cdr (assq 'value (seq-find (lambda (f) (equal (cdr (assq 'key f)) key)) fields))))
          (value (read-string (format "%s (当前 %s): " key (or cur "")))))
     (list key value)))
  (let* ((root (markblog--root-or-error))
         (dry (markblog--call-ok root (list "config" "set" key value "--dry-run"))))
    (message "预演: %s" (string-trim dry))
    (when (yes-or-no-p (format "写入配置？%s " (string-trim dry)))
      (let ((res (markblog--call-ok root (list "config" "set" key value))))
        (message "%s" (string-trim res))))))

(defun markblog--parse-asset (text)
  "Parse `markblog assets add --json` output into an alist."
  (let ((obj (markblog--parse-json text)))
    (list (cons 'id (cdr (assq 'id obj)))
          (cons 'file (cdr (assq 'file obj)))
          (cons 'markdown (cdr (assq 'markdown obj))))))

(defun markblog-assets-add (file)
  "Upload FILE to static/uploads/ and insert its Markdown reference at point."
  (interactive (list (read-file-name "图片文件: ")))
  (let* ((root (markblog--root-or-error))
         (abs (expand-file-name file))
         (out (markblog--call-ok root (list "assets" "add" abs "--json")))
         (asset (markblog--parse-asset out))
         (md (or (cdr (assq 'markdown asset)) (user-error "assets add 未返回 markdown 引用"))))
    (insert md)
    (message "已插入资源引用: %s" (cdr (assq 'id asset)))
    md))

(defun markblog-validate-buffer ()
  "Validate the current post buffer using `markblog validate`."
  (interactive)
  (let ((file (or buffer-file-name (user-error "当前 buffer 未关联文件")))
        (root (markblog--root-or-error)))
    (let ((out (markblog--call root (list "validate" file "--json"))))
      (if (zerop (car out))
          (message "校验通过: %s" (file-name-nondirectory file))
        (message "校验失败: %s" (string-trim (cdr out)))
        (user-error "markblog validate 失败")))))

(defun markblog-doctor ()
  "Show `markblog doctor` diagnostics."
  (interactive)
  (let ((root (markblog--root-or-error)))
    (markblog--run-sync-and-show root '("doctor") "*markblog-doctor*")))

(defun markblog--menu-completing ()
  (let* ((choices '(("new" . markblog-new)
                    ("list" . markblog-list)
                    ("build" . markblog-build)
                    ("verify" . markblog-verify)
                    ("preview start" . markblog-preview-start)
                    ("preview stop" . markblog-preview-stop)
                    ("publish" . markblog-publish)
                    ("config get" . markblog-config-get)
                    ("config set" . markblog-config-set)
                    ("assets add" . markblog-assets-add)
                    ("validate buffer" . markblog-validate-buffer)
                    ("doctor" . markblog-doctor)))
         (pick (completing-read "markblog: " (mapcar #'car choices) nil t)))
    (call-interactively (cdr (assoc pick choices)))))

(if (require 'transient nil t)
    (transient-define-prefix markblog-menu ()
      "markblog command menu."
      [["内容"
        ("n" "新建文章" markblog-new)
        ("l" "文章列表" markblog-list)
        ("s" "查看文章" markblog-show)
        ("e" "编辑文章" markblog-edit)]
       ["构建与预览"
        ("b" "构建 build" markblog-build)
        ("v" "校验 verify" markblog-verify)
        ("p" "启动预览 serve" markblog-preview-start)
        ("P" "停止预览" markblog-preview-stop)]
       ["配置与发布"
        ("c" "读取配置" markblog-config-get)
        ("C" "修改配置" markblog-config-set)
        ("u" "发布 publish" markblog-publish)
        ("i" "插入图片资源" markblog-assets-add)
        ("t" "校验当前 buffer" markblog-validate-buffer)
        ("d" "诊断 doctor" markblog-doctor)]])
  (defun markblog-menu () (interactive) (markblog--menu-completing)))

;;;; Mode keymap

(define-key markblog-mode-map (kbd "C-c C-b") #'markblog-build)
(define-key markblog-mode-map (kbd "C-c C-v") #'markblog-verify)
(define-key markblog-mode-map (kbd "C-c C-p") #'markblog-preview-start)
(define-key markblog-mode-map (kbd "C-c C-k") #'markblog-preview-stop)
(define-key markblog-mode-map (kbd "C-c C-u") #'markblog-publish)
(define-key markblog-mode-map (kbd "C-c C-m") #'markblog-menu)
(define-key markblog-mode-map (kbd "C-c C-i") #'markblog-assets-add)
(define-key markblog-mode-map (kbd "C-c C-t") #'markblog-validate-buffer)

(provide 'markblog)
;;; markblog.el ends here
