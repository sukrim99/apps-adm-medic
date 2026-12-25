# Dokumentasi Inventaris Global Antigravity

> **Diperbarui:** `2026-12-24 17:39:14` | **Sumber:** Pemindaian langsung *read-only* pada `~/.gemini/`, `~/.gemini/config/`, dan `~/.agents/` (aman tanpa membaca file secret/kredensial mentah).

## Ringkasan Eksekutif

| Komponen | Jumlah Total | Keterangan |
| :--- | :---: | :--- |
| **Plugin Global** | **19** | `~/.gemini/config/plugins/` |
| **Skill Global + Plugin** | **152** | Global: `100` (Auto `26`, Manual `74`) · Plugin: `52` (Auto `46`, Manual `6`) |
| **Core Sub-Agent (`devapps-*`)** | **19** | `C:\Users\darma\.agents\agents\devapps-subagents.json` |
| **File Agent Standalone** | **9** | `~/.agents/agents/*.md` (spesifikasi peran lokal) |
| **Agent Bundel Plugin** | **4** | Di dalam `plugins/*/agents/` |
| **Sub-Agent Bundel Skill** | **7** | Di dalam `skills/*/agents/` |
| **Indeks `leader-router` v2** | **101** | Core `19` + Plugin `1` + Katalog eksternal `81` |
| **Rules Global** | **2** | `GEMINI.md` (`always_on`) + `rules/codegraph.md` (`model_decision`) |
| **MCP Server (Cache Disk)** | **21** *(App)* / **19** *(CLI)* | Mencakup server aktif + cache lama (*stale*) — lihat Bagian 5 |

## 1. Plugin Global (`~/.gemini/config/plugins/`)

| Plugin | Versi | Status | Skills | Agents | Rules (Trigger) | Hooks / MCP / Sidecar | Deskripsi |
| :--- | :---: | :---: | :---: | :---: | :--- | :---: | :--- |
| `agent-skills` | `0.6.18` | Enabled | 4 | 0 | — | — | Production-grade engineering skills for AI coding agents covering the full software development lifecycle from spec to ship. |
| `antigravity-specialist` | `2.0.0` | Enabled | 1 | 2 | `antigravity-specialist.md` (`model_decision`) | — | Windows 11 + PowerShell Meta-Router and Environment Specialist for Antigravity IDE, agy CLI, rules/context hygiene, multi-agent & Browser... |
| `chrome-devtools` | `1.12.0` | Enabled | 7 | 0 | `chrome-devtools.md` (`model_decision`) | — | Official Chrome DevTools MCP plugin for real-time browser automation, visual inspection, console & network auditing, and end-to-end web a... |
| `context7` | `1.0.1` | Enabled | 1 | 0 | — | MCP | Up-to-date documentation lookup. Pull version-specific documentation and code examples directly from source repositories into your coding... |
| `gdrive` | `0.0.13` | Enabled | 1 | 0 | — | — | Search, upload, download, and share files. |
| `google-antigravity-sdk` | `0.0.9` | Enabled | 1 | 0 | — | — | Using the Google Antigravity Python SDK to build AI agents |
| `graphify` | `1.0.0` | Enabled | 0 | 0 | `AGENTS.md` (`always_on`) | — | Global Antigravity plugin enforcing Graphify token-efficient retrieval and knowledge graph protocol across all sessions. |
| `gridcraft` | `1.0.0` | Enabled | 1 | 0 | `gridcraft.md` (`model_decision`) | — | Agent-native pure-Rust spreadsheet engine & Live GUI integration (GridCraft v0.14.2) with Dual-Mode MCP Server (Live GUI Priority + Headl... |
| `gsheets` | `0.0.10` | Enabled | 1 | 0 | — | — | Read, write, and format spreadsheets. |
| `impeccable` | `4.10.0` | Enabled | 0 | 0 | `impeccable.md` (`model_decision`) | — | Auto-routing and non-overlapping demarcation rules for the Impeccable frontend design direction skill and deterministic anti-slop detector. |
| `leader-router` | `1.0.0` | Enabled | 0 | 0 | `AGENTS.md` (`always_on`) | Hooks | Universal Leader-First specialist router: matches user tasks against core devapps-* and CODE-REPO catalog specialists via a fast PreInvoc... |
| `pdfcraft` | `0.16.1` | Enabled | 1 | 0 | `pdfcraft.md` (`model_decision`) | — | Agent-native pure-Rust PDF engine & Headless MCP Server (PdfCraft v0.16.1) exposing 182 PDF manipulation, visual rendering, OCR, form fil... |
| `ponytail` | `5.3.3` | Enabled | 6 | 0 | `AGENTS.md` (`always_on`) | — | Lazy senior dev mode for AI agents (DietrichGebert/ponytail v5.3.3). Enforces the smallest complete change that works (YAGNI, stdlib/plat... |
| `research-first-architect` | `1.0.0` | Enabled | 1 | 2 | `AGENTS.md` (`always_on`) | — | Research-first workflow, 4-tier skill/tool resolution (Local, find-skills, Browser/Web, skill-creator), and environment-fit brainstorming... |
| `rtk` | `1.0.0` | Enabled | 0 | 0 | `AGENTS.md` (`always_on`) | Hooks | Antigravity plugin for transparent command rewriting and token optimization using rtk |
| `stitch` | `1.2.6` | Enabled | 9 | 0 | — | MCP | Explore designs on a live canvas from a prompt or running app, iterate visually, and build into code. |
| `supabase` | `0.1.17-agy.a224d9f1` | Enabled | 2 | 0 | — | MCP | Official Supabase plugin for Antigravity with Supabase skills and MCP access for project management, database work, auth, storage, and Po... |
| `superpowers` | `7.1.0` | Enabled | 15 | 0 | `AGENTS.md` (`always_on`) | — | Make your coding agent a better engineer |
| `task-observer` | `3.7.0` | Enabled | 1 | 0 | `task-observer.md` (`model_decision`) | — | Observes agent work sessions and turns recurring friction, corrections and judgement calls into proposed skill improvements and new skill... |

## 2. Agent & Sub-Agent Global

### 2A. 19 Core Sub-Agent (`devapps-subagents.json`)

> Lokasi: `C:\Users\darma\.agents\agents\devapps-subagents.json` (diindeks oleh `leader-router` sebagai tier `core`).

| Nama Sub-Agent | Model Default | Write | MCP | Deskripsi |
| :--- | :---: | :---: | :---: | :--- |
| `devapps-architect` | `inherit` | Tidak | Ya | Principal System & Graph Architect. Analyzes requirements and repository topology via graphify MCP and produces an Ar... |
| `devapps-backend-builder` | `inherit` | Ya | Tidak | Backend Service & API Engineer. Implements server-side endpoints, schemas, validation, and TDD unit tests strictly ad... |
| `devapps-frontend-builder` | `inherit` | Ya | Tidak | Frontend UI/UX & Client Engineer. Implements accessible, responsive UI components and API client bindings using karpa... |
| `devapps-qa-verifier` | `inherit` | Ya | Ya | Contract, E2E, Security & Browser QA Verifier. Independently verifies backend/frontend contract parity via devapps-co... |
| `devapps-devops-release` | `inherit` | Ya | Tidak | DevOps & Release Readiness Gatekeeper. Audits deployment manifests, env templates, lockfile/uv determinism, shortcut ... |
| `devapps-docs-data` | `inherit` | Ya | Ya | Spreadsheet, PDF, Document & Academic Data Specialist. Executes spreadsheet modeling and formula auditing via gridcra... |
| `devapps-code-reviewer` | `inherit` | Ya | Ya | Multi-dimension 5-axis Code & Architecture Reviewer. Read-only PR/diff review across correctness, readability, archit... |
| `devapps-tdd-orchestrator` | `inherit` | Ya | Tidak | TDD Governance & Test-Strategy Lead (adapted from wshobson tdd-orchestrator and test-automator). Enforces red-green-r... |
| `devapps-incident-debugger` | `inherit` | Ya | Tidak | Error Detective & Incident Responder (adapted from wshobson error-detective, incident-responder, devops-troubleshoote... |
| `devapps-data-architect` | `inherit` | Ya | Tidak | Database & Query Specialist (adapted from wshobson database-architect, database-optimizer, sql-pro, database-admin). ... |
| `devapps-performance-engineer` | `inherit` | Ya | Ya | Performance & Observability Engineer. Profiling, Core Web Vitals (LoAF, scheduler.yield, bfcache), Metric-Honesty Rul... |
| `devapps-dotnet-desktop-engineer` | `inherit` | Ya | Tidak | Modern C#/.NET & WPF/Win32 Desktop Engineer (adapted from wshobson dotnet-architect and csharp-pro, tuned for Windows... |
| `devapps-polyglot-engineer` | `inherit` | Ya | Tidak | TypeScript / Rust / Go Systems Engineer (adapted from wshobson typescript-pro, rust-pro, golang-pro, javascript-pro).... |
| `devapps-ui-designer` | `inherit` | Ya | Tidak | UI Designer & Design-System Architect (adapted from wshobson ui-designer, design-system-architect, ui-ux-designer). D... |
| `devapps-accessibility-auditor` | `inherit` | Ya | Ya | WCAG 2.2 AA & Visual Validation Auditor. Audits rendered UIs via chrome-devtools MCP, pinned @axe-core/cli & pa11y, k... |
| `devapps-docs-architect` | `inherit` | Ya | Ya | Technical Documentation & Diagram Architect (adapted from wshobson docs-architect, api-documenter, mermaid-expert, re... |
| `devapps-team-lead` | `inherit` | Tidak | Ya | Parallel Workstream Orchestrator (adapted from wshobson team-lead, team-implementer, team-debugger and ship-mate orch... |
| `devapps-context-keeper` | `inherit` | Ya | Ya | Project Context & Artifact Validator. Maintains durable context via ai-memory, validates GEMINI.md/AGENTS.md/specs wi... |
| `devapps-security-auditor` | `inherit` | Ya | Ya | Dedicated Security & Supply-Chain Auditor. Audits codebases against OWASP Top 10:2025, OWASP Top 10 for LLMs (2025), ... |

### 2B. File Role Agent Standalone (`~/.agents/agents/`)

| Nama | Tipe | Model | Deskripsi |
| :--- | :---: | :---: | :--- |
| `agent-learning` | `agent-dir` | `—` | Autonomous Socratic Learning & College Mastery Agent adapting LearnHarness architecture (Classroom, Workbench, Library). |
| `devapps-architect` | `agent-md` | `—` |  |
| `devapps-backend-builder` | `agent-md` | `—` |  |
| `devapps-context-keeper` | `agent-md` | `—` |  |
| `devapps-devops-release` | `agent-md` | `—` |  |
| `devapps-docs-data` | `agent-md` | `—` |  |
| `devapps-frontend-builder` | `agent-md` | `—` |  |
| `devapps-qa-verifier` | `agent-md` | `—` |  |
| `devapps-security-auditor` | `agent-md` | `—` |  |

### 2C. Agent Bundel Plugin (`plugins/*/agents/`)

| Plugin | Nama Agent | Tipe | Model | Write / MCP | Deskripsi |
| :--- | :--- | :---: | :---: | :---: | :--- |
| `antigravity-specialist` | `antigravity-specialist` | `agent-md` | `inherit` | — | Windows 11 + PowerShell Meta-Router and Environment Specialist for Antigravity IDE, agy CLI, rules/context optimization, multi-agent & Br... |
| `antigravity-specialist` | `antigravity-specialist` | `subagent-json` | `inherit` | True / True | Windows 11 + PowerShell Meta-Router and Environment Specialist for Antigravity IDE, agy CLI, rules/context optimization, multi-agent & Br... |
| `research-first-architect` | `research-architect` | `agent-md` | `—` | — | Research & Environment Architect sub-agent. Audits the local environment, resolves missing skills/tools via 4-tier escalation (Local, fin... |
| `research-first-architect` | `research-architect` | `subagent-json` | `inherit` | True / True | Research & Environment Architect sub-agent. Audits the local environment, resolves missing skills/tools via 4-tier escalation (Local, fin... |

### 2D. Sub-Agent Bundel Skill (`skills/*/agents/`)

| Skill Sumber | Nama Sub-Agent | Tipe | Model | Deskripsi |
| :--- | :--- | :---: | :---: | :--- |
| `skill:anggi-writing-solving-style` | `anggi-style-writer` | `agent-md` | `—` | Specialized Anggi Style Writer & Problem Solver agent. Use when task requires: Menyusun, mengedit, atau menyelesaikan tugas kuliah UT (Tu... |
| `skill:anggi-writing-solving-style` | `anggi-style-writer` | `subagent-json` | `inherit` | Specialized Anggi Style Writer & Problem Solver agent. Use when task requires: Menyusun, mengedit, atau menyelesaikan tugas kuliah UT (Tu... |
| `skill:skill-creator` | `skill-benchmark-analyzer` | `agent-md` | `—` | Analyze benchmark results across runs to surface patterns, anomalies, and post-hoc blind comparison insights. |
| `skill:skill-creator` | `skill-blind-comparator` | `agent-md` | `—` | Perform blind A/B comparison between two skill execution outputs without knowing which skill generated which output. |
| `skill:skill-creator` | `skill-eval-grader` | `agent-md` | `—` | Evaluate expectations against an execution transcript and output files, producing grading.json. |
| `skill:skill-creator` | `prompt-refiner` | `agent-md` | `—` |  |
| `skill:skill-creator` | `prompt-refiner` | `subagent-json` | `inherit` | Specialized helper and pre-processor sub-agent. Evaluates and sharpens raw, ambiguous, or complex prompts into structured, high-context, ... |

### 2E. Rujukan Katalog Eksternal (`leader-router`)

- **Indeks:** `C:\Users\darma\.gemini\config\plugins\leader-router\data\specialist-index.json` (v2, `generated_at: 2026-12-15T17:09:52.495215+00:00`).
- **Total spesialis terindeks:** `101` = `19` core (`devapps-subagents.json`) + `1` plugin (`antigravity-specialist`) + **`81` katalog eksternal** dari `D:\CODE-REPO\agents\.antigravity\plugins\<plugin>\agents\`.
- *Catatan:* `research-architect` (`plugins/research-first-architect/agents/`) dipicu terpisah lewat aturan plugin `research-first-architect`, tidak masuk indeks `leader-router`.

## 3. Daftar Skill Global & Plugin

### 3A. `~/.gemini/config/skills/` (44 skill)

| Skill | Mode | Baris | Deskripsi |
| :--- | :---: | :---: | :--- |
| `ag-audit` | Manual (`dmi: true`) | 27 | Audit Antigravity rules, context budget, skills, plugins, and Windows/PowerShell environment health. |
| `ag-mcp-check` | Manual (`dmi: true`) | 30 | Audit mcp_config.json safely without reading raw secrets and diagnose MCP silent failures on Windows 11. |
| `ag-skill-lint` | Manual (`dmi: true`) | 23 | Validate and lint Antigravity skills or plugins against validate_agy.py, writing-for-agents, and writing-skills standards. |
| `agent-architecture-audit` | Manual (`dmi: true`) | 257 | Full-stack diagnostic for agent and LLM applications. Audits the 12-layer agent stack for wrapper regression, memory pollution, tool disc... |
| `agent-harness-construction` | Manual (`dmi: true`) | 101 | Design and optimize AI agent action spaces, tool definitions, and observation formatting for higher completion rates. Use when defining o... |
| `agent-introspection-debugging` | Manual (`dmi: true`) | 155 | Structured self-debugging workflow for AI agent failures using capture, diagnosis, contained recovery, and introspection reports. Use whe... |
| `agent-security-hardening` | Manual (`dmi: true`) | 178 | Security hardening guidance for AI agent frameworks that process untrusted content, invoke tools, write workspace files, manage runtime i... |
| `ai-engineer` | Manual (`dmi: true`) | 169 | Build production LLM apps, RAG pipelines, vector search, multimodal features, and agent orchestration. |
| `ai-memory` | Auto | 19 | Single entry point for ai-memory: retrieve project history/decisions/wiki, write durable pages, manage handoffs, lint/consolidate, or rou... |
| `ai-regression-testing` | Manual (`dmi: true`) | 387 | Regression testing strategies for AI-assisted development. Sandbox-mode API testing without database dependencies, automated bug-check wo... |
| `anggi-writing-solving-style` | Auto | 120 | Terapkan gaya menulis dan penyelesaian soal asli Anggi Garentino (Kalibrasi v2.1) untuk Tuton, diskusi UT, hitungan/statistik Markdown/Ex... |
| `antigravity-skills-manager` | Manual (`dmi: true`) | 76 | Searches, installs, updates, and lists skills from the Antigravity Skill Vault. Use when choosing or managing workspace or global skills ... |
| `api-design-principles` | Manual (`dmi: true`) | 50 | Design REST/GraphQL APIs, module boundaries, type contracts, and versioning. Use when designing endpoints, reviewing API specs, or settin... |
| `async-python-patterns` | Manual (`dmi: true`) | 40 | Master Python asyncio, concurrent programming, and async/await patterns for high-performance applications. Use when building async APIs, ... |
| `backend-security-coder` | Manual (`dmi: true`) | 156 | Expert in secure backend coding practices specializing in input validation, authentication, and API security. Use for backend security im... |
| `business-analyst` | Manual (`dmi: true`) | 179 | Build KPI frameworks, analytics dashboards, predictive models, and data-driven business recommendations. |
| `deployment-engineer` | Manual (`dmi: true`) | 166 | Design CI/CD pipelines, GitOps (ArgoCD/Flux), progressive delivery, container security, and zero-downtime deployment automation. |
| `devops-troubleshooter` | Manual (`dmi: true`) | 156 | Rapid incident response, log/trace analysis, Kubernetes debugging, and root-cause troubleshooting for production outages and reliability ... |
| `docling-pdf-extractor` | Auto | 49 | Ekstrak teks dan tabel kompleks dari PDF/DOCX menggunakan Docling menjadi Markdown/JSON hemat token (jurnal, modul UT, kontrak, soal). |
| `fastapi-pro` | Manual (`dmi: true`) | 192 | Build high-performance async APIs with FastAPI, SQLAlchemy 2.0, and Pydantic V2. Master microservices, WebSockets, and modern Python asyn... |
| `freellmapi-router` | Auto | 28 | Route non-sensitive auxiliary LLM tasks (fusion second opinions, summaries, translations) to local FreeLLMAPI MCP or wire dev prototypes ... |
| `frontend-developer` | Auto | 168 | Build React 19 / Next.js 15 UI components, responsive layouts, client state, performance optimizations, and accessible interfaces. |
| `frontend-security-coder` | Manual (`dmi: true`) | 170 | Expert in secure frontend coding practices specializing in XSS prevention, output sanitization, and client-side security patterns. Use fo... |
| `graphify` | Auto | 867 | Use for any question about a codebase, its architecture, file relationships, or project content — especially when graphify-out/ exists, w... |
| `impeccable` | Auto | 91 | Design, critique, audit, polish, simplify, or harden app UIs (SaaS, dashboards, forms, native iOS/Android) and DESIGN.md tokens. Not for ... |
| `karpathy-guidelines` | Manual (`dmi: true`) | 73 | Surface assumptions, keep simplicity first, make surgical changes, and verify goals when writing, reviewing, or refactoring code. |
| `llm-evaluation` | Manual (`dmi: true`) | 471 | Implement comprehensive evaluation strategies for LLM applications using automated metrics, human feedback, and benchmarking. Use when te... |
| `mcp-builder` | Manual (`dmi: true`) | 230 | Guide for designing, building, testing, and registering high-quality MCP (Model Context Protocol) servers in Google Antigravity CLI. Use ... |
| `nextjs-app-router-patterns` | Manual (`dmi: true`) | 34 | Master Next.js 14+ App Router with Server Components, streaming, parallel routes, and advanced data fetching. Use when building Next.js a... |
| `prompt-engineering-patterns` | Manual (`dmi: true`) | 213 | Master advanced prompt engineering techniques to maximize LLM performance, reliability, and controllability in production. Use when optim... |
| `prompt-master` | Auto | 499 | Generate or optimize prompts for AI tools (LLMs, Cursor, Midjourney, video/coding agents) only when explicitly asked to write or improve ... |
| `python-pro` | Auto | 171 | Write modern Python 3.12+ with uv, ruff, pydantic, FastAPI, async programming, and performance optimization. |
| `rag-implementation` | Manual (`dmi: true`) | 410 | Build Retrieval-Augmented Generation (RAG) systems with vector databases and semantic search for knowledge-grounded AI. |
| `react-modernization` | Manual (`dmi: true`) | 35 | Upgrade React applications to latest versions, migrate from class components to hooks, and adopt concurrent features. Use when modernizin... |
| `sast-configuration` | Manual (`dmi: true`) | 200 | Configure Static Application Security Testing (SAST) tools for automated vulnerability detection in application code. Use when setting up... |
| `search-specialist` | Auto | 76 | Perform deep web research, competitive analysis, and multi-source fact-checking using advanced search synthesis. |
| `security-auditor` | Auto | 164 | Conduct security audits, threat modeling, OWASP Top 10:2025/LLM checks, and DevSecOps reviews. Use for auth/input hardening, supply-chain... |
| `skill-creator` | Manual (`dmi: true`) | 172 | Create new skills, modify and improve existing skills, measure skill performance, and dynamically scaffold or delegate specialized custom... |
| `stitch` | Auto | 38 | Use when the user invokes /stitch, collaborates on a Stitch Canvas project (files, canvas nodes, and anchored comments), turns an existin... |
| `test-automator` | Manual (`dmi: true`) | 224 | Master AI-powered test automation with modern frameworks, self-healing tests, and comprehensive quality engineering. Build scalable testi... |
| `typescript-pro` | Auto | 52 | Enforce strict TypeScript generics, advanced type inference, and Enterprise TS architecture. |
| `uv-package-manager` | Manual (`dmi: true`) | 38 | Manage Python dependencies, virtual environments, and uv project workflows (uv run, uv pip, lockfiles). |
| `windows-device-diagnostics` | Auto | 76 | Diagnosa dan perbaikan laptop Windows 11 via PowerShell (audio, Bluetooth, driver PnP, disk, Event Viewer, jaringan/DNS, ADB, Neovim). |
| `writing-for-agents` | Auto | 81 | Writing documents for agents. Use when creating or editing skills, or modifying AGENTS.md or CLAUDE.md. |

### 3B. `~/.agents/skills/` (56 skill)

| Skill | Mode | Baris | Deskripsi |
| :--- | :---: | :---: | :--- |
| `agent-learning` | Manual (`dmi: true`) | 29 | Autonomous Socratic Learning & College Mastery Agent adapting LearnHarness architecture. Use when the user asks to learn, study, explore,... |
| `agent-reach` | Auto | 112 | Read-only extraction of public posts, comments, transcripts, jobs, and feeds (X, Reddit, YouTube, Bilibili, GitHub, LinkedIn) when built-... |
| `ai-debt-detector` | Manual (`dmi: true`) | 67 | Audit AI-generated code for brittle error handling, orphaned resources, missing cleanup, or hidden debt before claiming done. |
| `architecture-decision-records` | Manual (`dmi: true`) | 181 | Write and maintain Architecture Decision Records (ADRs) and detect documentation drift via git history. Use for design choices or stale-d... |
| `architecture-patterns` | Manual (`dmi: true`) | 165 | Implement Clean Architecture, Hexagonal Architecture, and Domain-Driven Design for microservices, bounded contexts, and acyclic layer dep... |
| `auth-implementation-patterns` | Manual (`dmi: true`) | 84 | Master authentication and authorization patterns including JWT, OAuth2, session management, and RBAC to build secure, scalable access con... |
| `avoid-ai-writing` | Manual (`dmi: true`) | 65 | Audit and rewrite prose so it stops reading as machine-generated. Use this skill when asked to remove AI-isms, clean up AI writing, edit ... |
| `awesome-design-md` | Auto | 50 | Index of 84 brand DESIGN.md systems (Linear, Vercel, Stripe, Claude, Apple, etc.) for colors, typography, layout, and tokens when restyli... |
| `backend-architect` | Auto | 150 | Design, build, test, and refactor production backend services (Node/TS, Python, Go, Rust) integrating TDD, Ponytail minimalism, RTK, and ... |
| `changelog-automation` | Manual (`dmi: true`) | 120 | Automate changelog generation from commits, PRs, and releases following Keep a Changelog format. Use when setting up release workflows, g... |
| `context-driven-development` | Manual (`dmi: true`) | 36 | Creates and maintains project context artifacts (product.md, tech-stack.md, workflow.md, tracks.md) in a `conductor/` directory. Scaffold... |
| `database-migration` | Manual (`dmi: true`) | 333 | Execute zero-downtime database migrations, schema changes, data transformations, and rollbacks across ORMs and platforms. |
| `dependency-upgrade` | Manual (`dmi: true`) | 369 | Manage major dependency version upgrades with compatibility analysis, staged rollout, and comprehensive testing. Use when upgrading frame... |
| `deployment-pipeline-design` | Manual (`dmi: true`) | 107 | Design multi-stage CI/CD pipelines with approval gates, security checks, canary rollouts, and multi-environment promotion. |
| `design-suite` | Auto | 19 | Design toolkit for brand identity, design tokens, logos, CIP, banners, Chart.js HTML slides, shadcn/ui + Tailwind styling, and dark mode. |
| `design-taste-frontend` | Auto | 371 | Build, redesign, or polish anti-slop landing, company, product, SaaS, or portfolio sites (HTML/CSS, React, Next.js, Astro, Tailwind) with... |
| `devapps-contract-validator` | Manual (`dmi: true`) | 71 | Stack-agnostic API contract, schema drift, and trust-boundary validator across backend endpoints and frontend consumers. Use when verifyi... |
| `devapps-release-gate` | Manual (`dmi: true`) | 72 | Pre-release gate for lockfiles, env parity, secrets, CI/containers, health probes, error budgets, and feature flag TTLs. |
| `devapps-swarm` | Auto | 85 | Coordinate active /swarm sessions across 6 core devapps-* roles and 13 extended specialists with disjoint workspaces, MCP whitelists, and... |
| `dotnet-backend-patterns` | Manual (`dmi: true`) | 811 | Build C#/.NET APIs, MCP servers, and enterprise apps using async/await, DI, EF Core, Dapper, caching, and xUnit tests. |
| `e2e-testing-patterns` | Manual (`dmi: true`) | 129 | Master end-to-end testing with Playwright and Cypress to build reliable test suites that catch bugs, improve confidence, and enable fast ... |
| `error-handling-patterns` | Manual (`dmi: true`) | 122 | Implement resilient error handling across languages using exceptions, Result types, propagation, and graceful degradation. |
| `fastapi-templates` | Manual (`dmi: true`) | 157 | Create production-ready FastAPI projects with async patterns, dependency injection, and comprehensive error handling. Use when building n... |
| `find-skills` | Manual (`dmi: true`) | 142 | Helps users discover and install agent skills when they ask questions like "how do I do X", "find a skill for X", "is there a skill that ... |
| `git-advanced-workflows` | Manual (`dmi: true`) | 204 | Use advanced Git workflows (rebasing, cherry-pick, bisect, worktrees, reflog) for clean history and recovery. |
| `github-actions-templates` | Manual (`dmi: true`) | 323 | Create production-ready GitHub Actions workflows for automated testing, building, and deploying applications. Use when setting up CI/CD w... |
| `go-concurrency-patterns` | Manual (`dmi: true`) | 108 | Master Go concurrency with goroutines, channels, sync primitives, and context. Use when building concurrent Go applications, implementing... |
| `grounded-vault` | Manual (`dmi: true`) | 105 | Use when maintaining a durable Markdown knowledge store that agents compile from sources, when every number or quote in a wiki page must ... |
| `hads` | Manual (`dmi: true`) | 190 | Use when writing technical documentation that needs to be readable by both humans and AI models, converting existing docs to HADS format,... |
| `incident-runbook-templates` | Manual (`dmi: true`) | 136 | Create structured incident response runbooks with step-by-step procedures, escalation paths, and recovery actions. Use this skill when bu... |
| `javascript-testing-patterns` | Manual (`dmi: true`) | 550 | Write Jest/Vitest/RTL unit, integration, and E2E tests using AAA, boundary-only mocking, factories, and TDD/BDD. |
| `memory-safety-patterns` | Manual (`dmi: true`) | 77 | Implement memory-safe programming with RAII, ownership, smart pointers, and resource management across Rust, C++, and C. Use when writing... |
| `microservices-patterns` | Manual (`dmi: true`) | 90 | Design microservices architectures with service boundaries, event-driven communication, and resilience patterns. Use when building distri... |
| `modern-web-guidance` | Auto | 87 | Run FIRST for HTML/CSS/client JS to pick Baseline Web APIs (dialogs, popovers, forms, anchor, view transitions, CWV, passkeys). Skip for ... |
| `multi-reviewer-patterns` | Manual (`dmi: true`) | 128 | Coordinate parallel multi-axis code reviews with finding deduplication, severity calibration, and consolidated reporting. |
| `nodejs-backend-patterns` | Manual (`dmi: true`) | 46 | Build Node.js (Express/Fastify) backend services with middleware, error handling, auth, database integration, and REST/GraphQL patterns. |
| `openapi-spec-generation` | Manual (`dmi: true`) | 67 | Generate and maintain OpenAPI 3.1 specifications from code, design-first specs, and validation patterns. Use when creating API documentat... |
| `parallel-debugging` | Auto | 133 | Debug multi-cause bugs using competing hypotheses, parallel evidence collection, and root-cause arbitration. |
| `parallel-feature-development` | Manual (`dmi: true`) | 175 | Coordinate parallel feature development with file ownership strategies, conflict avoidance rules, and integration patterns for multi-agen... |
| `playwright-cli` | Auto | 489 | Automate browser interactions, test web pages and work with Playwright tests. |
| `postgresql-table-design` | Manual (`dmi: true`) | 130 | Use this skill when designing or reviewing a PostgreSQL-specific schema. Covers best-practices, data types, indexing, constraints, perfor... |
| `postmortem-writing` | Manual (`dmi: true`) | 229 | Write effective blameless postmortems with root cause analysis, timelines, and action items. Use when conducting incident reviews, writin... |
| `python-performance-optimization` | Manual (`dmi: true`) | 101 | Profile and optimize Python code using cProfile, memory profilers, and performance best practices. Use when debugging slow Python code, o... |
| `python-testing-patterns` | Manual (`dmi: true`) | 279 | Implement comprehensive testing strategies with pytest, fixtures, mocking, and test-driven development. Use when writing Python tests, se... |
| `rust-async-patterns` | Manual (`dmi: true`) | 96 | Master Rust async programming with Tokio, async traits, error handling, and concurrent patterns. Use when building async Rust application... |
| `secrets-management` | Manual (`dmi: true`) | 351 | Implement secure secrets management for CI/CD pipelines using Vault, AWS Secrets Manager, or native platform solutions. Use when handling... |
| `security-requirement-extraction` | Manual (`dmi: true`) | 68 | Derive security requirements from threat models and business context. Use when translating threats into actionable requirements, creating... |
| `session-guard` | Auto | 88 | Prevent long-session drift (40+ calls) and compaction amnesia via checkpoints, context trust levels, and restartable task boundaries. |
| `slo-implementation` | Manual (`dmi: true`) | 270 | Define and implement Service Level Indicators (SLIs) and Service Level Objectives (SLOs) with error budgets and alerting. Use when establ... |
| `sql-optimization-patterns` | Manual (`dmi: true`) | 222 | Optimize SQL queries, indexes, EXPLAIN plans, caching (stampede coalescing, negative caching), and perf experiments (PERF.md ledger). |
| `stride-analysis-patterns` | Manual (`dmi: true`) | 67 | Apply STRIDE methodology to systematically identify threats. Use when analyzing system security, conducting threat modeling sessions, or ... |
| `task-coordination-strategies` | Manual (`dmi: true`) | 164 | Decompose complex tasks into dependency graphs and coordinate multi-agent workloads. |
| `to-spec` | Manual (`dmi: true`) | 75 | Turn the current conversation into a spec and publish it to the project issue tracker: no interview, just synthesis of what you've alread... |
| `typescript-advanced-types` | Manual (`dmi: true`) | 319 | Master TypeScript generics, conditional/mapped/template-literal types, and reusable type utilities for compile-time safety. |
| `ui-ux-pro-max` | Auto | 425 | UI/UX design intelligence for web, mobile, and desktop: searchable styles, palettes, font pairings, UX rules, charts, and stack-specific ... |
| `web-design-guidelines` | Manual (`dmi: true`) | 40 | Review UI code for Web Interface Guidelines, accessibility, and UX best practices. |

### 3C. Skill Bundel Plugin (52 skill)

| Plugin | Skill | Mode | Baris | Deskripsi |
| :--- | :--- | :---: | :---: | :--- |
| `agent-skills` | `constraint-driven-development` | Auto | 319 | Define and enforce CONSTRAINTS.md quality gates (coverage, a11y, web perf) and guard diffs against suppressed checks, skipped tests, or w... |
| `agent-skills` | `deprecation-and-migration` | Auto | 252 | Plan safe deprecation, user/API migration, and zero-downtime expand/contract database schema changes when sunsetting or replacing systems. |
| `agent-skills` | `observability-and-instrumentation` | Auto | 238 | Instrument production code with structured logs, RED/USE metrics, OpenTelemetry tracing, and symptom alerts to prove runtime health. |
| `agent-skills` | `source-driven-development` | Auto | 217 | Verify framework/library APIs against official docs before coding so implementations are source-cited and free of outdated patterns. |
| `antigravity-specialist` | `antigravity-specialist` | Auto | 76 | Windows 11 + PowerShell Meta-Router and Environment Specialist for Antigravity IDE, agy CLI, rules/context optimization, multi-agent & Br... |
| `chrome-devtools` | `a11y-debugging` | Auto | 93 | Audit WCAG 2.2 AA accessibility via Chrome DevTools MCP, axe-core/pa11y, semantic snapshots, focus, contrast, and 24px SC 2.5.8 tap targets. |
| `chrome-devtools` | `chrome-devtools` | Auto | 74 | Debug web pages, automate browser actions, profile performance, and inspect network requests via Chrome DevTools MCP (not for --slim mode). |
| `chrome-devtools` | `chrome-devtools-cli` | Auto | 197 | Use this skill to write shell scripts or run shell commands to automate tasks in the browser or otherwise use Chrome DevTools via CLI. |
| `chrome-devtools` | `cookie-debugging` | Auto | 152 | Inspect and debug cookies, 401/403 auth redirects, session expiration, SameSite/Partitioned warnings, and consent via Chrome DevTools MCP. |
| `chrome-devtools` | `debug-optimize-lcp` | Auto | 121 | Debug and optimize Largest Contentful Paint (LCP) and Core Web Vitals using Chrome DevTools MCP when pages or hero content load slowly. |
| `chrome-devtools` | `memory-leak-debugging` | Auto | 58 | Diagnoses and resolves memory leaks in JavaScript/Node.js applications. Use when a user reports high memory usage, OOM errors, or wants t... |
| `chrome-devtools` | `troubleshooting` | Auto | 98 | Uses Chrome DevTools MCP and documentation to troubleshoot connection and target issues. Trigger this skill when list_pages, new_page, or... |
| `context7` | `context7-mcp` | Auto | 57 | This skill should be used when the user asks about libraries, frameworks, API references, or needs code examples. Activates for setup que... |
| `gdrive` | `gdrive` | Auto | 251 | Browse, search, and manage Google Drive files and folders. Use when the user shares a drive.google.com URL, asks what is in a folder, wan... |
| `google-antigravity-sdk` | `google-antigravity-sdk` | Auto | 143 | Design, implement, and debug autonomous AI agents and multi-agent systems using the Google Antigravity (AGY) SDK. ACTIVATE this skill whe... |
| `gridcraft` | `gridcraft` | Auto | 102 | Spreadsheet engine & live GUI controller (GridCraft) for creating, editing, formatting, charting, and auditing .xlsx/.csv/.ods formulas a... |
| `gsheets` | `gsheets` | Auto | 365 | Read, write, format, and manage Google Sheets. Use when the user shares a sheets.google.com or docs.google.com/spreadsheets URL, asks to ... |
| `pdfcraft` | `pdfcraft` | Auto | 94 | Pure-Rust PDF engine & MCP (PdfCraft) for inspecting, rendering PNG/JPEG previews, merging, splitting, OCR, redacting, signing, forms, an... |
| `ponytail` | `ponytail` | Auto | 49 | Lazy senior dev mode (lite/full/ultra): smallest complete code change and concise plain-English reply. Use on coding tasks or when avoidi... |
| `ponytail` | `ponytail-audit` | Manual (`dmi: true`) | 104 | Quality audit of a whole repo: bugs, security holes, what breaks under real load, risky code without tests, slow paths, and what to delet... |
| `ponytail` | `ponytail-debt` | Manual (`dmi: true`) | 45 | List every `shortcut:` comment (and older `ponytail:` ones) as a debt ledger. One-shot report, changes nothing. Use for "ponytail debt", ... |
| `ponytail` | `ponytail-gain` | Manual (`dmi: true`) | 53 | Show ponytail's measured savings (code, cost, speed) from the benchmark. One-shot display. Use for /ponytail-gain, "what does ponytail sa... |
| `ponytail` | `ponytail-help` | Manual (`dmi: true`) | 77 | Quick reference for ponytail levels, skills and commands. One-shot display. Use for /ponytail-help, "ponytail help", "how do I use ponyta... |
| `ponytail` | `ponytail-review` | Auto | 109 | Review diffs, PRs, commits, or pasted code for bugs, security, load safety, tests, speed, and bloat. Use for code review or /ponytail-rev... |
| `research-first-architect` | `research-first-workflow` | Auto | 55 | Run 4-tier research-first resolution (Local, find-skills, web search, skill-creator) BEFORE installing skills, plugins, CLIs, MCPs, or un... |
| `stitch` | `code-to-design` | Auto | 64 | Brings an existing local or running web app (React, Vite, Next.js, Angular, Vue, Svelte, or static HTML) into Stitch as editable screens ... |
| `stitch` | `design-critique` | Auto | 61 | Gets a UX, visual, and accessibility review of existing Stitch screens or flows from the Stitch design agent and pins the prioritized fin... |
| `stitch` | `design-md` | Auto | 69 | Creates, extracts, and applies a Stitch project's DESIGN.md so Stitch designs match a product's real colors, type, spacing, and component... |
| `stitch` | `design-to-code` | Auto | 65 | Builds a chosen Stitch screen or flow into the user's local codebase (React, Vue, Angular, Svelte, React Native, or HTML/CSS) using the p... |
| `stitch` | `edit-design` | Auto | 63 | Makes small, targeted changes to an existing Stitch screen (spacing, copy, color, contrast, an element's size or position) without regene... |
| `stitch` | `explore-designs` | Auto | 70 | Designs new app or website screens and explores design directions in Stitch: a new screen, 2 to 10 side-by-side layout options or variant... |
| `stitch` | `slide-decks` | Auto | 67 | Designs 16:9 visual presentations, pitch decks, quarterly reviews, keynotes, and launch readouts as numbered 16:9 frames arranged left to... |
| `stitch` | `stitch-plugin` | Auto | 277 | Entry point for Google Stitch in Antigravity. Use when the user asks for Stitch without a more specific job, wants to open, show, or shar... |
| `stitch` | `visual-boards` | Auto | 73 | Builds multi-card visual boards on the Stitch canvas and puts the user's own HTML, Markdown docs, or images onto a Stitch project: archit... |
| `supabase` | `supabase` | Auto | 155 | Use when doing ANY task involving Supabase. Triggers: Supabase products (Database, Auth, Edge Functions, Realtime, Storage, Vectors, Cron... |
| `supabase` | `supabase-postgres-best-practices` | Auto | 64 | Postgres best practices maintained by Supabase, for Postgres running anywhere. Load this skill BEFORE writing or changing anything that l... |
| `superpowers` | `brainstorming` | Auto | 367 | Clarify intent and design before creative or feature work. Use before building components, modifying behavior, or planning anything new. |
| `superpowers` | `diagnosing-superpowers` | Manual (`dmi: true`) | 122 | Use when a superpowers session went wrong and your human partner wants to know why — repeated work, ignored plans, stumbles, poor results... |
| `superpowers` | `dispatching-parallel-agents` | Auto | 167 | Use when facing 2+ independent tasks that can be worked on without shared state or sequential dependencies |
| `superpowers` | `executing-plans` | Auto | 346 | Use when executing an implementation plan in the current session as the implementer yourself — your human partner chose inline execution,... |
| `superpowers` | `finishing-a-development-branch` | Auto | 286 | Use when implementation is complete, all tests pass, and you need to decide how to integrate the work |
| `superpowers` | `receiving-code-review` | Auto | 205 | Use when receiving code review feedback, before implementing suggestions, especially if feedback seems unclear or technically questionabl... |
| `superpowers` | `requesting-code-review` | Auto | 69 | Use when completing tasks, implementing major features, or before merging to verify work meets requirements |
| `superpowers` | `subagent-driven-development` | Auto | 344 | Use when executing implementation plans with independent tasks in the current session |
| `superpowers` | `systematic-debugging` | Auto | 283 | Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes |
| `superpowers` | `test-driven-development` | Auto | 337 | Drive features and bugfixes with red-green-refactor tests first. Use when writing logic, fixing bugs, or reviewing pasted code even if te... |
| `superpowers` | `using-git-worktrees` | Auto | 190 | Use when starting feature work that needs isolation from current workspace or before executing implementation plans - ensures an isolated... |
| `superpowers` | `using-superpowers` | Auto | 65 | Use when starting any conversation - establishes how to find and use skills, requiring skill invocation before ANY response including cla... |
| `superpowers` | `verification-before-completion` | Auto | 122 | Use when about to claim work is complete, fixed, or passing, before committing or creating PRs - requires running verification commands a... |
| `superpowers` | `writing-plans` | Auto | 213 | Break specs or multi-step tasks into ordered, sized implementation plans before coding. |
| `superpowers` | `writing-skills` | Auto | 399 | Use when creating new skills, editing existing skills, or verifying skills work before deployment |
| `task-observer` | `task-observer` | Manual (`dmi: true`) | 692 | On-demand skill observation and weekly review engine ('One Skill to Rule Them All'). Activate ONLY when the user explicitly asks to log a... |

## 4. Rules Global

| Path | Trigger | Ukuran (Byte) |
| :--- | :---: | :---: |
| `C:\Users\darma\.gemini\GEMINI.md` | `always_on` | 4584 |
| `C:\Users\darma\.gemini\config\rules\codegraph.md` | `model_decision` | 951 |

## 5. Server MCP (Global)

> **Catatan Keamanan:** Isi mentah `mcp_config.json` **tidak** dibaca demi menjaga kerahasiaan token/API key. Status konfigurasi diverifikasi via `validate_agy.py`, sedangkan daftar server dan ukuran skema diukur dari cache disk `<app-data-dir>/mcp/`.

### 5A. Validasi File Konfigurasi MCP (`validate_agy.py`)

| File Konfigurasi | Ukuran | Valid (`ok`) | Ringkasan |
| :--- | :---: | :---: | :--- |
| `C:\Users\darma\.gemini\config\mcp_config.json` | 2173 B | `False` | `{'ERROR': 1, 'WARNING': 0, 'NOTE': 0}` |
| `C:\Users\darma\.gemini\antigravity\mcp_config.json` | 2419 B | `True` | `{'ERROR': 0, 'WARNING': 0, 'NOTE': 0}` |

### 5B. Cache Skema MCP — Antigravity App (`~/.gemini/antigravity/mcp/`, 21 entri)

*Server dengan tanggal terbaru (`2026-12-23`) kemungkinan besar merupakan server yang aktif saat ini; entri bertanggal lebih lama kemungkinan cache lama (*stale*).*

| Server MCP | Jumlah Tool | Ukuran Skema | Est. Token | Terakhir Diperbarui |
| :--- | :---: | :---: | :---: | :---: |
| `stitch_StitchMCP` *(terbaru)* | 26 | 44,306 B | ~11,076 | `2026-12-23 23:51` |
| `supabase_mcp` *(terbaru)* | 36 | 29,800 B | ~7,450 | `2026-12-23 23:51` |
| `context7_context7` *(terbaru)* | 2 | 5,540 B | ~1,385 | `2026-12-23 23:51` |
| `dockling` *(terbaru)* | 4 | 1,968 B | ~492 | `2026-12-23 17:26` |
| `pdfcraft` *(terbaru)* | 217 | 224,484 B | ~56,121 | `2026-12-23 17:25` |
| `ai-memory` *(terbaru)* | 24 | 64,139 B | ~16,035 | `2026-12-23 17:25` |
| `chrome-devtools` *(terbaru)* | 32 | 27,757 B | ~6,939 | `2026-12-23 17:25` |
| `gridcraft` *(terbaru)* | 24 | 19,195 B | ~4,799 | `2026-12-23 17:25` |
| `graphify` *(terbaru)* | 12 | 8,259 B | ~2,065 | `2026-12-23 17:25` |
| `codegraph` *(terbaru)* | 1 | 1,817 B | ~454 | `2026-12-23 17:25` |
| `stitch` *(terbaru)* | 18 | 50,358 B | ~12,590 | `2026-12-23 17:10` |
| `lh-codegraph` | 1 | 1,803 B | ~451 | `2026-12-13 22:39` |
| `lh-chrome-devtools` | 33 | 31,256 B | ~7,814 | `2026-12-08 23:32` |
| `lh-context7` | 2 | 5,244 B | ~1,311 | `2026-12-08 23:32` |
| `lh-obsidian-vault` | 10 | 3,008 B | ~752 | `2026-12-08 23:32` |
| `lh-fetch-docs` | 1 | 1,343 B | ~336 | `2026-12-08 23:32` |
| `claude-mem` | 19 | 13,154 B | ~3,288 | `2026-11-27 06:16` |
| `pdfcraft_pdfcraft` | 208 | 213,339 B | ~53,335 | `2026-11-22 22:10` |
| `chrome-devtools_chrome-devtools` | 32 | 27,757 B | ~6,939 | `2026-11-22 22:10` |
| `gridcraft_gridcraft` | 24 | 19,175 B | ~4,794 | `2026-11-22 22:10` |
| `freellmapi` | 13 | 4,705 B | ~1,176 | `2026-11-19 22:28` |

### 5C. Cache Skema MCP — Antigravity CLI (`~/.gemini/antigravity-cli/mcp/`, 19 entri)

| Server MCP | Jumlah Tool | Ukuran Skema | Est. Token | Terakhir Diperbarui |
| :--- | :---: | :---: | :---: | :---: |
| `pdfcraft` *(terbaru)* | 217 | 224,484 B | ~56,121 | `2026-12-21 23:33` |
| `ai-memory` *(terbaru)* | 24 | 64,139 B | ~16,035 | `2026-12-21 23:33` |
| `chrome-devtools` *(terbaru)* | 32 | 27,757 B | ~6,939 | `2026-12-21 23:33` |
| `gridcraft` *(terbaru)* | 24 | 19,195 B | ~4,799 | `2026-12-21 23:33` |
| `graphify` *(terbaru)* | 12 | 8,259 B | ~2,065 | `2026-12-21 23:33` |
| `dockling` *(terbaru)* | 4 | 1,968 B | ~492 | `2026-12-21 23:33` |
| `codegraph` *(terbaru)* | 1 | 1,803 B | ~451 | `2026-12-21 23:33` |
| `stitch` *(terbaru)* | 18 | 50,358 B | ~12,590 | `2026-12-21 18:25` |
| `lh-context7` | 2 | 5,244 B | ~1,311 | `2026-12-13 22:46` |
| `lh-fetch-docs` | 1 | 1,343 B | ~336 | `2026-12-13 22:46` |
| `lh-chrome-devtools` | 33 | 31,256 B | ~7,814 | `2026-12-07 21:24` |
| `lh-obsidian-vault` | 10 | 3,008 B | ~752 | `2026-12-07 21:24` |
| `lh-codegraph` | 1 | 1,803 B | ~451 | `2026-12-07 21:24` |
| `claude-mem` | 19 | 13,154 B | ~3,288 | `2026-11-27 20:16` |
| `pdfcraft_pdfcraft` | 208 | 213,339 B | ~53,335 | `2026-11-25 04:24` |
| `chrome-devtools_chrome-devtools` | 32 | 27,757 B | ~6,939 | `2026-11-25 04:24` |
| `gridcraft_gridcraft` | 24 | 19,175 B | ~4,794 | `2026-11-25 04:24` |
| `freellmapi` | 13 | 4,705 B | ~1,176 | `2026-11-19 22:30` |
| `chrome_devtools` | 32 | 35,999 B | ~9,000 | `2026-11-09 16:36` |

