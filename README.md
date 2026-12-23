# VoxMD

**Local audio transcription with Whisper and Markdown output including LLM post-processing.**

[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](./LICENSE)
[![Latest Release](https://img.shields.io/github/v/release/fly2nbc-oss/VoxMD?label=release)](https://github.com/fly2nbc-oss/VoxMD/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/fly2nbc-oss/VoxMD/ci.yml?label=CI&logo=github)](https://github.com/fly2nbc-oss/VoxMD/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/ci-Windows%20%7C%20Linux-blue.svg)](https://github.com/fly2nbc-oss/VoxMD/actions/workflows/ci.yml)

VoxMD is a **Tauri v2** desktop application (Rust backend, React/TypeScript frontend) with three modes:

- **Transcribe** — local audio files and **podcast episodes (RSS feeds)** are transcribed locally with **whisper.cpp** (via `whisper-rs`) or, if you choose, by ElevenLabs Scribe or xAI Grok; an **OpenAI-compatible LLM** (DeepSeek, OpenRouter, OpenAI, Anthropic, Gemini, Ollama, … or custom) optionally adds a structured summary; each source becomes one **Markdown file**.
- **Dictation** — records from the microphone and can send the text to the same LLM to improve or translate it.
- **Narrate** — turns a text or a VoxMD transcript back into speech (ElevenLabs or xAI Grok), with one voice per speaker.

---

## Table of Contents

- [Screenshots](#screenshots)
- [Features](#features)
- [Quick Start](#quick-start)
- [Usage](#usage)
- [Supported Platforms & Formats](#supported-platforms--formats)
- [Development & Build](#development--build)
- [Releases](#releases)
- [Privacy](#privacy)
- [Troubleshooting](#troubleshooting)
- [Roadmap & Known Issues](#roadmap--known-issues)
- [Contributing](#contributing)
- [License](#license)

---

## Screenshots

![VoxMD — Transcribe, light theme: sidebar with the three modes, the queue with its output chips](./screenshots/Linux_light.png)

![VoxMD — Narrate, dark theme: steps, stage directions and a voice per speaker](./screenshots/Linux_dark_narrate.png)

![VoxMD — Settings drawer with search rail](./screenshots/Linux_settings.png)

Theme preference is System / Light / Dark in *Settings ▸ Appearance*.

## Features

- **Pipelined processing**: download, Whisper and the summary run as three independent stages, at most **one** file in each. While the LLM summarises file *n*, Whisper transcribes *n+1* and the next episode downloads; each stage takes the next file as soon as it is free. The queue page shows one card per running stage. Files and podcast episodes can be **appended while a batch is running**.
- **Queue persistence**: Unfinished queue entries are saved with settings and restored on the next launch (completed exports are not kept).
- **Podcast feeds**: Paste an RSS/Atom feed URL — VoxMD queues all episodes with audio enclosures. On **Start**, audio is downloaded into your chosen output folder (same basename as the Markdown). Recent feed URL + folder pairs are remembered (up to 10).
- **Queue management**: Add audio via the file picker or **drag & drop**; checkbox selection with **Remove**; **Start** processes only selected entries when any are checked (otherwise the full queue).
- **Configurable Markdown output** (output chips above the queue): **metadata**, **LLM summary**, and **transcript** — at least one stays on. With the summary off, no API access is needed; with the summary on but no key, a hint above the queue says so and leads to Settings.
- **Speaker labels** (optional): pyannote ONNX diarization after Whisper. Transcript lines become `[HH:MM:SS] **Speaker N:** text`.
- **Cloud transcription (optional)**: instead of local Whisper, a batch can be transcribed by **ElevenLabs Scribe** or **xAI Grok** (*Settings ▸ Transcription ▸ Engine*). Useful on machines without a GPU or for very long files; speaker labels then come from the provider. The audio file is uploaded — see [Privacy](#privacy). Dictation always stays local.
- **Narrate mode (Vertonen)**: turns a text or a VoxMD transcript (`.md` / `.txt`) back into one MP3. First the *stage directions* — who reads which passage, how, and the pauses — are made (by your summary LLM, or plainly per paragraph / per labelled speaker), saved next to the text as `<name>.voxmd-voice.json` and editable; then the text is spoken by **ElevenLabs** or **xAI Grok** with one voice for all or one per speaker. Voices have a sample button, the cost is estimated from the published prices before you start, finished parts are cached so a cancelled or failed run resumes without paying twice. Made for long texts too — several hours of audio: the directions are made in parts (each kept, so a stop resumes; a part the AI cannot handle is split plainly instead of failing the text), the editor pages through the segments, up to three pieces are spoken at once with retries over network trouble and rate limits, the MP3 is written straight to disk, and the page shows the time left. Needs the provider's API key.
- **Dictation mode**: live microphone transcription with a separate (usually smaller) Whisper model. With an API key, **Improve** and **Translate** rewrite the dictation text; keep or discard the suggestion.
- **Progress**: one card per running stage (download with percentage, transcription, speakers, summary) above the queue, a status badge per row, and a footer that counts in words ("99 in the queue · 1 done") plus model-download progress.
- **UI in English, German, French, Italian and Spanish** (or follow the system) with System / Light / Dark appearance, following the author's UI design system v2.1; **About** is the last entry in Settings; the **Delete audio** chip deletes audio after a successful export — Markdown is always kept.
- **Update check, only if you agree**: VoxMD asks once whether it may look for a new version (*Settings ▸ About* switches it on or off). A newer version is named with a link to its page; nothing is downloaded or installed. See [Privacy](#privacy).
- **Keyboard shortcuts**: F5 start / record, Esc cancel / stop, Ctrl+O files, Ctrl+, settings, Ctrl+1 transcribe, Ctrl+2 dictation, Ctrl+3 narrate (ignored while typing or a dialog is open).
- **Key links**: under each API key field a link opens the provider's own key page (or, for Ollama and LM Studio, its setup page).
- **Settings**: a wide drawer with a search box (finds settings by name, hint or keyword in any of the five languages): Summary (LLM) provider / API, transcription engine / Whisper model / language / GPU, prevent-sleep, speakers, dictation model / microphone, narration provider, Appearance — persisted via `@tauri-apps/plugin-store`. Without an API key, the summary is skipped and VoxMD runs fully offline.
- **API keys in the system keychain**: Windows Credential Manager, or on Linux the Secret Service (GNOME Keyring, KWallet, KeePassXC) — not in the settings file. Without a keychain they stay in the file, and Settings says so.
- **Move settings to another computer**: *Settings ▸ About* exports every setting, optionally with the API keys, to one `.voxmd-settings` file — encrypted with a password if you give one — and imports it on the other machine.
- **Whisper models**: Preset names (e.g. `turbo`) download from Hugging Face into `~/.cache/voxmd/whisper/`; **Custom path…** + **Choose…** for a local `.bin` / `.gguf`.
- **Audio formats**: MP3, MP2, M4A, MP4, WAV, OGG, FLAC, WebM, OPUS, MKA, MKV, AIFF, CAF (decoded via Symphonia). Containers Symphonia cannot demux (`.mov`, `.avi`, `.wmv`, `.mpeg`) stay unsupported.
- **Optional Vulkan**: Cargo feature `gpu-vulkan`. The loader is opened at runtime (missing `libvulkan` does not prevent startup; Whisper falls back to CPU).

## Quick Start

1. [Download a release](https://github.com/fly2nbc-oss/VoxMD/releases/latest). Both platforms ship a **portable** build next to their installers:
   - **Windows** — portable `VoxMD.exe` (no installer), or the NSIS setup `.exe`. [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) must be present on the PC.
   - **Linux** — portable `.AppImage` (`chmod +x`, then run; it carries its own WebKitGTK and GTK libraries), or the `.deb`. Use the AppImage on anything without `.deb` support — Arch, Manjaro, Fedora, openSUSE. It is built on Ubuntu 24.04 and needs glibc 2.39 or newer; on older distributions build from source.
2. Launch the app — the default Whisper model (`turbo`, ~800 MB) is **downloaded automatically** when needed (unless you point to a local model file).
3. Optionally pick a **provider** (DeepSeek, OpenRouter, OpenAI, Anthropic, … or a local Ollama / LM Studio), enter your **API key**, and press **Verify** under **Summary (LLM)** in Settings, then **Save**. No key? Keep the **Transcript** chip on; the summary is skipped automatically.
4. Add **Files** (local audio) or a **Podcast** feed, optionally select entries, then press **Start**. While a batch is running you can still add files — they join the live queue. Switch to **Dictation** (Ctrl+2) for microphone input.

**Output:** a `.md` file next to each local audio file, with the same name; podcast episodes write **audio + Markdown** into the folder chosen in the Podcast dialog (same stem, e.g. `2024 - Title.mp3` and `2024 - Title.md`). Existing `.md` files are skipped, so re-running a batch is idempotent.

## Usage

### Layout

| Control | Description |
|---|---|
| Sidebar: Transcribe / Dictation / Narrate | Mode switch (Ctrl+1 / Ctrl+2 / Ctrl+3), one colour per mode. A running batch and live dictation cannot overlap. Below: the active Whisper model, GPU/CPU and summary provider, and Settings. |
| Files / Podcast / Remove / Start | Queue management in the page header; Start uses the selection when any rows are checked (F5). Files and Podcast stay available during a run and append to it. |
| Output chips: Metadata / Summary / Transcript / Speakers | Markdown sections to include, and speaker labels |
| Delete audio chip | When on (red): delete **audio** after a successful `.md` write (local files and podcast downloads). **Markdown is never deleted.** Default: off (keep audio) |
| Settings | Settings drawer (Ctrl+,); About is its last entry |

### Settings (gear icon)

| Section | Fields | Notes |
|---|---|---|
| **Summary (LLM)** | Provider, API key (+ Verify), base URL, model, summary language | Deepseek and OpenRouter fill the base URL; Custom leaves URL and model as free text. OpenRouter lists chat models for a dropdown. Used only when the Summary chip is on. Base URL is the endpoint root (without `/chat/completions`). Summary language: System or ISO. |
| **Transcription** | Engine (local Whisper / ElevenLabs Scribe / xAI Grok) and its key, model, language, Use GPU, prevent sleep, speaker labels | The cloud engines share their key with Narrate and ignore model and GPU. Preset or **Custom path…**. Language: Auto-detect (default) or ISO. GPU needs a Vulkan-capable build + loader. Prevent-sleep holds an idle-inhibit lock for a batch. Speaker labels download two ONNX models (~32 MB) into `~/.cache/voxmd/diarize/` on first use. |
| **Dictation** | Model, default microphone | Separate Whisper weights for live capture. Smaller presets (e.g. `small`) keep memory next to a large batch model. |
| **Narrate** | Provider (ElevenLabs / xAI Grok), API key (+ Verify), ElevenLabs model | Prices shown are estimates (December 2026). The xAI key falls back to the summary key when the summary also uses xAI. v4/v3 follow delivery hints such as *whispers*; Flash costs half and ignores them. |
| **Appearance** | Theme (System / Light / Dark), interface language | Applied immediately. Shortcut list is shown here. |
| **About** | Version, update check, move settings (export / import), credits | The update check is off until you agree; the switch and *Check now* apply immediately, without Save. Import saves at once. |

LLM sampling is fixed internally (temperature 0.3, generous token limit) and Whisper thread count is auto-detected — these are not settings.

### Model selection

Pick a preset in the dropdown (sizes shown). A ✓ means the model is already cached. Presets without ✓ download before transcription. Choose **Custom path…** to browse or paste an absolute path to a `.bin` / `.gguf` file. **Clear cache** deletes files under `~/.cache/voxmd/whisper/`.

### Output Markdown layout

```markdown
# Title (from audio tags or episode title)

- Podcast: Feed title          ← metadata block (optional)
- Episode: Episode title
- Published: 2026-06-01
- Link: https://…

## Summary in One Sentence     ← LLM summary sections (optional)
…

## Transcript                  ← raw Whisper transcript (optional)

[HH:MM:SS] Utterance text.
[HH:MM:SS] **Speaker 1:** …   ← when speaker labels are on
```

Each section is controlled by the **output chips** above the queue. Transcript lines are the Whisper output with `[HH:MM:SS]` timestamps (and optional speaker names); the summary quotes reference those timestamps.

## Supported Platforms & Formats

| Platform | CI / release binaries | Local build |
|----------|------------------------|-------------|
| Linux    | ✅ tested on Ubuntu runner | ✅ |
| Windows  | ✅ | ✅ |

Audio formats: MP3, MP2, M4A, MP4, WAV, OGG, FLAC, WebM, OPUS, MKA, MKV, AIFF, CAF.

## Development & Build

Prerequisites: **Rust stable**, **Node LTS**, system packages for [Tauri v2](https://v2.tauri.app/start/prerequisites/).

**Linux additionally requires:**

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf clang libclang-dev llvm-dev cmake pkg-config \
  libasound2-dev libdbus-1-dev libssl-dev g++
```

```bash
git clone https://github.com/fly2nbc-oss/VoxMD.git
cd VoxMD
npm install
npm run tauri dev
```

**Production build (CPU, default feature set):**

```bash
npm run tauri build
```

**With Vulkan / GPU Whisper** (Vulkan SDK or headers required on the build machine). The normal `tauri build` / `tauri dev` is CPU-only; use:

```bash
npm run tauri:vulkan
# or for development:
bash scripts/ensure-vulkan-sdk.sh && npx tauri dev --features gpu-vulkan
```

Vulkan-enabled binaries do not hard-depend on `libvulkan` at load time (link stub + runtime `dlopen`). Without a loader they still start and run Whisper on CPU.

## Releases

Tags matching `v*` trigger [.github/workflows/tauri-release.yml](.github/workflows/tauri-release.yml), which builds **Linux** and **Windows** packages and attaches checksum files:

| Artifact | Description |
|----------|-------------|
| `SHA256SUMS-linux.txt` | Hashes for the `.deb` and the `.AppImage` |
| `SHA256SUMS-windows.txt` | Hashes for the NSIS setup and the portable `VoxMD.exe` |

VoxMD does **not** ship an in-app updater. With the [update check](#privacy) switched on it only *names* a newer version and links to its release page; you download it from GitHub Releases yourself and check it against the SHA-256 sums above. (The mono-repo convention of publishing a Tauri `latest.json` / updater manifest does not apply here.)

## Privacy

VoxMD works on your computer. Your audio, transcripts and settings never leave it, and there is no telemetry. The only things that touch the network are the ones you set up or ask for:

- **Update check, only if you agree:** the first time the window stands still VoxMD asks whether it may look for a new version; until you say yes it never does. Then it asks GitHub once a day which release is the latest — one request to `github.com/fly2nbc-oss/VoxMD/releases/latest`, whose redirect names the version, read from the `Location` header alone. Nothing about you, your computer or your files is sent; the request says only that it comes from "VoxMD". GitHub sees your IP address, as with any website. A newer version is only named; nothing is downloaded or installed. *Settings ▸ About* turns it on or off and checks on demand.
- **Downloads you trigger:** Whisper models (Hugging Face), the speaker models and ONNX Runtime (on the first run with speaker labels), podcast feeds and episodes — only when you start them.
- **The LLM you configure:** with an API key (or a local server such as Ollama), the transcript goes to *that* endpoint for the summary, **Improve** and **Translate**. Without a key nothing is sent.
- **Cloud transcription, only if you pick it:** with the engine set to ElevenLabs Scribe or xAI Grok, each audio file of a batch is uploaded to that provider for transcription. The default engine is local Whisper, and dictation never leaves the computer.
- **Narration, only when you start it:** in the Narrate mode the text you open is sent to the voice provider you chose (ElevenLabs or xAI), and the voice list and samples are fetched from it. With AI directions, the text also goes to your summary LLM. Dictation never uses these services; transcription only with a cloud engine (above).
- **API keys stay in the system keychain:** the summary, ElevenLabs and xAI keys are kept in the operating system's credential store — Windows Credential Manager, or on Linux the Secret Service (GNOME Keyring, KWallet from 5.97, KeePassXC). On a Linux session without one, they stay in the settings file (`voxmd-settings.json`, plain text) as before, and *Settings* says so under each key field. Keys from an older version move into the keychain on the first start.
- **Settings export, only when you make one:** *Settings ▸ About ▸ Move settings* writes all settings to a `.voxmd-settings` file of your choice, with the API keys if you tick them. With a password the file is encrypted (Argon2id + XChaCha20-Poly1305); without one the keys are in it as plain text, and the dialog says so. Nothing is uploaded; you carry the file yourself.
- **Links you click:** the repository and the credits in *Settings ▸ About* open in your browser only on a click.

## Troubleshooting

- **Summary missing from the output** — no API key, or the Summary chip is off: the summary is skipped. Enter a key in Settings and enable Summary.
- **Feed loads no episodes** — VoxMD only lists entries with an audio enclosure (`<enclosure>` / media content with an `audio/*` MIME type or audio file extension). Many hosts truncate RSS to ~100 recent episodes.
- **A file is skipped with "exists"** — the target `.md` already exists; delete or rename it to re-process.
- **No audio in the podcast folder** — press **Start** first (download happens during processing). If the trash toggle is active (red), audio is removed after a successful export; Markdown stays.
- **GPU checkbox greyed out** — binary without `gpu-vulkan`, or Vulkan loader missing at runtime. The app still starts and runs on CPU.
- **AppImage window opens but stays blank (1.0.6 and earlier)** — the bundled Wayland libraries were older than the host's, so the system's Mesa EGL could not load and WebKit gave up rendering (`Could not create default EGL display: EGL_BAD_PARAMETER`). It hit rolling distributions in particular: Arch, Manjaro, Fedora 41+, openSUSE Tumbleweed. Fixed in 1.0.7. On an older AppImage, run it as `LD_PRELOAD=/usr/lib/libwayland-client.so.0 ./VoxMD_*.AppImage`.
- **Linux AppImage fails to build** — bundling requires `linuxdeploy`; the `.deb` is unaffected.

## Roadmap & Known Issues

- Whisper does not expose fine-grained percentage progress to the UI; stages **Download** / **Whisper** / **Speakers** / **LLM** still indicate where time is spent.
- No hard cancellation of an in-flight local job (status updates until the pipeline finishes); episode downloads finish before a cancel takes effect. A cloud transcription is cancelled mid-file. Dictation stop waits for the current Whisper chunk.
- Linux AppImage bundling may fail if `linuxdeploy` is missing on the runner or developer machine.
- Prevent-sleep can be ignored on Windows Modern Standby (especially on battery); a failure is logged and the batch continues.
- `.mov` / `.avi` / `.wmv` / `.mpeg` are not accepted: Symphonia cannot demux them.
- Narration and cloud transcription have not yet been tested against the live ElevenLabs and xAI APIs with real keys; prices in the cost estimate are fixed in the app (December 2026).

## Contributing

See [CONTRIBUTING.md](./CONTRIBUTING.md).

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](./LICENSE).
