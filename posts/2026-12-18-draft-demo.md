+++
title = "一篇还没写完的草稿（演示用）"
date = "2026-12-18"
description = "draft = true 的文章不会出现在正式构建里，但 serve 预览时可见。"
tags = ["随笔"]
draft = true
+++

# 草稿

`draft = true` 的文章会被 `markblog build` 跳过，但 `markblog serve` 会把它显示出来——因为预览的目的就是看还没定稿的东西。

发布时把这一行删掉，或者改成 `draft = false` 即可。
