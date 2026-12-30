# Worker protocol (contract)

The TypeScript block at the end is byte-identical to `web/src/lib/protocol.ts` (already written; frontend imports it, never edits it). Rust mirror: `crates/core/src/view.rs` (round-trip test against `crates/core/testdata/view.example.json`). Message one-liners: `messages.md`.

## Lifecycle
1. Main creates a module worker → worker inits wasm synchronously from embedded bytes → posts `ready{protocol, engine}`.
2. Main posts `init{protocol, choices, quarantine}`. Worker builds the tz table for `choices.tz`, creates `Engine`, posts `view` (empty). Protocol mismatch → `error{protocol_mismatch}`.
3. `addFiles` / `loadSample`: worker registers handles, posts `progress` (≤ 10/s, `phase` starting→reading→parsing→analysing), then one `view`.
4. Settings (`setTimezone`, `setHideNames`, `setMe`, `setDateOrder`, `setMatch`): main debounces ~150 ms and also updates its own `Choices` copy; worker applies, posts one `view`. Worker coalesces queued settings (handle all pending messages, compute once via `setTimeout(0)`).
5. `probe` → `probeResult{missing}`; non-empty → main runs remove-export flow for those FileIds.
6. `wipe` → `wiped`; main terminates regardless after 500 ms and `location.replace('/')`.

Requests carry no ids: the worker is strictly sequential and every state-changing request yields exactly one `view` or one `error`. Main ignores events from a worker it has already terminated (generation counter on the main side).

## Main-only operations (no message)
- **Cancel import:** terminate worker; rebuild from files committed before the cancelled batch.
- **Remove export:** terminate; rebuild without `export.fileIds`; then prune `Choices` whose `threadKey`/`personKey`/`fileId` no longer appear in the new view (`prompts.whoIsYou[].threadKey`, `prompts.dateOrder[].fileId`, `matches[]` pairs).
- **Engine crash:** on `error{engine_crashed, fileId}` add `fileId` to `quarantine`, rebuild.

## Ids
- `FileId`: `"f" + hex16(FNV-1a64(utf8(name + "\0" + size + "\0" + lastModified)))` computed on main (BigInt). Same file dropped twice → same id → ignored. Samples: `sampleFileId(v)`.
- `ExportId`, `PersonKey`, `ThreadKey`: worker-made hashes (`crates/core/src/ids.rs`), stable across rebuilds, never contain names.

## Worker JS obligations
- `globalThis.__tellsReadRange(handle, offset, len, dst)`: `FileReaderSync` read of `files[handle].slice(offset, offset+len)` into `dst`; `false` on any exception.
- Throws inside wasm (`RuntimeError`) → `error{engine_crashed, fileId: currentFileId}`; stop processing.
- Never `console.*` data, never post anything not in `WorkerEvent`.
- On `wipe`: `engine.wipe()`, `engine.free()`, `new Uint8Array(memory.buffer).fill(0)`, clear the handle map, post `wiped`.

## Mock worker
Frontend develops against `handoff/arch/view.example.json` (copy at `crates/core/testdata/view.example.json`, the Ines demo after the user confirmed Alex's match and answered two "Which one is you?" prompts). JSON imports widen literal types; type it with `const v = example as unknown as ViewModel` in the mock only, and keep a `satisfies`-checked fixture test in `web/tests/unit`. `prompts.dateOrder` is empty in the demo; to test that prompt, the mock can add `{ fileId: "s-wa-ambiguous", label: "WhatsApp chat with Ana Ribeiro", examples: ["03/04/21", "05/06/21", "11/12/22"], answer: null }`.

## TypeScript (= web/src/lib/protocol.ts)
```ts
// Tells worker protocol and view model. Contract owned by arch (handoff/arch/protocol.md).
// Rust mirror: crates/core/src/view.rs. Change both only via handoff/arch/changes.md.
//
// Rules that the types cannot express:
// - Nothing here ever carries message text. Strings are display names, titles, labels,
//   preformatted numbers, or tokens the user sent >= 5 times (Voice.topWords/topEmoji).
// - All dates are already in the chosen timezone. The UI never does timezone maths and
//   never builds a Date from these strings except to format them.
// - Option<T> in Rust is always serialized as `T | null`. No optional properties.
// - The view is deterministic: same files + same choices => identical JSON.

export const PROTOCOL_VERSION = 1 as const;

// ---------- opaque ids (never contain names) ----------
/** "f" + 16 hex, made on the main thread: FNV-1a 64 of `${name}\0${size}\0${lastModified}`. Sample: "s-" + variant. */
export type FileId = string;
/** "x" + 16 hex: hash of the export's sorted FileIds. */
export type ExportId = string;
/** "p" + 16 hex: hash of (app, canonical identity). Stable across rebuilds. */
export type PersonKey = string;
/** "t" + 16 hex: hash of (channel, thread identity). Never depends on timestamps. */
export type ThreadKey = string;
/** "YYYY-MM-DD" in the chosen timezone. */
export type LocalDate = string;
/** "YYYY-MM" in the chosen timezone. */
export type Month = string;
/** "YYYY-Qn". */
export type Quarter = string;
/** Integer 0..=1000. */
export type Permille = number;
/** Integer seconds. */
export type Seconds = number;

export type App = 'messenger' | 'instagram' | 'whatsapp';
/** Fixed order; ChannelCounts tuples use this order. */
export const CHANNELS = ['messenger', 'messenger_e2ee', 'instagram', 'whatsapp'] as const;
export type Channel = (typeof CHANNELS)[number];
export type ChannelCounts = [number, number, number, number];
export type SourceKind = 'facebook' | 'instagram' | 'messenger_e2ee' | 'whatsapp';
export type DateOrder = 'dmy' | 'mdy';
export type Screen =
  | 'tells' | 'rhythm' | 'people' | 'where' | 'meta' | 'watching' | 'voice' | 'coverage' | 'game';

export const SAMPLE_VARIANTS = [
  'fb-current', 'fb-legacy', 'fb-split', 'fb-e2ee',
  'ig-older', 'ig-2026', 'ig-translated',
  'wa-android-12h-mdy', 'wa-android-24h-dmy', 'wa-iphone', 'wa-group', 'wa-ambiguous',
  'bad-html', 'bad-truncated-json', 'bad-empty', 'bad-wrong-type', 'bad-oversize',
] as const;
export type SampleVariant = (typeof SAMPLE_VARIANTS)[number];
/** What "Try it with sample data" loads: one coherent picture of Ines Duarte. */
export const DEMO_SAMPLE: SampleVariant[] = [
  'fb-current', 'fb-e2ee', 'ig-2026', 'wa-android-12h-mdy', 'wa-iphone', 'wa-group',
];
export const sampleFileId = (v: SampleVariant): FileId => `s-${v}`;

// ---------- user choices (held on the main thread, replayed into every new worker) ----------
export interface MeChoice { threadKey: ThreadKey; personKey: PersonKey | null }
export interface DateOrderChoice { fileId: FileId; order: DateOrder }
export interface MatchChoice { a: PersonKey; b: PersonKey; decision: 'confirm' | 'reject' }
export interface Choices {
  /** IANA name; default Intl.DateTimeFormat().resolvedOptions().timeZone */
  tz: string;
  hideNames: boolean;
  me: MeChoice[];
  dateOrder: DateOrderChoice[];
  /** a < b (string order); at most one entry per pair */
  matches: MatchChoice[];
}

// ---------- main -> worker ----------
export type FileRef =
  | { fileId: FileId; file: File; sample: null }
  | { fileId: FileId; file: null; sample: SampleVariant };

export type Request =
  /** First message to every new worker. quarantine: files that crashed the engine before; recorded as skipped, never read. */
  | { type: 'init'; protocol: typeof PROTOCOL_VERSION; choices: Choices; quarantine: FileId[] }
  | { type: 'addFiles'; files: FileRef[] }
  /** Sugar for addFiles with sample refs (fileId = sampleFileId(v)). */
  | { type: 'loadSample'; variants: SampleVariant[] }
  | { type: 'setTimezone'; tz: string }
  | { type: 'setHideNames'; on: boolean }
  | { type: 'setMe'; threadKey: ThreadKey; personKey: PersonKey | null }
  | { type: 'setDateOrder'; fileId: FileId; order: DateOrder }
  | { type: 'setMatch'; a: PersonKey; b: PersonKey; decision: 'confirm' | 'reject' | 'clear' }
  /** Try to read 1 byte of every File; answers probeResult. Sent on visibilitychange(visible) and focus. */
  | { type: 'probe' }
  /** Zero the engine and all wasm memory, answer 'wiped'. Main terminates the worker either way after 500 ms. */
  | { type: 'wipe' };
// Not messages (done by the main thread alone): cancel = terminate + rebuild without the
// cancelled batch; removeExport = terminate + rebuild without its FileIds.

// ---------- worker -> main ----------
export type ProgressPhase = 'starting' | 'reading' | 'parsing' | 'analysing';
export type ErrorCode =
  | 'protocol_mismatch' | 'bad_request' | 'engine_crashed' | 'out_of_memory' | 'file_unreadable';
export type FileCategory =
  | 'archive' | 'messages' | 'e2ee_messages' | 'whatsapp_chat' | 'posts' | 'comments' | 'likes'
  | 'story_interactions' | 'views' | 'connections' | 'ads' | 'interests' | 'profile' | 'media'
  | 'other';

export type WorkerEvent =
  | { type: 'ready'; protocol: typeof PROTOCOL_VERSION; engine: string }
  /** At most ~10/s. Never names files; currentFileId lets main quarantine a crashing file. */
  | {
      type: 'progress'; phase: ProgressPhase; filesDone: number; filesTotal: number;
      bytesDone: number; bytesTotal: number; currentFileId: FileId | null;
    }
  /** Sent after init (empty view) and after every state-changing request. */
  | { type: 'view'; view: ViewModel }
  | { type: 'probeResult'; missing: FileId[] }
  /** Errors name a file category and record index, never content or names. */
  | {
      type: 'error'; code: ErrorCode; fileId: FileId | null; fileType: FileCategory | null;
      recordIndex: number | null;
    }
  | { type: 'wiped' };

// ---------- view model ----------
export interface DateRange { from: LocalDate; to: LocalDate }

export type DefinitionId =
  | 'activity' | 'conversation' | 'initiation' | 'reply_time' | 'late_night' | 'quiet_stretch'
  | 'pattern_shift' | 'closeness' | 'drift' | 'return' | 'export_end' | 'channel_move'
  | 'meta_interest' | 'meta_unlisted' | 'watching' | 'message_length' | 'emoji_share'
  | 'question_share' | 'double_text' | 'coverage_overlap';
/** Text built in Rust from config.rs so the numbers in definitions match the thresholds. */
export interface Definition { id: DefinitionId; title: string; text: string }

/** Every figure carries its sample size, date range and definition. overlap: the window two compared things both cover. */
export interface Stat { n: number; range: DateRange; definition: DefinitionId; overlap: DateRange | null }

/** Sentence segments, so the UI can style names and numbers. Numbers are preformatted. */
export type Seg =
  | { t: 'text'; v: string }
  | { t: 'num'; v: string }
  | { t: 'person'; v: string; personKey: PersonKey };

export interface Bar { label: string; value: number; highlight: boolean }
export interface MonthValue { month: Month; value: number }
export type ChartUnit = 'count' | 'permille' | 'seconds';
/** Self-contained chart data; the UI also renders each as a table. */
export type Chart =
  | { type: 'bars'; unit: ChartUnit; bars: Bar[] }
  | { type: 'series'; unit: ChartUnit; points: MonthValue[]; marks: { month: Month; label: string }[] }
  | { type: 'split'; unit: ChartUnit; left: Bar; right: Bar }
  | { type: 'channels'; quarters: QuarterChannels[] };

export type FindingKind =
  | 'initiation' | 'reply_gap' | 'channel_move' | 'drift' | 'return' | 'late_night_shift'
  | 'meta_stale' | 'meta_unlisted' | 'peak_hour' | 'voice' | 'watching';
export interface Finding {
  /** Stable: kind + involved keys. */
  id: string;
  kind: FindingKind;
  /** Ranking score; tells[] is sorted by strength desc, then id. */
  strength: Permille;
  sentence: Seg[];
  /** Everyone the finding is about (tests: control/trap keys never appear). */
  personKeys: PersonKey[];
  stat: Stat;
  chart: Chart;
  screen: Screen;
}

export type MissingReason =
  | 'no_messages' | 'no_one_to_one' | 'who_is_you_pending' | 'need_two_channels'
  | 'no_meta_inferences' | 'no_likes_or_follows' | 'no_view_data' | 'no_own_messages';
export interface Missing { reason: MissingReason; needs: SourceKind[] }
export interface Feature<T> { available: boolean; data: T | null; missing: Missing | null }

export interface Heatmap {
  /** cells[weekday 0=Mon..6=Sun][hour 0..23] = count of your own actions */
  cells: number[][];
  max: number;
  n: number;
}
export interface Rhythm {
  heatmap: Heatmap;
  byChannel: { channel: Channel; heatmap: Heatmap }[];
  lateNight: { startHour: number; endHour: number; byYear: { year: number; share: Permille; n: number }[]; stat: Stat };
  /** Longest silences inside covered time, longest first, max 5. */
  quiet: { range: DateRange; days: number }[];
  shifts: { from: Month; to: Month; sentence: Seg[]; points: MonthValue[] }[];
  stat: Stat;
}

export type PersonStatus =
  | 'steady' | 'drifted' | 'returned' | 'export_ended' | 'new' | 'too_little_data';
export interface PersonSummary {
  /** Representative key = smallest member key. */
  personKey: PersonKey;
  memberKeys: PersonKey[];
  name: string;
  channels: Channel[];
  messages: number;
  range: DateRange;
  /** Last date any source holding this person still covers. */
  coveredUntil: LocalDate;
  /** Monthly messages both ways, from range.from to coveredUntil, zero months included. Empty beyond the closeness cap. */
  closeness: MonthValue[];
  initiation: { you: number; them: number; share: Permille | null; stat: Stat };
  reply: { you: Seconds | null; them: Seconds | null; nYou: number; nThem: number; stat: Stat };
  status: PersonStatus;
  statusMonth: Month | null;
}
export interface GroupSummary {
  threadKey: ThreadKey; title: string; channel: Channel; members: number; messages: number;
  yourShare: Permille | null; range: DateRange;
}
export interface People { persons: PersonSummary[]; more: number; groups: GroupSummary[]; stat: Stat }

export interface QuarterChannels { quarter: Quarter; counts: ChannelCounts }
export interface WhereYouTalk {
  overall: QuarterChannels[];
  people: {
    personKey: PersonKey; name: string; quarters: QuarterChannels[];
    moves: { from: Channel; to: Channel; month: Month }[];
  }[];
  stat: Stat;
}

export type InterestStatus = 'backed' | 'stale' | 'unbacked';
export interface AccordingToMeta {
  interests: {
    label: string; source: SourceKind; status: InterestStatus; topic: string | null;
    evidence: number; lastEvidence: Month | null;
  }[];
  /** Topics you liked/followed a lot that Meta's list doesn't mention. */
  unlisted: { topic: string; evidence: number; since: Month }[];
  topics: { topic: string; byYear: { year: number; count: number }[] }[];
  advertisers: { count: number; names: string[] };
  stat: Stat;
}

export interface Watching {
  window: DateRange;
  weeks: { week: LocalDate; viewed: number; engaged: number }[];
  totals: {
    postsViewed: number; videosWatched: number; adsViewed: number;
    likes: number; comments: number; posts: number; messages: number;
  };
  /** Rounded integer; null when you took no action in the window. */
  viewsPerAction: number | null;
  stat: Stat;
}

export interface VoiceRow {
  channel: Channel | 'all';
  messages: number;
  medianLength: number;
  emojiShare: Permille;
  questionShare: Permille;
  doubleTextShare: Permille;
}
export interface Voice {
  rows: VoiceRow[];
  /** Only tokens you sent >= 5 times. Max 12 emoji, 20 words. */
  topEmoji: { token: string; count: number }[];
  topWords: { token: string; count: number }[];
  lengthByYear: { year: number; medianLength: number }[];
  stat: Stat;
}

export type SkipReason =
  | 'html_export' | 'truncated_json' | 'invalid_json' | 'empty' | 'unknown_type' | 'too_large'
  | 'unsupported_compression' | 'encrypted_zip' | 'unreadable' | 'engine_error' | 'unrecognized_shape';
export type NoticeCode =
  | 'html_export' | 'no_e2ee_download' | 'whatsapp_may_be_cut' | 'android_minute_precision'
  | 'timezone_assumed' | 'message_requests_skipped' | 'filtered_threads_skipped'
  | 'unrecognized_whatsapp_lines' | 'short_view_window';
export interface ExportSummary {
  exportId: ExportId;
  source: SourceKind;
  /** Worker-made label, respects Hide names. The UI never shows File.name. */
  label: string;
  /** e.g. 'current' | 'legacy' | 'android_12h' | 'iphone' | 'e2ee' */
  layout: string;
  fileIds: FileId[];
  sample: boolean;
  range: DateRange | null;
  counts: {
    messages: number; threads: number; likes: number; comments: number; posts: number;
    views: number; follows: number; inferences: number;
  };
}
export interface Coverage {
  bySource: { source: SourceKind; spans: { exportId: ExportId; range: DateRange }[]; months: MonthValue[] }[];
  /** read: parsed; skipped: tried and failed (listed below); notUsed: recognised but deliberately not read (e.g. login/IP files); mediaIgnored: never decompressed. */
  files: { read: number; skipped: number; notUsed: number; mediaIgnored: number; bytesRead: number };
  /** path: in-archive path with personal segments replaced, e.g. "messages/inbox/<thread>/message_1.json". */
  skipped: {
    fileId: FileId; path: string | null; category: FileCategory; reason: SkipReason;
    recordIndex: number | null; count: number;
  }[];
  overlaps: { a: SourceKind; b: SourceKind; range: DateRange }[];
  notices: { code: NoticeCode; source: SourceKind | null; count: number | null }[];
}

export interface Prompts {
  /** WhatsApp has no owner. answer null = not answered; that chat is left out of "you" metrics. */
  whoIsYou: {
    threadKey: ThreadKey; label: string;
    participants: { personKey: PersonKey; name: string; messages: number }[];
    suggested: PersonKey | null; answer: PersonKey | null;
  }[];
  /** Only files whose day/month order the whole file could not settle. examples: date tokens only, never text. */
  dateOrder: { fileId: FileId; label: string; examples: string[]; answer: DateOrder | null }[];
}

export interface MatchSuggestion {
  a: PersonKey; b: PersonKey; aName: string; bName: string; aApp: App; bApp: App;
  reason: 'same_name' | 'name_matches_username' | 'similar_name';
  state: 'suggested' | 'confirmed' | 'rejected';
}

export type GameKind =
  | 'texts_first' | 'fastest_reply' | 'late_night_year' | 'top_emoji' | 'busiest_hour' | 'meta_wrong';
export interface GameQuestion {
  id: string; kind: GameKind; prompt: string;
  options: { id: string; label: string }[];
  answer: string;
  reveal: Seg[];
  screen: Screen;
}

export interface ViewModel {
  protocol: typeof PROTOCOL_VERSION;
  state: 'empty' | 'ready';
  /** true when any sample data is loaded: the UI labels everything as fictional. */
  sample: boolean;
  settings: { tz: string; hideNames: boolean };
  owner: { name: string | null };
  range: DateRange | null;
  exports: ExportSummary[];
  prompts: Prompts;
  matches: MatchSuggestion[];
  /** 0..8 findings, strongest first. */
  tells: Finding[];
  rhythm: Feature<Rhythm>;
  people: Feature<People>;
  where: Feature<WhereYouTalk>;
  meta: Feature<AccordingToMeta>;
  watching: Feature<Watching>;
  voice: Feature<Voice>;
  coverage: Coverage;
  game: GameQuestion[];
  definitions: Definition[];
}
```
