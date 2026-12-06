# Recall

<!-- impeccable:product-schema 1 -->

## Users
Developers who want to install Recall from a source checkout and share project notes between AI tools.

## Platform
web

## Stack
The TR/EN landing page is a React + Vite app (`site-react/`) prerendered to static HTML. The memory engine is a separate Python CLI that uses SQLite FTS5.

## Purpose
Retrieve relevant sentences from local notes, rather than sending whole documents to a model. Explain what is stored locally and what the chosen AI tool receives. Keep development local; do not imply the repository is public.
