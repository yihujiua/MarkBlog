;;; markblog-test.el --- ERT tests for markblog.el  -*- lexical-binding: t; -*-

(require 'ert)
(require 'markblog)

(defun markblog-test--temp-dir ()
  (let ((dir (make-temp-file "markblog-emacs-test-" t)))
    dir))

(defun markblog-test--write (path content &optional executable)
  (make-directory (file-name-directory path) t)
  (with-temp-file path (insert content))
  (when executable (set-file-modes path #o755))
  path)

(ert-deftest markblog-test-frontmatter-bounds ()
  (with-temp-buffer
    (insert "+++\ntitle = \"Hi\"\ndraft = true\n+++\n\n# Body\n")
    (let ((b (markblog--frontmatter-bounds)))
      (should b)
      (should (equal (buffer-substring-no-properties (car b) (min (+ (car b) 3) (cdr b))) "+++"))))
  (with-temp-buffer
    (insert "# Just markdown\n")
    (should-not (markblog--frontmatter-bounds))))

(ert-deftest markblog-test-parse-post-list ()
  (let* ((text "{\"posts\":[{\"id\":\"hello\",\"title\":\"Hello\",\"date\":\"2026-01-01\",\"description\":\"d\",\"tags\":[\"a\"],\"draft\":true},{\"id\":\"pub\",\"title\":\"Pub\",\"date\":\"2026-01-02\",\"description\":\"\",\"tags\":[],\"draft\":false}]}")
         (posts (markblog--parse-post-list text)))
    (should (= (length posts) 2))
    (should (equal (cdr (assq 'id (car posts))) "hello"))
    (should (eq (cdr (assq 'draft (car posts))) t))
    (should (eq (cdr (assq 'draft (cadr posts))) nil))
    (should (equal (cdr (assq 'title (cadr posts))) "Pub"))))

(ert-deftest markblog-test-config-fields-and-targets ()
  (let* ((fields (markblog--parse-config-fields
                  "{\"fields\":[{\"key\":\"title\",\"value\":\"My Blog\",\"source\":\"blog.toml\"},{\"key\":\"theme\",\"value\":\"default\",\"source\":\"default\"}]}")))
    (should (= (length fields) 2))
    (should (equal (cdr (assq 'key (car fields))) "title"))
    (should (equal (cdr (assq 'source (car fields))) "blog.toml"))))

(ert-deftest markblog-test-project-root ()
  (let* ((root (markblog-test--temp-dir))
         (sub (expand-file-name "a/b" root)))
    (markblog-test--write (expand-file-name "blog.toml" root) "title = \"X\"\n")
    (make-directory sub t)
    (should (equal (file-name-as-directory (expand-file-name root))
                   (markblog-project-root sub)))
    (delete-directory root t)))

(ert-deftest markblog-test-command-invocation-and-env ()
  (let* ((root (markblog-test--temp-dir))
         (fake (expand-file-name "fake.sh" root))
         (orig markblog-command))
    (markblog-test--write fake "#!/bin/sh\nprintf 'ARGS=%s\\n' \"$*\"\nprintf 'WS=%s\\n' \"$MARKBLOG_WORKSPACE\"\n" t)
    (unwind-protect
        (let ((markblog-command (list "sh" fake)))
          (let ((res (markblog--call root '("build" "--json"))))
            (should (= (car res) 0))
            (should (string-match-p "ARGS=build --json" (cdr res)))
            (should (string-match-p (concat "WS=" (regexp-quote (directory-file-name root)))
                                    (cdr res)))))
      (setq markblog-command orig)
      (delete-directory root t))))

(ert-deftest markblog-test-nonzero-exit-is-reported ()
  (let* ((root (markblog-test--temp-dir))
         (fake (expand-file-name "fail.sh" root))
         (orig markblog-command))
    (markblog-test--write fake "#!/bin/sh\necho bad >&2\nexit 3\n" t)
    (unwind-protect
        (let ((markblog-command (list "sh" fake)))
          (let ((res (markblog--call root '("publish"))))
            (should (= (car res) 3))
            (should (string-match-p "bad" (cdr res)))))
      (setq markblog-command orig)
      (delete-directory root t))))

(ert-deftest markblog-test-publish-args-and-dry-run-flow ()
  (let* ((root (markblog-test--temp-dir))
         (fake (expand-file-name "fake.sh" root))
         (log (expand-file-name "calls.log" root))
         (orig markblog-command))
    (markblog-test--write (expand-file-name "blog.toml" root) "title = \"X\"\n")
    (markblog-test--write
     fake
     (concat "#!/bin/sh\n"
             (format "printf '%%s\\n' \"$*\" >> %s\n" (shell-quote-argument log))
             "case \"$1\" in\n"
             "  doctor) printf '{\"targets\":[{\"name\":\"dist\"},{\"name\":\"remote-x\"}]}\\n' ;;\n"
             "  publish) printf '{\"dry_run\":true,\"target\":\"dist\",\"added\":1}\\n' ;;\n"
             "esac\n")
     t)
    (unwind-protect
        (let ((markblog-command (list "sh" fake)))
          (should (equal (markblog--target-names root) '("dist" "remote-x")))
          (let ((fields (markblog--parse-config-fields "{\"fields\":[{\"key\":\"title\",\"value\":\"X\"}]}")))
            (should (equal (cdr (assq 'key (car fields))) "title")))
          (let ((out (markblog--call-ok root '("publish" "--target" "dist" "--dry-run" "--json"))))
            (should (string-match-p "\"dry_run\":true" out)))
          (should (string-match-p "publish --target dist --dry-run --json"
                                  (with-temp-buffer
                                    (insert-file-contents log)
                                    (buffer-string)))))
      (setq markblog-command orig)
      (delete-directory root t))))

(ert-deftest markblog-test-assets-add-inserts-reference ()
  (let* ((root (markblog-test--temp-dir))
         (fake (expand-file-name "fake.sh" root))
         (orig markblog-command))
    (markblog-test--write (expand-file-name "blog.toml" root) "title = \"X\"\n")
    (markblog-test--write
     fake
     "#!/bin/sh\nprintf '{\"id\":\"pic.png\",\"file\":\"static/uploads/pic.png\",\"size\":3,\"markdown\":\"![pic](/static/uploads/pic.png)\"}\\n'\n"
     t)
    (unwind-protect
        (let ((markblog-command (list "sh" fake))
              (default-directory root))
          (with-temp-buffer
            (insert "# 标题\n\n")
            (markblog-assets-add "pic.png")
            (should (string-match-p "!\\[pic\\](/static/uploads/pic.png)" (buffer-string)))))
      (setq markblog-command orig)
      (delete-directory root t))))

(require 'markblog)
;;; markblog-test.el ends here
