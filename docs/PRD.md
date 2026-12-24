# NEX HOME SERVER: MASTER PRD LITE

Tagline: Your Android, Your Private Server.
Project: Upgrade existing NEX CORE
Platform: Android ARM64, Non-root
Development: 12 Phases

Dokumen ini adalah sumber acuan utama pengembangan. Kalau ada dokumen lain yang berbeda, PRD ini yang berlaku.

## 1. Main Objective

Upgrade the existing NEX CORE into NEX HOME SERVER, a professional Android-based home server management platform.

This is an existing application upgrade, NOT a new application.

Preserve all existing source code, features, architecture, database, APIs, and working functionality.

## 2. Core Rules

- Never rebuild from scratch.
- Never replace the existing technology stack without approval.
- Never delete existing features or user data.
- Use safe additive database migrations.
- No fake data or mock functionality.
- All buttons must perform real operations.
- Test every implemented feature.
- No automatic deployment.
- Implement one phase at a time.
- Wait for user approval before moving to the next phase.

## 3. Technology

Preserve the actual existing stack after source inspection.

Expected components to verify:

- Kotlin + Jetpack Compose
- Rust + JNI
- Tokio + Axum
- SQLite
- HTTP API + WebSocket
- Android Foreground Service

Do not assume components exist without checking the repository.

## 4. Development Modules

1. Dashboard: CPU, RAM, storage, temperature, battery, uptime, network and service monitoring.
2. Storage: File Manager, NAS, upload, download, sharing and storage analytics.
3. Photo: Photo gallery, automatic backup, duplicate detection and restore.
4. Media: Video, music, metadata and LAN streaming.
5. Network: LAN discovery, hostname, network monitoring and secure access.
6. Device Hub: Multiple NEX devices and remote management.
7. App Center: Install, configure, start, stop, restart, update and uninstall services.
8. Automation: Scheduler, triggers, webhooks and automated backups.
9. Security: Authentication, permissions, sessions, TLS and audit logs.
10. Recovery: Database, configuration and file backup and restore.
11. Hosting: Multiple websites, static hosting, domains, reverse proxy and Git deployment.
12. Intelligence: Optional AI for server health, logs, errors and recommendations.

## 5. Official UI Standard

NEX FUTURISTIC CONTROL ROOM

- Futuristic dark interface.
- Black and graphite background.
- Electric green and cyan accents.
- Red error and amber warning states.
- Control-room layout.
- Multiple monitoring panels.
- Real-time charts.
- Smooth animations.
- Responsive phone and tablet layouts.
- Professional typography and icons.

Navigation:
Overview, System, Storage, Applications, Network, Media, Hosting, Automation, Security, Recovery, Intelligence, Settings.

Preserve existing NEX CORE UI functionality while upgrading its design.

## 6. Development Phases

| Phase | Scope |
|---|---|
| 1 | Existing Core Audit & Stabilization |
| 2 | Dashboard & Adaptive Core |
| 3 | Advanced NAS & Storage |
| 4 | Photo Backup & Recovery |
| 5 | Network & Device Hub |
| 6 | Media Server |
| 7 | App Center & Service Runtime |
| 8 | Home Automation |
| 9 | Security Center |
| 10 | Advanced Hosting |
| 11 | Local AI Intelligence |
| 12 | Production Release |

## 7. Technical Requirements

- Preserve existing database and API compatibility.
- Use additive database migrations.
- Use real system metrics.
- Use real backend operations.
- Secure all protected endpoints.
- Default to localhost access.
- Enable LAN access only with user permission.
- Respect Android non-root and background restrictions.
- Protect existing user data.
- Handle errors and service interruptions safely.

## 8. Mandatory Workflow

1. Inspect the existing source.
2. Produce an architecture and feature inventory.
3. Identify missing and broken functionality.
4. Prepare a file-level implementation plan.
5. Wait for approval.
6. Implement the approved phase.
7. Run tests and regression checks.
8. Report changed files, functionality and test results.
9. Wait for approval before continuing.

## 9. Definition of Done

A phase is complete only when:

- Backend works.
- UI works.
- Database integration works.
- Existing functionality remains intact.
- Error handling works.
- Tests pass.
- Limitations are documented.

## 10. Final Objective

Deliver NEX HOME SERVER as a professional, functional Android Home Server Management Platform.

Upgrade the existing NEX CORE. Do not replace it.

TOTAL: 12 PHASES.

DEVELOPMENT STATUS: PHASE 1–4 REPORTED AS COMPLETED; VERIFY AGAINST PROJECT SOURCE.
