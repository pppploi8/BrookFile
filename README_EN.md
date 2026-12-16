# BrookFile

[中文](./README.md) | English | [Website](https://brookfile.pppploi8.top/)

**A personal cloud drive that turns your AI client into an app developer.**

BrookFile is built on file management, sharing, recycle bin, encrypted backup and WebDAV. Its main feature is **AI Apps**: an external AI client connects, then reads and writes files in authorized directories, submits apps, previews them, reads logs and keeps iterating.

Here, AI app development is not about generating a page of code; it is about delivering an app that runs, updates and backs up.

## Why AI apps

- **AI can actually ship an app**: from reading material and writing data to submitting a page, debugging it and shipping an update, the whole loop happens inside the drive.
- **An app is a package you can take with you**: it is independent from the host code, can be exported, backed up, restored or disabled.
- **An app is more than a static page**: it can have its own page, background jobs, schedules, notifications, real-time channels, and even expose a local service through a tunnel.
- **Your data stays yours**: app data is ordinary files in your drive, covered by the existing backup, sharing and permission model.
- **Humans keep the publish button**: new apps and updates require administrator approval; AI cannot replace the live version on its own.

## What AI app development feels like

1. **Install the Skill**: hand the install instructions or offline package to the AI client from the AI Integration Guide.
2. **Authorize the connection**: the AI client opens the approval page and confirms its name, validity period and accessible directories.
3. **Submit the app**: the AI uploads the app package and creates a dev session.
4. **Debug the app**: the AI binds the data directories the app needs, starts a preview, reads logs and iterates.
5. **Publish and update**: an administrator confirms publication or accepts the update in Light App Management.

No backend edits, routes, tables or per-app services are required.

## What an app can do

- **Its own page**: an app has an entry page, embedded in the host or full-screen when needed.
- **Background work**: scripts can keep processing after the page is closed.
- **Scheduled jobs**: run sync, checks and reminders at configured times.
- **Notifications and push**: write in-app notifications or push state to open pages.
- **Real-time channels**: synchronize data between pages or clients.
- **Tunnel access**: connect a local HTTP, WebSocket or TCP service to the host.
- **Consistent look**: apps share the host UI components, light/dark themes and Chinese/English strings.

## Permissions and security

- **Three directory levels**: read-only, read-write and full-delete, granted per directory; missing directories are not auto-approved.
- **Bindings stay inside the user root**: any out-of-root access is rejected.
- **Separate memory directory**: long-term AI memory is managed independently from business directories.
- **Apps are isolated from the host**: an app can only use host-exposed capabilities and cannot access the database or operating system directly.
- **Large files stay out of app memory**: uploads and downloads use streaming paths; file bytes never enter app scripts.
- **Updates require approval**: update packages wait for confirmation before replacing the live version.

## Built-in apps

Notes, Passwords, Ebooks, Schedule and Downloads are not hard-coded backend modules. They ship as five built-in AI apps:

| App | Features |
| --- | --- |
| Notes | Markdown editing, tree, attachments, end-to-end encryption, full-text search, collaboration |
| Passwords | Multiple vaults, end-to-end encryption, import/export |
| Ebooks | TXT / EPUB / PDF reading, shelf, bookmarks and reading notes |
| Schedule | Monthly calendar, agenda list, repeating events, reminders |
| Downloads | HTTP, FTP, BitTorrent, magnet links and torrent files |

They also show that the platform can carry real daily-use apps, not just demos.

## File foundation

- Upload, download, browse, rename, move, copy, search and compressed download
- Multi-user isolation with account management
- Password- and expiry-protected share links
- Recycle bin restore and permanent delete
- Encrypted cloud backup and restore
- Standard WebDAV for common clients

## Quick start

1. Download the release package for your platform from [Releases](../../releases) (Linux `.tar.gz`, Windows `.zip`).
2. Extract it into a writable working directory and run the `brookfile_*` binary.
3. Open `http://<IP>:3000` and complete system initialization.

The release root contains the binary, `builtin-apps.json`, and `builtin-apps/`. Each built-in app is an uncompressed `.tar`, read on demand without startup extraction. If storage is tight, delete `builtin-apps/`; the base server still runs. For upgrades, replace the whole `builtin-apps/` directory—unlisted leftovers are ignored.

HTTPS is recommended in production, especially for end-to-end encrypted Notes and Passwords.
