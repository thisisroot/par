<div align="center">

<img src="brand/par-app-icon.svg" width="112" alt="Par app icon: three glass feathers" />

# Par

**A light, calm browser that works with the AI you already have.**

Par means *wing* or *feather* in Persian.

![Status: early preview](https://img.shields.io/badge/status-early_preview-ffc9a3?style=flat-square&labelColor=121824)
![Platform: Windows](https://img.shields.io/badge/platform-Windows-a5d4ff?style=flat-square&labelColor=121824)
![Core: Rust and Tauri 2](https://img.shields.io/badge/core-Rust_%2B_Tauri_2-b9a7ff?style=flat-square&labelColor=121824)
![Interface: SolidJS](https://img.shields.io/badge/interface-SolidJS-ff9fa8?style=flat-square&labelColor=121824)

[Features](#features) · [Get started](#get-started) · [Connect your AI](#connect-your-ai) · [Privacy](#privacy) · [Roadmap](#roadmap)

<img src="docs/par-ai.webp" alt="Par with vertical tabs on the left, a web page in the middle and the Par AI panel on the right" />

<sub>The Par interface with a sample page and a sample conversation.</sub>

</div>

## Why Par

You may already have an AI tool on your computer. Par puts it next to the page you are reading, so you can ask about that page without copying text back and forth.

- **No Par account.** Par uses your own AI tools and keys.
- **Light by design.** Par uses the web engine built into Windows and puts tabs to sleep when you are not using them.
- **Calm to look at.** Glass surfaces, vertical tabs, and motion you can turn down.

## Features

### Browse

- **Vertical tabs** that shrink to a slim strip when you want more room
- **Sleeping tabs:** background tabs that sit unused for 15 minutes are closed to free memory, and load again when you open them
- **One bar** for searches and addresses
- **Reopen** a tab you closed by mistake
- **A frameless window**, so the page gets the space

### Ask Par AI

- **Ask about the current page**, with the page attached for you
- **Add more open tabs** to one question with the `@` button
- **Attach text files** such as notes, code or CSV
- **Watch the answer arrive**, and stop it at any time
- **Switch AI** from the panel

### Make it feel right

- **Three motion levels:** Full, Balanced and Minimal
- **Two colours with meaning:** cool blue for browsing, warm dawn for AI

<div align="center">
<br />
<img src="docs/start.webp" alt="Par start page with a search bar, shortcuts and an Ask Par AI button on a background of glass feathers" />
<sub>The start page.</sub>
</div>

## Get started

> [!NOTE]
> Par is an early preview for Windows. There is no installer to download yet, so you build it from source.

**You need**

| Tool | Notes |
|---|---|
| [Node.js](https://nodejs.org) | Version 22 or newer |
| [Rust](https://rustup.rs) | Stable, with the default MSVC toolchain |
| [C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) | Choose "Desktop development with C++" |
| [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) | Already included in Windows 11 |

**Run it**

```powershell
git clone https://github.com/thisisroot/par.git
cd par
npm --prefix ui install
npm run dev
```

The first start takes longer because Rust compiles everything once.

**Build the app**

```powershell
npm run build:exe
```

The finished program is `core\target\release\par-core.exe`.

## Connect your AI

On first start, Par looks for the tools below and shows which ones are ready. One is enough, and browsing works without any.

| AI | How to connect it |
|---|---|
| **Claude Code** | `npm i -g @anthropic-ai/claude-code`, then run `claude` and sign in |
| **Codex CLI** | `npm i -g @openai/codex`, then run `codex login` |
| **Gemini CLI** | `npm i -g @google/gemini-cli`, then run `gemini` and sign in |
| **Ollama** | Install it from [ollama.com](https://ollama.com), download a model and keep it running. Par uses the first model in your list |
| **API key** | Paste an Anthropic, OpenAI or Gemini key in the setup screen |

Usage counts toward your own plan or API account with that provider.

## Shortcuts

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd> <kbd>T</kbd> | New tab |
| <kbd>Ctrl</kbd> <kbd>W</kbd> | Close tab |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>T</kbd> | Reopen closed tab |
| <kbd>Ctrl</kbd> <kbd>Tab</kbd> | Next tab (add <kbd>Shift</kbd> for previous) |
| <kbd>Ctrl</kbd> <kbd>1</kbd> to <kbd>9</kbd> | Go to a tab by position |
| <kbd>Ctrl</kbd> <kbd>L</kbd> | Address bar |
| <kbd>Ctrl</kbd> <kbd>I</kbd> | Open or close Par AI |
| <kbd>Ctrl</kbd> <kbd>B</kbd> | Slim or full tab strip |
| <kbd>Alt</kbd> <kbd>←</kbd> / <kbd>→</kbd> | Back / forward |
| <kbd>Ctrl</kbd> <kbd>R</kbd> or <kbd>F5</kbd> | Reload |
| <kbd>Ctrl</kbd> <kbd>+</kbd> / <kbd>-</kbd> / <kbd>0</kbd> | Zoom in / out / reset |

## Privacy

- **Par has no telemetry.** It does not collect usage data.
- **Page content goes to an AI only when you ask.** Par then sends your question, the title, address and text of each attached tab, and any files you attached, to the AI you chose. Remove the page from the message box if you do not want to share it.
- **Local stays local.** With a model running in Ollama on your computer, the question is answered there.
- **API keys are stored in Windows Credential Manager**, not in Par's files.

The websites you visit and the AI provider you choose have their own privacy rules.

> [!IMPORTANT]
> Web pages can contain text written to mislead an AI. While Par is in preview, attach only pages and files you trust, and check important answers.

## Current limits

- Windows only. The code is built on cross-platform tools, but macOS and Linux are not supported yet.
- Browser extensions are not supported.
- Open tabs are not restored after you close Par.
- Page text is loaded separately from your tab, so Par AI may not see pages that need a sign-in.
- Shortcuts work when Par's own interface has focus. Click the tab strip or top bar first if a page has captured the keyboard.
- Some sign-in popups may not finish correctly.

## Roadmap

- [x] **Foundation:** window, vertical tabs, sleeping tabs, first-start setup, AI connections
- [x] **Par AI panel:** live answers, several tabs in one question, file attachments
- [ ] **Your own space:** a home page with widgets, full settings, a downloads page, themes and workspaces
- [ ] **Help on the page:** form filling and data extraction that always ask first, split view, a command palette and per-site rules

Architecture details are in [SPEC.md](SPEC.md).

## How it works

```mermaid
flowchart LR
    UI["Interface<br/>SolidJS"] <--> Core["Core<br/>Rust + Tauri 2"]
    Core --> Tabs["Web tabs<br/>WebView2"]
    Core --> Keys["Windows<br/>Credential Manager"]
    Core --> AI["AI bridge"]
    AI --> CLI["Claude Code, Codex,<br/>Gemini CLI"]
    AI --> Local["Ollama"]
    AI --> API["Direct API"]
```

| Folder | What is inside |
|---|---|
| [`core/`](core) | Window, tabs, sleeping, key storage and the AI bridge |
| [`ui/`](ui) | Everything you see around the page |
| [`agent/`](agent) | Early building blocks for page actions, not connected yet |
| [`protocol/`](protocol) | Types and schemas shared by the parts |
| [`brand/`](brand) | Logo and app icon |

Each AI sits behind one Rust trait, `AiProvider`, in [`core/src/ai`](core/src/ai). That is the place to start if you want to add another.

## Contributing

Bug reports and ideas are welcome in [Issues](https://github.com/thisisroot/par/issues). For a bug, include your Windows version, the AI you used, and the steps that caused it. Leave out API keys and private page content.

Before you send a code change, run:

```powershell
npm run check
```

## License

No license has been chosen yet, so the default copyright rules apply.
