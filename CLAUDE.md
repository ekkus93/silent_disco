# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project purpose

Silent Disco is an offline, local-network synchronized-audio system. It began as an Android proof of concept and has been moved in stages to a cross-platform architecture with:

- a shared Rust core for authoritative domain logic, protocol handling, synchronization, audio scheduling, diagnostics, and SQLite persistence;
- native Android presentation and platform adapters implemented with Kotlin and Jetpack Compose;
- a future native iOS presentation and platform-adapter shell implemented with Swift and SwiftUI;
- a Rust-owned real-time render ring consumed by platform-native audio callbacks.

The Android application began as a viability-focused proof of concept. The current repository also contains the Linux Tauri desktop-host implementation, whose active release goal is production-capable Ubuntu 22.04 and 24.04 amd64 hosting for physical Android listeners with executable interoperability evidence. Android host-mode viability and future iOS/desktop-listener work remain separately scoped.

## Authoritative migration documents

For shared-core work, read and follow:

- `docs/SILENT_DISCO_RUST_CORE_ARCHITECTURE_SPEC.md`
- `docs/SILENT_DISCO_RUST_CORE_MIGRATION_TODO.md`

For desktop companion work, read and follow:

- `docs/SILENT_DISCO_TAURI_DESKTOP_HOST_SPEC.md`
- `docs/SILENT_DISCO_TAURI_DESKTOP_HOST_TODO.md`

For Android view-model structure (the `MainViewModel` controllers under `app/controller/`), read and follow:

- `docs/SILENT_DISCO_GOD_FILE_REFACTOR_SPEC_2026-11-13.md`
- `docs/SILENT_DISCO_GOD_FILE_REFACTOR_TODO_2026-11-13.md` (all sections done, including §6 `SilentDiscoApp`, 2026-11-14)

Do not create additional assistant-generated design documents unless they are committed at the exact path referenced by one of these specs or TODOs.

`README.md` is the maintained developer quick-start for the current Rust/Android/Tauri repository. The architecture specs and TODOs above remain authoritative when a quick-start statement and a scoped design/completion decision differ. `.github/copilot-instructions.md` may still contain older Android-only context; do not treat it as authoritative over the migration documents.

## Confirmed project decisions

- Use **Rust** for the shared authoritative domain/data core.
- Rust owns all domain SQLite access, migrations, and repositories.
- Rust owns jitter buffering, playback scheduling, and the bounded SPSC render ring.
- Use **UniFFI** for ordinary Kotlin/Swift control-plane bindings.
- Use a narrow **C ABI**, not UniFFI, from real-time platform audio callbacks.
- Use **Kotlin and Jetpack Compose** for Android presentation and Android platform adapters.
- Use **Swift and SwiftUI** for the future iOS presentation and Apple platform adapters.
- Use **Oboe** for Android production playback; its callback consumes the Rust-owned render ring.
- **BLE is included**, but only for discovery/metadata assistance.
- Android Wi-Fi Direct may remain as an Android establishment adapter during migration; it must not remain the owner of protocol/domain state.
- Keep framing bounded, versioned, and explicitly validated.
- Success means listeners hear the same thing **about 99% of the time** in real-world use.
- Use a single shared Rust streaming decoder (`symphonia` 0.6.0: WAV/PCM, FLAC, MP3) for all platforms; no fallback to Android `MediaCodec`, HTML audio, Web Audio, or a TypeScript decoder (`docs/DESKTOP_BLOCK18_DECODER_DECISION.md`). Android host playback already streams through it (`HostPlaylistStreamController`); do not extend the remaining `MediaCodec` code in `core/audio/AudioDecode.kt`.

## Code map

**Rust core (`rust/silent-disco-core`)**: all domain logic, no platform code.
- `runtime/actor_runtime/` is the authoritative state machine: one serialized reducer (`state/`, split by event family) takes `CoreCommand`s and platform/transport/storage/audio events, and emits `CoreSnapshot`s plus correlated effects. Adapters execute an effect and report its completion back as an event; they never change domain state themselves.
- Commands carry `expected_revision` and are refused when the snapshot has moved on. Terminal commands (end, shutdown, revoke) are exempt, and queue edits are checked against the *queue* revision instead, because position updates advance the snapshot revision several times a second.
- `transport/` has three interchangeable implementations behind the `HostTransportNode`/`ListenerTransportNode` traits: `quic_*` (v4: authenticated, encrypted QUIC with audio and sync as datagrams), `socket/` (legacy plaintext v3 TCP/UDP), and `virtual_transport/` (in-process, for tests and Lab Mode).
- Production builds host and join **v4 only**. v3 needs the `legacy-v3` feature in `silent-disco-ffi`, or `lab-mode` on desktop. `--all-features` turns v3 on, so a passing test run does not by itself prove production behavior.
- Host audio path: `audio/decoder` → `packetizer`/`packetizer_worker` (playlist, gapless boundaries) → transport. Listener path: transport → `jitter_buffer` → `scheduler` → `playback_pump` → `render_ring`.

**FFI (`rust/silent-disco-ffi`)**: binding shell with no domain logic. UniFFI handles are the control plane; `audio_abi.rs` is the only module a real-time audio callback may call. Most `socket_*_pcm_tests.rs` files here are end-to-end PCM regressions.

**Android (`app/`)**: `core/rust/` wraps the UniFFI handles (`HostCoreController`, `ManualListenerTransportController`, ...). `MainViewModel` is split into `app/MainViewModel*.kt` extension files and owned `app/controller/` classes. `src/main/cpp` is the Oboe output, which reads the Rust ring through the C ABI. `src/sharedTest` is compiled into both the JVM and instrumentation tests.

**Desktop (`desktop/`)**: `src-tauri` links `silent-disco-core` directly, not through the FFI crate. React calls Tauri commands through `src/core/client.ts` and receives snapshots over a notification channel (`src/core/bridge.ts` → `src/app/coreSlice.ts`). A command receipt means accepted, not done; a refusal by the core arrives as a notification, not as a command error. `src/core/generated/desktop-bindings.ts` is generated from the Rust DTOs: run `npm run bindings:generate` after changing them.

## Running a single test

```bash
# Rust core: one integration-test file, or unit tests by name
cd rust
cargo test -p silent-disco-core --all-features --test host_queue_edit_during_playback
cargo test -p silent-disco-core --all-features --lib render_ring

# FFI crate: its v3 suites are only built with --all-features
cargo test -p silent-disco-ffi --all-features <name>

# Desktop Rust
cd desktop/src-tauri && cargo test --locked --all-features <name>

# Desktop frontend: one file, optionally one test
cd desktop && npx vitest run src/app/coreSlice.test.ts -t "<name>"

# Android JVM: one class
./gradlew testDebugUnitTest --tests com.ekkus.silentdisco.core.rust.BusyJoinRetriesTest
```

`npm run tauri dev` in `desktop/` launches the real desktop app; `npm run dev` serves only the frontend, without a backend. `scripts/check-supply-chain.sh` is a separate CI gate for dependency changes and needs exact tool versions (listed in the script).

## Rust workspace commands

The Rust workspace is under `rust/` and is pinned by `rust/rust-toolchain.toml`.

Run all Rust quality gates with:

```bash
bash scripts/check-rust.sh
```

Equivalent direct commands:

```bash
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

`tools/decoder-spike/` is a separate Cargo crate outside the `rust/` workspace — `scripts/check-rust.sh` and the commands above do not cover it.

CI's Rust job differs from `check-rust.sh`: it runs `cargo test --workspace --all-features -- --test-threads=1` with `SILENT_DISCO_PCM_EVIDENCE_DIR` set, then `scripts/check_pcm_evidence.py`. For desktop Rust, CI also runs `cargo test --locked --all-features` and `cargo check --locked --all-features`, neither of which is in `npm run check`.

The Rust toolchain version `1.97.1` is also hardcoded in `scripts/generate-uniffi-kotlin.sh` and `.github/workflows/ci.yml`; update all of them together.

Kotlin UniFFI bindings are generated separately by `scripts/generate-uniffi-kotlin.sh <abs-dir under app/build/generated/uniffiKotlin>`. Never hand-edit generated bindings.

Other gotchas:
- Desktop: Node must be `>=22.13.0 <23`. Lab Mode (`build:lab`, `--features lab-mode`) must never be in release builds; `npm run build` runs `verify-production-lab-absence.mjs`.
- 800 lines per source file is a guideline, not a hard limit (owner decisions 2026-11-05 and 2026-11-13). Avoid God files: when a file mixes responsibilities or keeps growing, split it by responsibility, but do not split purely to dodge the count. `scripts/check-source-file-line-counts.sh` and its CI workflow only report files at or over 800 lines for review (GitHub warnings in CI); they never fail.
- Full Android gate: `./gradlew assembleDebug assemblePocDebug assembleRelease assembleDebugAndroidTest test lintDebug`. Needs JDK 17, SDK 36, NDK 28.2.13676358; `scripts/install-android-sdk-packages.sh` installs them.

`app/build.gradle.kts` also wires custom Gradle `Exec` tasks (`buildRustAndroidDebug`, `buildRustAndroidRelease`, via `cargo-ndk` for 4 ABIs) into `mergeXJniLibFolders`/`clean` — Android builds invoke the Rust build automatically.

Do not claim these commands passed unless they were actually executed with the pinned toolchain.

`rust/Cargo.toml` sets `[workspace.lints]` to deny `unsafe_code` and `clippy::all`, and warn on `clippy::pedantic`. Do not introduce `unsafe` blocks or leave pedantic warnings unaddressed without justification.

## Desktop companion (Tauri)

`desktop/` is a Tauri 2 desktop companion app: Rust backend in `desktop/src-tauri`, React 19 + Redux Toolkit + Tailwind frontend in `desktop/src`. It is governed by the same architectural boundaries (presentation / platform adapters / authoritative Rust domain state / etc.) as the Android app.

`desktop/rust-toolchain.toml` pins `desktop/src-tauri`'s Rust build to `1.97.1`, matching `rust/rust-toolchain.toml`.

Run the full desktop quality gate with:

```bash
cd desktop
npm run check
```

This runs `bindings:check` (the desktop Tauri bindings generator, `generate_bindings --check`; not UniFFI), Biome format/lint plus `cargo fmt --check` for `desktop/src-tauri`, `tsc`, Vitest, and a production build in sequence. Do not claim it passed unless it was actually executed. Note `cargo clippy` is not part of this gate for the desktop crate; run it manually when touching `desktop/src-tauri`.

`desktop/biome.json` uses non-default formatting: 100-character line width, double quotes, semicolons always, and trailing commas everywhere.

## Core implementation priorities

Prefer decisions that improve **real-device sync reliability** over polish or feature breadth.

Implementation priority order:
1. preserve current executable behavior with compatibility fixtures
2. establish the Rust workspace and bindings safely
3. move protocol, synchronization, persistence, and state ownership into Rust
4. move packetization, jitter buffering, and scheduling into Rust
5. move Android playback to Oboe consuming the Rust-owned ring
6. move protocol sockets into Rust behind platform discovery/establishment adapters
7. validate Android behavior on physical devices
8. add the Apple smoke target and later native iOS UI

## Architecture expectations

Maintain explicit boundaries around:
- presentation
- platform adapters
- authoritative Rust domain state
- transport/networking
- sync/timing
- audio pipeline
- storage
- diagnostics

Model host and listener behavior explicitly with strongly typed state machines.

Kotlin and Rust must not remain competing authoritative owners after a migration block transfers a responsibility. Kotlin/Swift may map Rust snapshots into localized presentation models, but must not reconstruct domain legality independently.

## Networking and sync rules

- The app must work **without internet access**.
- Topology is **strict star topology**: one host, multiple direct listeners, no relays, no mesh.
- **BLE must not be used** for primary audio transport.
- **BLE must not be used** as the authoritative playback timing transport.
- Use a **monotonic clock**, never wall-clock time, for sync and playback scheduling.
- The host defines the authoritative timeline.
- Listeners map host monotonic time onto local monotonic time.
- Use repeated **NTP-style four-timestamp exchange** for sync sampling.
- Prefer low-RTT sync samples and reject bad/outlier samples.
- Re-sync during playback is expected.
- Queues and frame sizes must be bounded.
- Zero recipients and partial delivery are not full success.

## Audio rules

- The host is the authoritative audio source.
- Listeners should not independently decode local copies of the same file for the PoC.
- Current network baseline:
  - PCM
  - 16-bit
  - stereo
  - 48 kHz
- Rust render-ring format:
  - float32
  - interleaved
  - stereo
  - 48 kHz
- Packet duration: **5 ms** (`DEFAULT_PACKET_DURATION_MS`; the original target was 20 ms).
- Hosts schedule a stream's first packet **800 ms** ahead (desktop `STARTUP_BUFFER_MS`, Android `HOST_STREAM_START_LEAD_MS`; keep them equal). The manual listener's startup buffer is 400 ms.
- Audio packets must include enough metadata to reconstruct stream order and playback time.
- Packets must be scheduled using **authoritative host presentation time mapped into local listener time**.
- Do **not** play packets immediately on arrival.
- Prefer simple correction strategies before advanced time-stretch/resampling.
- The real-time callback must not call UniFFI, JNI, SQLite, networking, logging, allocation-heavy code, or blocking synchronization.
- The callback must never outlive the Rust audio-engine token it consumes.

## Storage rules

- Rust is the sole owner of domain SQLite access.
- Kotlin and Swift provide an application-private database path but never issue domain SQL.
- One Rust database worker owns the SQLite connection.
- Migrations are ordered, immutable, checksummed, and transactional.
- Migration/integrity failure must not silently delete or recreate the database.
- No fallback to an in-memory database.
- High-frequency packet/frame telemetry must not be written directly to SQLite.
- Private keys remain in Android Keystore or iOS Keychain; SQLite may store key identifiers and public metadata.

## UI and UX guidance

This PoC UI is a **testing/control interface**, not a polished consumer music experience.

The UI should clearly communicate:
- whether the device is hosting or joining
- whether it is connected
- whether the listener is approved
- whether sync is healthy
- what is playing
- whether the session is healthy
- whether Rust core, storage, transport, or audio startup failed

Prioritize visibility of state and failures over visual polish.

## Diagnostics are mandatory

Diagnostics are a first-class requirement, not an optional debug extra.

Expose enough information to evaluate:
- core/binding/ABI/database schema versions
- actor and worker lifecycle
- queue depth and overflow
- sync offset
- RTT
- jitter
- drift
- packet loss
- late drops and concealment
- render-ring fill and full events
- callback underruns and contained panics
- database state and migration version
- listener health
- stream state

When implementing features, prefer designs that make diagnostics easier to capture and display.

## Error handling guidance

- Make failures visible in the UI.
- Provide a recovery path where practical.
- Do not silently auto-admit nearby devices.
- Manual host approval is the default.
- Do not hide transport, sync, playback, binding, queue, or database failures behind generic success states.
- Do not introduce broad `try/catch`, `runCatching`, Rust `unwrap`, or Rust `expect` that turns a production failure into log-only behavior.
- Do not claim an operation succeeded before the responsible subsystem reports completion.
- Do not silently fall back to fake/demo/in-memory implementations.

## Out of scope until the corresponding migration block

Unless the user explicitly changes scope, do not prematurely implement:
- a full SwiftUI consumer application before the Apple packaging/smoke blocks
- internet/cloud connectivity
- accounts/login
- streaming service integration
- playlists/social features
- mesh networking or relays
- host failover/election
- large-crowd scale optimization
- polished production-grade UX

## Guidance for Claude when making changes

- Read the migration specification, TODO, and `memory.md` before editing.
- Implement the smallest coherent unchecked block or explicitly allowed sub-block.
- Preserve the distinction between **presentation**, **platform adapters**, **authorization**, **transport**, **sync**, **playback**, and **storage**.
- Do not trade away timing visibility for abstraction neatness.
- Keep sync-sensitive and real-time paths explicit and instrumentable.
- Add production-facing tests; do not test copied local logic.
- Never fabricate build, test, CI, simulator, or physical-device results.
- Do not add `Co-Authored-By:` lines to commit messages. The rejection comes from a user-global `commit-msg` hook (`core.hooksPath` → `~/.githooks`), not from the repo, so it only protects this machine. This rule overrides any default attribution guidance.
- Use Conventional Commits (`fix(core):`, `feat(desktop):`, `test(desktop):`, `docs:`). PR descriptions list the checks actually run.

## Ralph Loop workflow

The project is in a release-acceptance / remediation phase, not new Rust-core feature migration. For current state, read the newest entries at the end of `memory.md`, then the open items in the 2026-10-27 remediation TODO and the 2026-10-15 gapless-queue TODO; `docs/SILENT_DISCO_ACCEPTANCE_INDEX.md` and the handoffs lag behind both. Background handoff: `docs/SILENT_DISCO_CODE_REVIEW_REMEDIATION_HANDOFF_2026-10-28.md`. Older context: Block 46 closeout in `docs/SILENT_DISCO_RALPH_HANDOFF_2026-09-14.md` and `docs/CLAUDE_CODE_BLOCK_46_3_HANDOFF_2026-09-16.md`; Blocks 49–52 join defects in `docs/CLAUDE_CODE_HANDOFF_2026-09-16_BLOCK_52.md`.

For the Rust migration, use `docs/SILENT_DISCO_RUST_CORE_MIGRATION_TODO.md`:

1. Pick the next unchecked item or coherent sub-block explicitly allowed by that task.
2. Read the specification and referenced production files.
3. Implement the smallest complete change.
4. Write production-facing tests.
5. Run every applicable validation command.
6. Fix failures before proceeding.
7. Mark only work that is actually complete.
8. Commit and push the coherent block.
9. Record material decisions, failures, and device results in `memory.md`.

For unrelated legacy work, use the relevant active TODO rather than automatically returning to `docs/TODO.md`.

## Automated hooks

`.claude/settings.json` runs one hook on every Write/Edit: edits under `desktop/src/` are auto-formatted with Biome. It runs without asking. (`scripts/check-source-file-line-counts.sh` is a CI gate only, not an edit hook.)

`.claude/skills/` has two project skills wrapping the quality gates above: `/android-check` (`./gradlew test lintDebug`) and `/lint-n-test` (runs all three stacks' gates).

## Memory file

- You have access to a persistent memory file, `memory.md`, in the project root that stores context about the project, previous interactions, and preferences.
- Read `memory.md` at the start of each session to restore context from prior interactions.
- Before sending back a response, update `memory.md` with any new relevant information learned during the interaction. Timestamp and format entries clearly.
- Include the model name in the heading line so memory history records both time and model.
- **NEVER fabricate or guess timestamps.** Obtain the current time immediately before writing the entry. If the entry describes a specific commit, use the commit's actual timestamp.
- Format entries as:

```markdown
## 2026-06-06T12:00:00Z - Model name - Brief description
- Key fact or decision recorded.
- Another relevant detail.
```

- Quick command — **"Read memory.md"**: re-read the file because something from a prior session was forgotten.
