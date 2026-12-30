# Messages (read this first)

Types: `web/src/lib/protocol.ts`. Details/lifecycle: `protocol.md`. Every state-changing request → exactly one `view` (or `error`).

| Dir | Name | Purpose | Key fields |
|---|---|---|---|
| M→W | `init` | First message to each new worker; replays saved choices | `protocol`, `choices{tz,hideNames,me[],dateOrder[],matches[]}`, `quarantine: FileId[]` |
| M→W | `addFiles` | Register + parse dropped files (File handles, structured-cloned) | `files: {fileId, file, sample:null}[]` |
| M→W | `loadSample` | Generate sample variants in wasm and parse them via the same path | `variants: SampleVariant[]` (demo: `DEMO_SAMPLE`) |
| M→W | `setTimezone` | Change analysis tz (re-parses WhatsApp only) | `tz` (IANA) |
| M→W | `setHideNames` | Swap all names for stable fake ones in the view | `on` |
| M→W | `setMe` | "Which one is you?" for a WhatsApp chat | `threadKey`, `personKey \| null` |
| M→W | `setDateOrder` | Day/month order for an ambiguous WhatsApp file | `fileId`, `order: 'dmy'\|'mdy'` |
| M→W | `setMatch` | Confirm/reject/clear a suggested cross-app person match | `a`, `b`, `decision` |
| M→W | `probe` | Check each File is still readable (deleted-from-disk) | — |
| M→W | `wipe` | Zero engine + wasm memory before termination | — |
| main only | cancel | Terminate + rebuild without the in-flight batch | — |
| main only | remove export | Terminate + rebuild without `exports[i].fileIds`, prune stale choices | — |
| W→M | `ready` | Wasm initialised | `protocol`, `engine` |
| W→M | `progress` | Throttled (≤10/s) import progress for the overlay | `phase`, `filesDone/Total`, `bytesDone/Total`, `currentFileId` |
| W→M | `view` | Full deterministic `ViewModel` after every change | `view` |
| W→M | `probeResult` | Files that can no longer be read | `missing: FileId[]` |
| W→M | `error` | Protocol/engine failure; never content | `code`, `fileId`, `fileType`, `recordIndex` |
| W→M | `wiped` | Engine zeroed; main may terminate | — |

Per-file parse problems are not `error`s: they appear in `view.coverage.skipped` / `notices`.
