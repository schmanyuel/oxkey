# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri 2 with a Preact + Vite + TypeScript webview (user decision, 2026-10-31). Plain CSS files only: the CSP is `style-src 'self'`, so no inline styles.

## Users

Inferred, not interviewed: one person (the owner) who keeps personal and family logins in a KeePass (KDBX) database and wants the same app they use on the Mac on their Windows machine. Opens the app many times a day for a few seconds: find an entry, copy a password or a one-time code, sometimes add or fix an entry.

## Product Purpose

Oxkey is a native KDBX password manager. The macOS app exists; the Windows (later Linux) desktop app gives the same daily workflow on Windows: unlock a database, browse, search, edit, save. Success is that unlocking and finding a login is faster than opening a browser tab.

## Positioning

A KeePass-compatible manager whose format, crypto and edit logic live in one GPL-3.0-licensed Rust core shared by every client, with no account, no server and no network access except an explicit icon download.

## Operating Context

Windows desktop, keyboard and mouse, often a short visit between other windows. The vault is a file on disk that other apps (sync clients, virus scanners) may touch. Auto-save runs after every edit. The master password is asked on every unlock (no biometrics in the first version).

## Capabilities and Constraints

Commands available now: unlock, lock, tree, search, entry detail, save entry, delete entry, restore, empty recycle bin, create/rename/delete group, save, dirty state. Events: `saved`, `save-failed`. Not yet available to the UI: TOTP, password generator, attachments, history, import, audit, copy-to-clipboard from Rust. Terms follow KeePass: database, group, entry, recycle bin. The passkey private key never reaches the webview. Secrets stay in memory only and the UI clears its state when the database locks.

## Brand Commitments

Name: Oxkey. The macOS app (SwiftUI, apps/macos) is the family reference for behavior and wording; no logo exists yet (the app icon is a blue placeholder). Clean-room rule: no code or assets from other password managers.

## Evidence on Hand

Fixture databases in `core/tests/fixtures/`. No user research, no screenshots of the Windows app. Do not invent customers, testimonials or metrics.

## Product Principles

1. The tool disappears into the task: find, copy, done.
2. Keyboard first; every mouse action has a key.
3. Secrets are shown only on request and hidden again by default.
4. A save problem is never silent: the user always knows whether the file on disk has their last edit.
5. Behaves like a Windows app, not like a web page in a frame.

## Accessibility & Inclusion

Inferred: WCAG 2.2 AA contrast, full keyboard operation, visible focus, screen-reader names for every control, respects `prefers-color-scheme` and `prefers-reduced-motion`.
