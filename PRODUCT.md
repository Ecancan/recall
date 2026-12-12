# Recall

<!-- impeccable:product-schema 1 -->

## Users
Developers who install the Recall binary (release installer or source build) and share project notes between AI tools.

## Platform
web

## Stack
The memory engine is a single Rust binary (CLI + MCP server + embedded web dashboard) using bundled SQLite with FTS5. The web UI in web/ is built with Vite and embedded at compile time.

## Purpose
Retrieve relevant sentences from local notes, rather than sending whole documents to a model. Explain what is stored locally and what the chosen AI tool receives. Keep development local; do not imply the repository is public.
