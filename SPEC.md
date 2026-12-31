# Par Architecture

Par is a Windows desktop browser built with a Rust + Tauri 2 core and a SolidJS interface, using WebView2 for web content and connecting to local AI CLIs, local Ollama models, or direct provider APIs.

## Processes

- **Core (`par-core`)**: A single Rust / Tauri 2 process that owns the frameless main window, tab lifecycle and sleeping, workspace/profile management, popover overlays, downloads, calendar/home data, credential storage, DevTools host bridge, and AI provider execution.
- **Browser UI WebView**: The main WebView2 surface rendering the SolidJS chrome (`ui/`), including the title/address bar, vertical tab strip, workspaces switcher, home page, settings, downloads view, and Par AI side panel.
- **Web Tab WebViews**: Child WebView2 instances hosted inside the main window, one per awake web tab. Background tabs that remain inactive past the sleep threshold are destroyed to reclaim memory and recreated on demand from their saved URL. Each workspace uses either the default WebView2 profile or an isolated per-profile data directory.
- **Popover WebView**: A dedicated child WebView2 pre-warmed hidden at startup for floating menus, address bar suggestions, and overlays so they render above web tab surfaces without stealing focus unexpectedly.
- **DevTools**: Supports opening the system WebView2 DevTools window as well as a native Chromium DevTools frontend served locally over a custom protocol and bridged to the inspected tab via isolated CDP sessions.
- **AI Providers**: Spawned or queried on demand by the Rust AI bridge (`core/src/ai/`):
  - Local CLIs (`claude`, `codex`, `gemini`) executed as child processes with streamed output.
  - Local Ollama HTTP endpoint.
  - Direct HTTPS API calls (Anthropic, OpenAI, Gemini) using keys loaded from Windows Credential Manager.

## Repository Layout

| Folder | Responsibility |
|---|---|
| `core/` | Rust + Tauri 2 backend: commands, tab manager, workspaces, settings, session persistence, popover controller, visits/history, downloads, home/calendar widgets, Windows Credential Manager integration, DevTools bridge, and the `AiProvider` + page-action engine (`core/src/ai/`). |
| `ui/` | SolidJS + Tailwind frontend: frameless window chrome, address bar & suggestion logic, vertical tabs, workspaces UI, home page, settings, downloads, popover host, and Par AI panel. |
| `protocol/` | Shared TypeScript types and JSON schemas for AI streaming, attachments, and page actions. |
| `agent/` | DOM inspection and page-action helper modules. |
| `brand/` | Application icons and vector brand assets. |
| `docs/` | Documentation images referenced by `README.md`. |
| `scripts/` | Build and verification helper scripts. |

## Data Storage

Par stores user state locally under the application data directory (no cloud sync or telemetry):

- **`settings.json`**: Appearance, motion level, startup behaviour, tab-sleep timeout, hardware acceleration, DevTools preference, and AI provider defaults.
- **`workspaces.json`**: Workspace definitions (name, icon, accent colour, theme, optional isolated `profileId`) and pending profile cleanup records. Corrupted files are backed up (`workspaces.bad.json`) and recovered to the default workspace.
- **`session.json`**: Open tabs, pinned state, workspace assignments, and per-workspace active tab IDs. Migrates v1 sessions with a backup (`session.v1.bak.json`) and backs up unreadable files (`session.bad.json`).
- **`visits.json`**: Local visit history used for address bar suggestions.
- **`home.json` / `downloads.json`**: Start page shortcuts/widgets and download history.
- **Per-profile WebView2 & favicon directories**: Workspaces with separate accounts receive a 16-byte hex `profileId` mapping to an isolated WebView2 user-data folder and isolated favicon cache.
- **Secrets**: API keys are stored exclusively in Windows Credential Manager via `core/src/keychain.rs`, never written to Par's JSON files.

## Safety Rules

- **No telemetry**: Par does not collect or transmit usage analytics.
- **Explicit AI context**: Page content and local files are only sent to the selected AI provider when the user submits a prompt with those sources attached.
- **Fail-closed page actions**: Automated DOM actions in `core/src/ai/act_engine.rs` default to requiring user confirmation (`Ask`) unless an action matches a narrow safe set (such as reading, scrolling, same-host navigation links without risky URLs/roles, plain in-form controls without `onchange` submission, or disclosure toggles with safe opening labels outside forms/dialogs).
- **Payment refusal**: Controls associated with currency amounts or payment/checkout terms are refused automatically (`RefusePayment`) rather than executed.
- **Confirmation cards**: Ambiguous answer buttons (such as `OK`, `Continue`, `Close`, `Skip`, `Next`, `Dismiss`), dialog actions, external-host links, and immediate-effect controls always prompt the user with a confirmation card showing the control's label, target value/URL, and surrounding page text (or an explicit warning when nearby text is missing or truncated).
- **Sensitive field protection**: Password inputs, secret/token fields, and fields flagged by the fail-closed password tracker are blocked from automated reading or submission.
- **Profile isolation**: Workspaces with separate accounts fail closed if a profile identifier is invalid, and orphaned tabs from deleted workspaces are restored asleep in an isolated recovery workspace.
