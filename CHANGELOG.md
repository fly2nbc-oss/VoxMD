# Changelog

All notable changes to this project are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.0.0/), versioning follows [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

## [1.3.1] - 2026-12-23

### Added

- **A narration that stops early says why, and what to do.** The reason stays on the page until you dismiss it: used-up limit of the API key, too few credits, rejected key, provider busy, no connection. It also shows how many parts are finished; *Continue* goes on from there without paying for them again, and *Save finished part as MP3* joins the finished beginning into a file of its own.

### Changed

- **Dependencies updated.** `cpal` 0.18 (microphone capture), `lofty` 0.26 (audio tags), `async-openai` 0.43 and `lucide-react` 1.93. Dictation now also accepts microphones that deliver 24-bit samples, and a short audio dropout no longer ends it. Saved microphone choices stay valid.

## [1.3.0] - 2026-12-23

### Added

- **Move your settings to another computer.** *Settings ▸ About* exports every setting — provider, models, languages, output switches, recent feeds, theme and, if you want, the API keys — to one `.voxmd-settings` file, and imports it on the other machine, where it is saved at once (keys straight into the keychain). Give a password and the file is encrypted (Argon2id, XChaCha20-Poly1305); leave it out and a warning says the keys are in plain text. A file exported without keys keeps the keys already on the importing computer.

- **Transcription in the cloud, if you want it.** *Settings ▸ Transcription* now has an engine choice: local Whisper (default), ElevenLabs Scribe v3 or xAI Grok. A cloud engine needs no model download and no GPU, labels speakers itself and can be cancelled mid-file; the audio is uploaded to the provider. Dictation stays local.

- **Narrate mode (Vertonen): text back to speech.** A third mode turns a text or a VoxMD transcript into one MP3. An LLM (your summary provider) first works out who speaks which passage and how — or, without one, the text is split per paragraph and per labelled speaker. These stage directions are saved next to the text and can be edited before anything is spoken. Speech comes from ElevenLabs (v4, v3, Multilingual v2, Flash) or xAI Grok, with one voice for everyone or one per speaker, a sample button per voice and a cost estimate before you start. Pauses are real silence in the file; finished parts are cached, so a cancelled or failed run picks up where it stopped.

### Security

- **Dependencies updated, `cargo audit` and `npm audit` clean again.** `serde_json` 1.0.157 (stack overflow on deeply nested input, skipped `RawValue` validation, non-UTF-8 error text), `tokio` 1.54.2 (race in `time::Interval`), `url` 2.5.9 (stack overflow on nested `blob:` URLs), `cookie` 0.18.4 (repeated nonces after `fork`); yanked `serde`, `pin-project-lite` and `async-executor` releases replaced. On the npm side `cross-spawn` (critical) and `minimatch` (moderate), both only in the build and lint tooling. Remaining audit warnings are unmaintained or unsound crates pulled in by Tauri/GTK (`glib` 0.18, `chrono`, `paste`, `proc-macro-error`, `zvariant`), which have no fixed version to move to.

- **API keys moved into the system keychain.** The summary, ElevenLabs and xAI keys are no longer written in plain text to `voxmd-settings.json` but kept in Windows Credential Manager or, on Linux, the Secret Service (GNOME Keyring, KWallet from 5.97, KeePassXC). Keys saved by an earlier version are moved there on the first start and only then removed from the file. Where there is no keychain (a Linux session without a Secret Service), the keys stay in the file as before; a line under each key field in *Settings* says which applies.

### Changed

- **Narration handles texts of several hours.** Stage directions are made in parts of 8,000 characters; each finished part is kept next to the text, so stopping (new *Cancel* button) or a failure resumes where it left off. A part the AI cannot direct — broken JSON or more than a fifth of the text missing, after three tries — is split plainly instead of failing the whole text, and the page says how many. Speaking runs up to three requests at once, retries rate limits, timeouts, server and network errors up to six times with growing waits, and writes the MP3 straight to disk instead of holding hours of audio in memory. The editor shows 50 segments per page, and both steps show the time left.

- **Model lists show only the newest versions.** The summary model picker filters the provider's own list (`/models`) to the newest version of each model family — no dated snapshots, no older generations; a checkbox shows the rest, and local servers (Ollama, LM Studio) are never filtered. The ElevenLabs model picker now loads the account's model list from the API (falling back to the built-in list without a key), and audio tags work for any Eleven v3 or later, so a new model needs no app update.

- **Links to the key pages.** Under the API key fields of Summary, Transcription and Narrate, a link opens the provider's page for creating a key (DeepSeek, OpenRouter, OpenAI, Anthropic, Google, Mistral, Groq, xAI, Together, ElevenLabs), or the setup page for Ollama and LM Studio.

- **New app icon in the new colours.** The sound wave now carries the three mode colours (blue, orange, violet) on the same near-black tile as the logo in the sidebar, the speech bubble says *MD* in the accent blue, and the name is gone from the icon, where it was unreadable at taskbar size. The source is `src-tauri/icons/icon.svg`.

- **Design follows UI design system v2.1.** VoxMD is its reference implementation: the "Klar" palette, mode colours and the new components are now written down there. Two contrast fixes came out of it — field borders in light mode (3.1:1 on the window background, was 2.9:1) and the primary button under the pointer in dark mode, which now gets darker instead of lighter (white text 6.2:1, was 4.3:1). Corner radii and font weights use only the system's values.

- **New look: a sidebar with the three modes and a page per mode.** Each mode has its own colour (blue, orange, violet). The running files appear as cards above the queue — one per stage — instead of the bar across the top; the queue shows the podcast or file name with its source underneath. The output switches became labelled chips, Speakers among them.

- **Download, transcription and summary now work independently.** Each takes the next file as soon as it is free: while one episode is summarised, the next is transcribed and the one after that is downloaded. Before, a podcast download held up Whisper. A file waiting between two steps shows *Downloaded* or *Transcribed*.

### Fixed

- **Settings ▸ Transcription no longer jumps when the engine is switched.** The API key of a cloud engine takes the place of the Whisper model, and everything else keeps its position. GPU, sleep and downloaded models moved to a page of their own, *System*.

- **The Markdown file of a local recording has the same name as the audio file.** It was named after the title tag, so `Book - Part 1.mp3` with the title "Part 1" became `Part 1.md`. A file already transcribed under the old name is still skipped.

- **Provider, API key and model can always be edited.** The fields under *Settings ▸ Summary (LLM)* were locked while the Summary output was off, and that switch cannot be changed during a run, so the key was out of reach. Dictation and Narrate use the same key. Changes apply from the next run.

- **Recordings with MPEG Layer II audio are read.** Some voice recorders write MP2 into files named `.mp3`; these failed with "unsupported audio codec". Files ending in `.mp2` can be added as well.

- **"The model returned an empty response" no longer fails a file on the first try.** Reasoning models (the default DeepSeek model among them) can spend the whole output budget thinking and return no text, which hit the short map-reduce part calls of long episodes most. An empty reply is now retried once; when the provider says the budget ran out (`finish_reason: length`) the retry gets four times the budget. If it still fails, the error names the reason (budget, content filter, tool call).

## [1.2.2] - 2026-10-20

### Security

- **Dependencies brought up to date, and `cargo audit` is clean again.** `rustls` 0.23.46 fixes four advisories (TLS 1.3 handshake handling, a key-exchange downgrade, secrets in `Debug` output, certificate decompression) that affected every download and the LLM connection; `zip` 9 fixes three extraction advisories (VoxMD only ever reads one member into memory, so it was not exploitable here); `quinn-proto` 0.11.19 fixes five QUIC advisories (whether VoxMD's HTTPS downloads reach that code was not checked). Tauri, its plugins and the matching npm packages move together to 2.12 (the Tauri CLI refuses a minor-version mismatch between crate and package). `ort` stays at `=2.0.0-rc.10`. `npm audit` is clean too (Vitest 4).

## [1.2.1] - 2026-10-20

### Changed

- **Speaker labels follow short replies of two seconds and more.** Besides the long stretches, every second of single-speaker speech is now compared on its own with the speakers' voices, so a reply that the longer stretch around it used to swallow gets its own turn. Replies of about a second or less ("Ja", "Genau") are still too short for the voice model and stay with the speaker around them. Diarization takes longer: about two minutes for a 50-minute episode instead of one.

## [1.2.0] - 2026-10-19

Includes everything listed under 1.1.0, which was never tagged.

### Added

- **Update check, only if you agree** – the first time the window stands still, VoxMD asks once whether it may look for a new version; until you say yes it never does. Then it asks GitHub once a day which release is the latest: one request whose redirect names the version (only the `Location` header is read; no API, no body), User-Agent just `VoxMD`, nothing about you or your files is sent. A newer version gets one hint per version – top centre, with a link to its release page; nothing is downloaded or installed. *Settings ▸ About* shows the state, switches the check on or off and has *Check now*. The README has a new *Privacy* section.

### Changed

- **Short replies get their own speaker.** A reply of a few seconds is too short for the speaker model to fingerprint, so it used to disappear into the longer turn around it – on a test episode the guest's three-second greeting at 00:50 read as the host's. Within one analysis window the two speakers are different people, so a short reply now takes the speaker the longer voice did not. On the same episode the first half hour went from 25 to 39 speaker turns; the new ones are the host's short questions.
- **Speaker changes inside a Whisper line are honoured.** Whisper segments run to ten seconds and more, so a short reply used to ride along with the longer turn around it. Lines are now cut at the turn boundaries they contain (text split in proportion to the time, snapped to a word break, pieces under 1.5 s kept whole). Lines without a clear change come out unchanged.
- **A new look, the same VoxMD** – the interface follows version 2.0 of the author's design system: neutral grey dark surfaces instead of blue-grey, bars flush with the window edge and divided by a line (no cards with shadows around them), 32 px for every control, corners and lines on one scale (dialogs 12 px), blue means "on" and no longer "under the pointer", filled buttons use a darker blue so white text reaches 4.5:1, borders of fields reach 3:1, a 2 px focus ring on every control, segment groups and the Queue/Dictation switch as one framed group, icons in 16/20/24/32 px, Noto Sans on Linux.

### Fixed

- **The failure panel above the queue had no styling at all** – it now has a tinted band with the full, untruncated messages.
- **A focused button or icon button picked up the status footer's layout rules** (a stray comma in the stylesheet joined their selectors).

## [1.1.0] - 2026-08-22

### Added

- **OpenRouter** (and a Custom option) next to Deepseek in Settings. Provider choice fills the base URL; OpenRouter lists chat models for a dropdown. **Verify** checks the API key.
- **Speaker labels** after Whisper (`pyannote-rs` / ONNX). Optional; models download into `~/.cache/voxmd/diarize/` on first use. Transcript lines become `[HH:MM:SS] **Speaker N:** …`. A failed diarization keeps the unlabeled transcript. Clustering is offline (average-linkage on CAM++ embeddings); `maxSpeakers` 0 = auto (at most 8), 1–8 = exact count.
- **Dictation mode** (Ctrl+2): live microphone capture with its own Whisper model, silence-based commits, input level meter. **Improve** and **Translate** run on the dictation text when an API key is set; keep or discard the suggestion.
- **Queue persistence**: unfinished entries are stored with settings and restored on launch. Completed exports are not kept.
- **Append while running**: Files, drag-and-drop and Podcast add to a live batch (`append_to_batch`). Overall progress re-reads the growing total.
- **Prevent sleep** during a batch (`keepawake`). Default on; a failure is logged, not fatal.
- **Keyboard shortcuts**: F5, Esc, Ctrl+O, Ctrl+,, Ctrl+1/2. Ignored while typing; open dialogs keep Escape.
- Container formats **MKA, MKV, AIFF/AIF, CAF** (Symphonia). `.mov` / `.avi` / `.wmv` / `.mpeg` stay out.
- **Interface language**: English, German, French, Italian, Spanish, or follow the system. Under Appearance. Messages coming from the transcription backend stay English.
- **Nine more LLM providers**: OpenAI, Anthropic, Google Gemini, Mistral, Groq, xAI, Together AI, Ollama and LM Studio join DeepSeek, OpenRouter and Custom. Each fills its own base URL, and the model dropdown populates from the provider's own catalogue.
- Local model servers (Ollama, LM Studio, any `localhost` endpoint) work **without an API key** — Verify, the model list, Improve/Translate and the summary all accept a blank key there.

### Changed

- **"Free up space" reports the size, not just a count,** and deletes *every* downloaded model — the two ONNX speaker files and the ONNX Runtime library alongside the Whisper weights. A count alone said nothing: two cached models are 0.5 GB or 3 GB depending which two. The row also names the directory the files are in.
- **Queue view reworked.** What the app is working on now sits in its own band above the list — **two entries**, because the pipeline transcribes one file while summarising the previous, which the flat table never showed. The Details column is gone: it repeated the status badge on every waiting row. Entry names are one line instead of wrapping to two, so roughly twice as many fit on screen. The footer counts in words ("99 in der Warteschlange · 1 fertig · 1 fehlgeschlagen") instead of "Overall: 0 / 1 done (MD)", which counted only the running batch and contradicted the queue beside it.
- **Settings reworked around finding things.** The drawer is up to 1024 px wide with a search field that matches translated labels *and* technical keywords ("vulkan" finds the GPU row, "schlussel" finds "Schlüssel"), a rail of four sections — Appearance, Transcription, Summary, Dictation — each showing its current value, a dot on sections carrying an unsaved edit, and a count in the footer. Speakers moved into Transcription; nothing hides behind an "Advanced" disclosure any more. Replaces four sections stacked in a 440 px column.
- **About lives in Settings.** The separate About dialog and its toolbar button are gone; it is the last rail entry, below a divider.
- Keyboard shortcuts are a table instead of one run-on sentence.
- Whisper loop pulls from a process-wide deque instead of a fixed `Vec`, so the batch can grow. Channel capacity remains 1.
- Linux CI/release images install cmake, ALSA, D-Bus, OpenSSL headers and g++ (needed by `pyannote-rs` / `cpal` / `keepawake`).
- `ort` is pinned to `=2.0.0-rc.10` so `pyannote-rs` 0.3.4 compiles (later rcs pull a second `ndarray` and break Send/Sync).
- Summaries cover the full transcript: one LLM call up to ~120k characters, then map-reduce in at most 16 parts. The 50k truncation note is gone.
- Speaker diarization no longer uses pyannote-rs `EmbeddingManager` (which froze each cluster on its first embedding and invented extra speakers).
- Diarization holds sample index ranges instead of copying every speech segment, and pads only the trailing window — roughly 460 MB less peak memory on a two-hour episode.
- Cluster distances use the Lance-Williams recurrence (exact for average linkage) instead of re-summing every raw pair per merge.
- The microphone level meter is emitted from the polling loop instead of the realtime audio callback.
- Commands that touch the filesystem, enumerate devices or join a thread run off the main thread.
- Speaker-model download reports progress like the Whisper model download.
- `job_progress` carries `outputPath`, so the UI no longer recovers the written file by parsing the status text.
- **ONNX Runtime is no longer linked into the binary.** It is downloaded on the first diarized run into `~/.cache/voxmd/diarize/`, beside the two models that use it, with its published SHA-256 verified. The CPU build drops from 39.4 MB to 19.1 MB and the released Vulkan build from 75.9 MB to 55.6 MB; nobody who leaves speaker labels off pays for the runtime any more. Enabling them costs about 40 MB of extra download on Linux (more on Windows and macOS) once.
- Clean builds no longer fetch a 94 MB static onnxruntime archive they never link.

### Fixed

- Two-person interviews were labelled with many speakers because short/noisy first embeddings never updated.
- **Speaker timestamps drifted on long recordings.** The segmentation frame counter ran across the 10 s window boundaries, losing 970 samples (~61 ms) per window — about 22 s over an hour — which shifted every later speaker turn and fed the embedder the wrong audio.
- **Stopping dictation dropped the tail.** The final buffer (up to 25 s) was only transcribed when `STOP` was unset, which a normal stop always sets.
- Leaving dictation mode with Ctrl+1 left the app believing dictation was still running, blocking the batch Start button until restart.
- A file added at the exact moment a batch drained could be acknowledged by `append_to_batch` and then discarded unprocessed.
- Adding files to a running batch could enqueue them twice.
- Cancelling during an episode download or between download and Whisper left the row stuck on its last stage.
- Episodes skipped because their Markdown already exists are no longer restored as "waiting" on every start.
- Summaries of very long transcripts no longer fail outright when a map-reduce part still exceeds the model's context; the part size halves and retries.
- Reasoning models that reject `max_tokens` / `temperature` (reachable via OpenRouter) now get a retry with provider defaults.
- Improve/Translate no longer truncate long dictations at the summary's fixed 8192-token budget.
- Live dictation resampled each 1.2 s chunk with a fresh resampler, putting a filter transient at every chunk boundary.
- The `.deb` now declares `libasound2` and `libdbus-1-3`, which `cpal` and `keepawake` link against.
- Starting a batch and starting dictation could both claim a `WhisperContext` in a narrow window.
- A summary configured against a local model server was skipped in silence, because the check demanded a non-empty API key.
- **Speaker labels were largely wrong.** Three separate faults, each found by measurement: (a) `segmentation-3.0` was run with non-overlapping windows and every turn cut at the boundary, so 62 % of all speaker changes landed on a multiple of ten seconds — chance is 4 % — and a continuous monologue came out as alternating speakers; it now hops by 50 % and matches each window's arbitrary speaker indices onto the previous one, bringing that to 3 %. (b) The clustering distance sat above the band that separates two voices, merging everyone; measuring real embeddings (same voice 0.07–0.18 apart, different voices 0.55–0.67) put it back inside. (c) Overlapped speech was used for clustering, which blends two voices into one anchor. (d) Clustering ran on long stitched runs, which drift across turn changes — about half of them contained both voices, so the clustering grouped blends. Embeddings are now taken per (window, local speaker), which the segmentation model guarantees to be one speaker. Measured against a reference built from the embedder: on one 12-minute two-person episode **87.9 % of transcript lines get the right speaker** against a 63.6 % majority baseline, up from roughly 62 % before this cycle. On a second episode of the same podcast the score equals its baseline exactly, so the feature is **not yet dependable** — it is off by default and documented as such.
- **A row could sit on an active stage forever.** When a batch ended on a backend error, whatever was mid-flight kept showing "Whisper" or "Speakers" — indistinguishable from still working. Every non-terminal row is now settled when `batch_complete` arrives, and the batch error lands in the error panel where it stays readable instead of being truncated in the status line.

## [1.0.8] - 2026-08-03

### Added

- Content-Security-Policy for the webview (`default-src 'self'` plus Tauri IPC/`asset:` allowances).
- Frontend unit tests (Vitest) for queue/job/config helpers; CI and the release verify job run `npm test`.
- Unit tests for Markdown assembly, empty-output guard, `prepare_work_item`, and model-list helpers.
- Status notice when GPU is requested but the Vulkan loader is missing; truncation note in Markdown (and LLM status) when the summary only sees the first ~50k characters of a transcript.

### Changed

- Symphonia features narrowed to the formats VoxMD claims (no longer `all`).
- Release profile uses LTO / single codegen unit / strip; dev builds compile dependencies at `opt-level = 3` so Whisper is usable in `tauri dev`.
- Model cache clear continues after individual delete failures; custom model paths must be `.bin` / `.gguf` (aligned with config validation).
- Documented: no in-app auto-updater (SHA-256 sums only); API keys stored in plaintext in the settings store.

### Removed

- Stale historical `PLAN.md` and unused template `src/assets/react.svg`.

## [1.0.7] - 2026-08-03

### Fixed

- **The AppImage opened a window that stayed blank.** linuxdeploy bundles the build machine's `libwayland-client` — Ubuntu 24.04 ships wayland 1.22 — and the AppDir comes first in the library search path. On any distribution with wayland 1.23 or newer and a current Mesa, the system's EGL vendor library then failed to resolve `wl_fixes_interface`, libglvnd was left without a vendor, `eglInitialize` returned `EGL_BAD_PARAMETER`, and WebKit aborted its renderer with `Could not create default EGL display`. The app looked broken while every part of it was fine, and it hit rolling distributions hardest: Arch, Manjaro, Fedora 41+, openSUSE Tumbleweed. `scripts/fix-appimage-libs.sh` now removes those four bundled libraries and repacks the AppImage, reusing the runtime the original already carries so no unpinned binary is fetched mid-release. The workflows run it before the checksums are computed; CI exercises it on pushes to `main` so a break shows up before a tag. Diagnosed and verified end-to-end on Manjaro with wayland 1.25 and Mesa 26.1.
- Neither `WEBKIT_DISABLE_DMABUF_RENDERER=1` nor `WEBKIT_DISABLE_COMPOSITING_MODE=1` helped, though both are the usual advice for a blank Tauri window — the abort happens before compositing is reached. For an already-downloaded 1.0.6 or earlier AppImage, `LD_PRELOAD=/usr/lib/libwayland-client.so.0` works.

### Changed

- **The `.msi` and `.rpm` bundles are gone**; releases now ship the portable `VoxMD.exe` plus the NSIS setup on Windows, and the `.deb` plus the `.AppImage` on Linux. Measured against the 1.0.6 release, the two dropped bundles cost 49s (WiX) and 53s (rpm) of CI per build round. The AppImage covers every distribution without `.deb` support, which is what the `.rpm` was there for. Anyone deploying the `.msi` by group policy needs the NSIS setup or the portable binary instead.
- **CI no longer stalls the platform builds behind the Vulkan job.** They were gated on it although they need nothing from it, so every build waited for the slowest gate — 9m16s measured, against 3m57s for the lint and test job they actually depend on. Both now run alongside each other, which takes a full run from 24m51s to roughly 19m30s at identical compute.
- **The Rust caches are split by feature set.** `check` compiles without `gpu-vulkan` and the build jobs restored *its* target directory, so they recompiled whisper.cpp with Vulkan from scratch: 9m03s on Linux. The Vulkan job and the builds now share one bucket and the CPU-only job has its own. For comparison, the release workflow's Linux build already benefited from a warm Vulkan cache and took 47s.
- **Pull requests build with `--no-bundle`.** Producing installers costs about 90s on Windows and 125s on Linux and proves nothing a compile and link does not. Pushes to `main` still bundle, so a break in the bundling surfaces before a tag rather than during a release.
- **`cargo-audit` is installed as a prebuilt binary** instead of being compiled from source, which was almost the entire runtime of that job.
- The release workflow builds and uploads as separate steps rather than through `tauri-action`, which does both at once. The AppImage has to be repacked in between, and uploading a bundle that is about to be replaced would leave a broken artifact on the release while the job runs.

### Notes

- The release notes previously listed neither the `.rpm` nor Linux as having a portable build, which made it look as though only Windows had one. The Downloads table now names the portable build and the installers per platform and states the AppImage's glibc floor. The README's Quick Start hedged the AppImage as produced only "when bundled successfully"; it has been in every release since 1.0.3.

## [1.0.6] - 2026-08-03

Dependency maintenance. No intended change in behaviour.

### Changed

- **Every open dependency update is now applied.** Minor and patch updates for cargo, npm and the GitHub Actions came in as-is; the four major bumps needed code changes and are listed below.
- **symphonia 0.5 → 0.6.** The decode path in `audio.rs` was ported to the reworked API: probing returns the format reader directly, audio tracks carry their codec parameters in an `Option<CodecParameters>`, decoders come from `make_audio_decoder`, and end of stream is now an `Ok(None)` packet rather than an unexpected-EOF error. Decoded frames are copied straight into a reused interleaved buffer, which drops the hand-rolled `SampleBuffer` bookkeeping — the streaming, anti-aliased resampling from 1.0.4 is unchanged and still covered by its tests.
- **lofty 0.22 → 0.24.** `Tag::year()` is gone; the year in a Markdown filename now comes from `Tag::date()`, which reads both the recording date and the plain year tag.
- **async-openai 0.24 → 0.41.** The chat-completion types moved under `types::chat`, and every API group is now behind its own feature — only `chat-completion` is enabled, so the other endpoints are no longer compiled in.
- **reqwest 0.12 → 0.13,** required because async-openai 0.41 is built on it. Without this the binary would have linked two HTTP stacks; the summary client also could not have been given its request timeout, since the two versions' `Client` types are unrelated. The `rustls-tls` feature is called `rustls` in 0.13.
- **vite 7 → 8 and @vitejs/plugin-react 4 → 6.** These had to move together: each on its own fails to install against the other's peer range, which is why the individual update PRs could not pass CI. The plugin no longer pulls Babel in, so the frontend dependency tree is smaller.

### Notes

- **TypeScript stays on 5.8.** typescript-eslint pins its TypeScript peer to `>=4.8.4 <6.1.0` on every channel including canary, so TypeScript 7 cannot be installed next to the lint setup. Major TypeScript updates are ignored in `dependabot.yml` until that changes.
- The 1.0.4 entry below never had a tag of its own: it was published as part of `v1.0.5`, so there is no `v1.0.4` release to download. The audio fixes it describes are in every build from 1.0.5 onward.

## [1.0.5] - 2026-08-03

Internal restructuring. No intended change in behaviour, with two small exceptions noted below.

### Changed

- `App.tsx` went from 1557 lines and 28 pieces of state to 510 lines of composition. The UI is now split into components (toolbar, queue table, status bar, settings drawer, podcast dialog, about dialog, error panel, language picker) and hooks (`useTheme`, `useConfigStore`, `useBatchEvents`, `useNativeDrop`), with the pure logic moved to `src/lib/`. The two language settings shared a near-identical block; they now use one component.
- The IPC payload types live in `src/types.ts` alongside the rest of the frontend/backend contract instead of being redeclared.
- Around 30 inline style objects moved into the stylesheet; the handful left are genuinely dynamic (column widths, progress bar width).

### Fixed

- The Whisper model dropdown briefly showed the custom-path field with a preset name in it while the model list was still loading.
- Opening and quickly closing the settings drawer could write state after it had closed.

### Added

- A test asserting that the supported-extension lists in `meta.rs` and the frontend stay identical. They are necessarily duplicated — the backend uses its copy to decide which feed enclosures count as audio — and nothing previously caught them drifting apart.

## [1.0.4] - 2026-08-03

### Fixed

- **Long recordings could exhaust memory.** Audio was fully decoded at its source rate and then resampled into a second complete buffer, so a three-hour 48 kHz episode needed well over 2 GB before transcription even started. Decoding, filtering and resampling now run as a stream and only the 16 kHz result is held. Measured on 20 minutes of 48 kHz stereo, peak memory dropped from roughly 307 MB to 81 MB; for a three-hour episode that is about 2.7 GB down to 0.7 GB.
- **Resampling introduced aliasing, which degraded transcription quality.** Converting to 16 kHz used plain interpolation with no low-pass, so everything above 8 kHz folded back into the speech band — a 12 kHz component landed at 4 kHz, right where speech lives. A 6th-order Butterworth filter now runs before decimation, attenuating that example by more than 30 dB. Audio recorded at 16 kHz is unaffected, and upsampling skips the filter since it cannot alias.
- **Chained streams were decoded incorrectly.** A reset from the demuxer was skipped instead of resetting the decoder, which produces garbage on the chained Ogg files that some feeds serve.
- A per-packet buffer allocation in the decode loop is now reused; a long file decodes into hundreds of thousands of packets.

### Added

- Tests for the audio pipeline, which previously had none: end-to-end decoding of a generated WAV, the anti-aliasing behaviour, resampling in both directions, stereo downmixing, and the error paths.

## [1.0.3] - 2026-08-03

### Security

- **The Windows Vulkan stub loaded `vulkan-1.dll` using the default search order**, which includes the directory of the running executable. Since releases ship a portable `VoxMD.exe` that users typically drop into a folder like Downloads, a `vulkan-1.dll` placed alongside it would have been loaded into the process. It is now resolved from System32 only.
- **Updated `feed-rs` to 2.4, pulling in `quick-xml` 0.41.** The previous version was affected by RUSTSEC-2026-0194 and RUSTSEC-2026-0195 (both rated 7.5): quadratic parsing time on duplicate attribute names, and unbounded allocation for namespace declarations leading to memory exhaustion. VoxMD parses podcast feeds fetched from arbitrary URLs, so this code path handles untrusted input directly.
- Updated `quinn-proto` to 0.11.16 for RUSTSEC-2026-0185 (remote memory exhaustion), and `plist`/`tauri-build` to drop a second affected `quick-xml` copy from the build dependencies. `cargo audit` now reports no vulnerabilities.

### Fixed

- **The Vulkan stub's one-time loader init was unsynchronised.** It used a plain `static int` guard while ggml-vulkan calls in from several threads, so two threads could run the loader concurrently and race on the resolved handles. It now uses `pthread_once` / `InitOnceExecuteOnce`.
- `_GNU_SOURCE` was defined after a libc header in the stub, which made it a no-op.
- **A tag could publish code that was never tested.** The release workflow had no dependency on the lint and test job, so pushing `v*` went straight to building and publishing.
- **The two build jobs raced to create the same GitHub release**, and the checksum files were attached by tag while the bundles were attached by the release the action happened to create — they could land on different releases. The release is now created once as a draft, both platforms upload into it, and it is only published after every platform has produced artifacts.
- **A tag whose number disagreed with the manifests was accepted.** The release now fails immediately unless the tag matches `tauri.conf.json`, `package.json` and `Cargo.toml`.
- The release notes were a fixed template; they are now taken from this changelog.
- The Linux checksum file listed nested build paths while the Windows one listed bare filenames; both now use bare filenames matching the released assets. An empty checksum file is now an error instead of being uploaded.

### Added

- **`rust-toolchain.toml` pins the Rust version** for CI and local checkouts alike. CI floated on `stable` while developers used whatever they had installed, so a lint introduced in 1.97 was invisible on a 1.94 workstation and only appeared as a failed pipeline.
- **ESLint**, wired into the job that was already named "Lint & Test" but only type-checked. Includes the React hooks rules that catch the stale-closure and effect-purity mistakes fixed in 1.0.2.
- **`cargo audit`** as its own CI job.
- **CI now compiles and tests the `gpu-vulkan` feature.** Releases are built with it, but nothing checked that configuration before the slow build jobs, so a break in the Vulkan runtime probe or the loader stub surfaced late.
- **CI asserts that `libvulkan` stays out of `DT_NEEDED`.** The loader stub exists so the app still starts on machines without a Vulkan loader; nothing previously verified that guarantee held.
- `.nvmrc` pins the Node version instead of floating on `lts/*`.

### Changed

- Cargo commands run with `--locked`, so CI cannot silently resolve different dependencies than the committed lockfile.
- All jobs have explicit timeouts. The Windows build compiles whisper.cpp single-threaded, so a hang previously ran until the six-hour default.
- CI declares read-only permissions; only the release jobs that need to write do so.
- Removed the signing secrets from the CI build job. Nothing consumes them — there is no updater plugin configured — so they were exposed on every pull-request build for no benefit.
- Package metadata and the window capability description are in English, matching the rest of the project. The crate description in particular ends up in `.deb` and installer metadata.

### Removed

- The unused Vite/Tauri template favicons in `public/`. The 0.9.8 entry below claims these were deleted, but they were still present and shipped in every build.

## [1.0.2] - 2026-08-03

### Fixed

- **Rows could stay on "Wait" forever**: the queue was seeded *after* the backend had already started reporting, so progress events that arrived in between were discarded — most visibly for episodes skipped as already existing.
- **Unsaved settings were applied and could be persisted by accident**: closing the drawer without saving kept the edits in the live config, so the next run used them and the next toolbar toggle wrote them to disk. In particular "Reset defaults" followed by any toggle silently erased the saved podcast feeds. Closing now discards unsaved edits, and Reset keeps the feed history.
- **Stale settings could overwrite newer ones**: adding a podcast wrote back a config captured before the feed request, discarding anything changed while it ran.
- **A crash in the UI showed a blank window**; there is now an error screen with a reload button.
- **The Cancel indicator flipped back to "Running"** as soon as any further progress arrived, because it was detected by comparing the status text to a literal.
- Previously completed rows were reset to "Wait" when a second batch was started on a subset of the queue.
- The overall tally kept showing a finished batch's numbers after the queue changed.
- An event listener was never removed, and none were removed if the window closed while they were still being registered.
- The file and folder pickers could reject without any feedback, leaving the button apparently dead.
- Starting a batch before the settings finished loading silently used defaults instead of the stored configuration.

### Added

- **Open the result**: finished rows now have buttons to open the generated Markdown file or show it in the file manager. Previously the path was only printed as text.
- **Failed entries are listed** in a dismissible panel instead of scrolling past in the single-line status field.
- **Live transcription percentage** in the Details column, replacing the static "Transcribing…".
- Running state is restored from the backend on startup, so the UI cannot get stuck behind a batch that already finished.

### Changed

- **Dialogs are now real dialogs**: Escape closes them, focus moves into the panel and returns to the trigger afterwards, Tab is trapped inside, and each is labelled for screen readers. Previously Tab walked out into the toolbar underneath, which stayed operable behind the overlay.
- **Keyboard focus is visible**: only text inputs had a focus style, which left the transparent icon buttons with no usable indicator.
- Checkboxes, radio buttons, dropdowns and scrollbars follow the dark theme instead of rendering as light controls on a dark surface.
- The window no longer flashes white on startup in dark mode.
- Status changes are announced to screen readers, and the progress bar exposes its value.
- Status badges are colour-coded by meaning — blue while working, green done, red failed, orange skipped — instead of reusing one colour for both an active and a terminal state.
- Transitions are no longer applied to every element on the page, and `prefers-reduced-motion` is honoured.

## [1.0.1] - 2026-08-03

### Fixed

- **App could wedge until restart**: a panic in the transcription task left the internal processing flag set and emitted no `batch_complete`, so every later Start failed with "Processing is already running." while the UI kept spinning. The flag is now released by a drop guard on every exit path, and exactly one `batch_complete` is always emitted.
- **Podcast episodes could overwrite each other**: episode filenames used only the publication *year*, so a daily show mapped every episode of a year onto one Markdown file and all but the first were silently reported as "skipped (exists)". Names now carry the full `YYYY-MM-DD`. Files written by earlier versions keep their old name and are still recognised, so existing libraries are not re-transcribed.
- **Source audio could be deleted after writing an empty file**: an empty LLM response was treated as a successful empty summary, which with the transcript disabled produced a Markdown file containing nothing but its heading — and then deleted the audio if that option was on. Empty completions are now an error and the source is kept.
- **Truncated audio was transcribed as if complete**: any I/O error during decoding silently ended the decode loop and the partial transcript was written as a success. Only a clean end of stream stops decoding now.
- **Downloads could hang forever**: the Whisper model download had no timeout at all, and the episode download had no read timeout, so a stalled connection blocked the batch with no way out but killing the app. Both now have connect and read timeouts.
- **Incomplete downloads were cached as valid**: a server closing a response early produced a truncated model or episode file that was renamed to its final name and reused on every later run. The transferred size is now verified against `Content-Length`.
- **Cancel had no effect during long operations**: it was only checked between files, so it could not interrupt a running transcription or an in-progress download. Whisper now aborts mid-inference and both download loops stop promptly.
- **Cancel was lost right after Start**: the processing slot is claimed before `start_transcription` returns, so a cancel pressed immediately is no longer discarded.
- **Progress bar never reached 100% when an item failed**: only successful items advanced the counter. Failed items now count as settled.
- **Leftover partial files**: a failed episode download left a `.part` file in the output folder and a failed model download left up to 3 GB of `.tmp` in the cache. Both are cleaned up now.
- Episode and file names derived from feeds or tags are length-capped, stripped of control characters, and no longer collide with Windows device names such as `CON`.

### Added

- Real percentage progress during transcription, replacing the static "Transcribing…" stage.
- Tests for filename derivation from untrusted feed input, including directory-traversal attempts.

### Changed

- The Whisper model download now reports progress once per percent instead of once per chunk, which for a 3 GB model meant hundreds of thousands of UI events.
- Markdown is written on the blocking pool rather than on a runtime worker.
- The locale test no longer mutates process-wide environment variables, which made it order-dependent and prone to failing in CI.

## [1.0.0] - 2026-08-02

### Added

- **Podcast feeds**: toolbar button loads an RSS/Atom feed (`feed-rs`) and queues all episodes with audio enclosures. On Start, audio is downloaded into the chosen output folder (same stem as the Markdown); both files stay there unless the delete-audio toggle is on.
- **Recent podcast feeds** in the podcast dialog (feed URL + output folder, up to 10); click to reuse, trash icon to remove.
- **Queue selection**: checkbox column with select-all and a **Remove** toolbar button. **Start** processes only the selected entries when any are checked (otherwise the full queue).
- **Markdown output toggles** in the toolbar: metadata, summary, and transcript (at least one of summary/transcript required). With the summary disabled, no API key is needed.
- **Appearance**: Light / Dark / System theme in Settings (persisted locally).
- **Transcription language**: Auto-detect or ISO code (same pattern as summary language); default `auto`.
- **Whisper Custom path…**: browse or paste an absolute path to a local `.bin` / `.gguf` model.
- **Drag & drop**: audio files dropped anywhere in the window are added to the queue (same formats as the file picker; unsupported items are ignored with a note).
- New job stage **Download** with percentage progress for podcast episodes.
- Vulkan builds load the Vulkan library at runtime via a stub — missing `libvulkan.so` no longer prevents startup (CPU fallback); `vulkan_status` reports runtime availability.
- `SECURITY.md`, Dependabot config (GitHub Actions, Cargo, npm — weekly, grouped).

### Changed

- **Summary requires an API key**: without one it is skipped silently instead of failing the run (`AppConfig::summary_enabled`); the API fields in Settings are greyed out while the summary is disabled.
- **Delete audio after success** (trash icon in the toolbar): deletes **audio only** after a successful Markdown export (local files and podcast downloads). **Markdown is never deleted.** Default is off (keep audio).
- Theme moved into Settings (**Appearance**); **About** remains a toolbar info icon (separate dialog).
- Settings reorganized into **Summary (LLM)** / **Transcription (Whisper)** / **Appearance** with clearer field explanations.
- Settings **Save** now shows a confirmation state and closes the panel; errors keep it open.
- **Files** and **Podcast** now append to the queue (deduplicated) instead of replacing it.
- Summary prompt rewritten: no speaker labels, quotes cite `[HH:MM:SS]` timestamps, sections are omitted when empty, episode metadata is passed as context, fixed sampling (temperature 0.3).
- Transcript section in the output is the raw Whisper text under `## Transcript` (was the LLM-labelled text under `## Original Transcript`).
- Markdown filenames keep dots in titles (`Path::with_extension` no longer truncates e.g. `Ep. 5 - …`).
- CI: new lint/test gate job (tsc, `cargo fmt`, `clippy -D warnings`, `cargo test`) before the build matrix; concurrency groups cancel superseded runs.

### Removed

- **Speaker detection / labelling** (LLM transcript pass, chunking, format validation, repair pass) — the LLM is now only used for the summary.
- **Transcript chunk size** setting (`transcriptChunkChars`) — obsolete without the transcript LLM pass.
- **Temperature**, **Max tokens**, and **Whisper CPU threads** settings — the summary uses fixed sampling (0.3 / 8192) and Whisper auto-detects threads (cores − 1). Old stored values are dropped on load.
- **Folder** toolbar button and the `collect_audio_in_directory` command (use multi-select in the file picker; `walkdir` dependency dropped).

## [0.9.8] - 2026-05-25

### Fixed

- Config validation: API URL scheme, numeric bounds, local Whisper paths (`.bin`/`.gguf`), non-UTF-8 model path rejection.
- Pipeline: surface source-file deletion failures in job status; reject non-UTF-8 Whisper paths explicitly.
- Frontend: clearer error messages (`toMsg`), guarded numeric settings inputs, warn when model list unavailable.
- Directory scan: canonicalize folder paths before walking.

### Changed

- Remove unused Vite/Tauri template assets in `public/`.

### Removed

- Default `public/` SVG favicons (app icons remain under `src-tauri/icons/`).

## [0.9.7] - 2026-05-24

### Changed

- Repository is **public**; README dynamic release/CI badges work via shields.io.
- Release workflow publishes GitHub releases immediately (`releaseDraft: false`).
- CI: Windows `rust-cache` post-step no longer fails (`cache-targets: false`, `CARGO_TARGET_DIR` set before cache).

### Removed

- **Whisper verbose output** setting.
- `VoxMD.jpg` and `.cursor/plans/` from version control; expanded `.gitignore` for secrets, builds, and local IDE data.

## [0.9.6] - 2026-05-24

### Added

- Settings: **Summary language** — default uses the system locale (`system`); optional fixed ISO 639-1 code (independent of Whisper transcription language).

### Changed

- Windows release: portable executable is published as **`VoxMD.exe`** (no versioned portable filename).

## [0.9.0] - 2026-05-17

### Added

- Tauri v2 desktop shell (Rust backend, React + TypeScript + Vite frontend).
- Local transcription via **whisper.cpp** through `whisper-rs` (no cloud ASR).
- LLM post-processing over an OpenAI-compatible HTTP API: speaker-labelled transcript plus structured summary (`async-openai`).
- Bounded pipeline: concurrent **Whisper** and **LLM** stages with capacity **one** each (`tokio::sync::mpsc` channel buffer = 1).
- Progress events: `job_progress`, `batch_complete`, and `model_download_progress` for Hugging Face GGUF downloads.
- Automatic Whisper GGUF resolution: preset names download into `~/.cache/voxmd/whisper/`; settings dropdown lists presets, sizes, cache markers, and **Clear cache**.
- Supported containers/codecs: MP3, M4A, MP4, WAV, OGG, FLAC, WebM, OPUS (Symphonia decode).
- Persistent configuration via `@tauri-apps/plugin-store` (API URL/key/model, chunk sizes, Whisper options, delete-after-success).
- Optional GPU inference path via Cargo feature **`gpu-vulkan`** (Vulkan toolchain/SDK required at link time).
- GitHub Actions **CI** workflow (`ci.yml`) on `main` / pull requests (Linux + Windows builds).
- GitHub Actions **release** workflow (`tauri-release.yml`) on `v*` tags (Linux + Windows artifacts, per-platform SHA256 checksum files).

### Changed

- English UI copy; unified compact **app bar**; job table columns **File**, **Status**, **Details** (blue badge styling for LLM stage).
- Default configuration aligned with external scripting conventions (Deepseek defaults, `turbo` Whisper preset, delete-after-success enabled).
- README / docs describe CI scope (Linux and Windows builds).

### Fixed

- LLM transcript chunks: split raw text on Whisper timestamp lines when possible; carry trailing labelled lines into the next chunk for speaker consistency; validate `[HH:MM:SS] **Label:**` lines and monotonic timestamps per chunk; automatic single retry with repair prompt before failing the job.
- Packaging hygiene: RGBA icons for Tauri bundle; CI and releases target **Linux and Windows**.
