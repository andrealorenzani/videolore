# Architecture: the LUT round trip with the LUT generator (planned, 4.1.0)

Part of [Architecture](architecture.md). Requirements: [LUT generator](business-lut-generator.md) (REQ-403 to REQ-405). Decisions: ADR-315 to ADR-317 in [decisions](architecture-decisions.md#planned-in-410-adr-311-to-320). The generator itself: [LUT generator](architecture-lut-generator.md).

## Overview
The editor sends the picture at the playhead to the LUT generator, and the generator sends the LUT back to the clip. The two programs talk through files in a private folder on the same computer. No socket, no network, no shell.

## Components
| Part | Where | Role |
|---|---|---|
| Message | `src/handoff/message.rs` (pure) | JSON `{"v":1,"kind":"picture"or"lut","token":"<16 hex>"}`; file names `<token>.json`, `.png`, `.cube`; limits |
| Inbox | `src/handoff/inbox.rs` | `<cache>/videolore/handoff/<program>/inbox/` (0700); write by temporary file and rename; read by name; removed after use |
| Open state | `src/handoff/lock.rs` | `<cache>/videolore/handoff/<program>.lock` held by a running program (std `try_lock`, all systems) |
| Start | `src/siblings.rs` (reused) | the other program's file in the install folder, one argument: the message path in its own inbox |
| Editor side | `src/app/handoff.rs` | pending sends (token to clip, session only); receipt in the tick; `--handoff` start argument |
| Generator side | `lut-generator/src/handoff.rs` | receives the picture into the main picture; sends the LUT written by the worker |

## Flows
- **Send frame (editor to generator):** Apply LUT popup, "Send frame to LUT generator" → the still of the playhead (preview size, without the clip's own Apply LUT: Q-A2, decided by Andrea) → worker encodes 8-bit PNG → inbox of the generator gets `<token>.png` and `<token>.json` → if the generator's lock is held, done; else if installed, start it with the message path; else a message names it and nothing changes.
- **Send LUT (generator to editor):** "Send LUT to videolore" → the LUT at the chosen size (REQ-398) written as `<token>.cube` into the editor's inbox with its message → if the editor's lock is held, done; else if installed, start `videolore --handoff <message>` (new unsaved project holding the LUT, REQ-405); else a message.
- **Receipt (editor, open):** the tick reads the inbox; the file is read with the LUT limits (256 points, 512 MiB, `lut::parse`), copied to `<user data folder>/videolore/received/generator-<12 hex of sha256>.cube` (permanent, not the cache, so a favourite stays valid), and set as the clip's Apply LUT (the project keeps its own copy, `lut_copies`); one undo step. The token finds the clip; without a pending send the LUT is kept in the Apply LUT favourites with a status line (Q-A3, decided by Andrea).
- **Tokens:** sha256 of process id, time in nanoseconds and a counter, first 16 hex characters. They link a LUT to a clip for the session; they are not secrets.

## Main technical decisions
- **Files and locks, not sockets (ADR-315).** A loopback port needs a firewall prompt and opens a listening port; named pipes differ per system and need unsafe code on Windows (as ADR-182). Files work on all three systems with existing folders and the sibling start of ADR-184.
- **Frame as PNG at preview size (ADR-316).** The LUT is a colour map, so the generator's preview copy (1024 px) is enough; the PNG is lossless and bounded by the generator's picture limits (64 MiB, 16 MP).
- **Receiver copies what it receives (ADR-317).** The editor never reads a path given by the generator; it copies the file into its own folder and keeps the data in the project.
- **Open means locked.** A sender that gets the receiver's lock releases it at once and starts the receiver; a held lock means the receiver is open and reads its inbox on the next tick.

## Non-functional targets (planned, ESTIMATE)
- Frame send: PNG encode of 1920x1080 on the worker; the window stays within 200 ms per frame (GATE).
- LUT receipt: parse and copy of a 33-point LUT well under 1 s (ESTIMATE).

## Security
- A message holds only version, kind and token; file names come from the token with a fixed extension; no path is read from a message.
- A start argument is accepted only if it is a file in the receiver's own inbox (canonical path, name pattern `^[0-9a-f]{16}\.(json|png|cube)$`).
- Limits: message 4 KiB (read_limited); picture as the generator's limits; LUT as the editor's parser.
- The start uses the absolute path of the sibling program, no shell, no message content in the arguments beyond the path.
- Folders 0700; inbox files removed after use or at the next start.

## Tests
- Pure: message schema, name rule (a path separator refused), size limit (4 KiB), token format.
- Files, in a temporary folder: lock held by a test thread means open; inbox write and read; a file outside the inbox refused as a start argument.
- State: pending token to clip; unknown token gives a message and no change; both programs not installed gives a message only.

## Risks
- Both programs start at the same time (the inbox is read at start and on each tick; a duplicate name is ignored).
- A large picture slow to encode (preview size; worker thread).
- The frame sent to the generator leaves out the clip's own Apply LUT (Q-A2, decided by Andrea).
