//! View model and choices: the only data that leaves the worker.
//! Mirror of `web/src/lib/protocol.ts` (the TS file is the contract; keep field-for-field).
//!
//! Serialization rules: structs are camelCase, enums snake_case, `Option` is always
//! written as `null` (never skipped), and every collection is a `Vec` in a defined order
//! (never a map), so the same inputs give byte-identical JSON.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

pub type FileId = String;
pub type ExportId = String;
pub type PersonKey = String;
pub type ThreadKey = String;
/// "YYYY-MM-DD" in the chosen timezone.
pub type LocalDate = String;
/// "YYYY-MM".
pub type Month = String;
/// "YYYY-Qn".
pub type Quarter = String;
/// 0..=1000.
pub type Permille = u16;
pub type Seconds = u32;
/// Order: messenger, messenger_e2ee, instagram, whatsapp (see `Channel::index`).
pub type ChannelCounts = [u32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum App {
    Messenger,
    Instagram,
    Whatsapp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Messenger,
    MessengerE2ee,
    Instagram,
    Whatsapp,
}

impl Channel {
    pub const ALL: [Channel; 4] = [
        Channel::Messenger,
        Channel::MessengerE2ee,
        Channel::Instagram,
        Channel::Whatsapp,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
    /// Identity namespace: encrypted Messenger is still Messenger.
    pub fn app(self) -> App {
        match self {
            Channel::Messenger | Channel::MessengerE2ee => App::Messenger,
            Channel::Instagram => App::Instagram,
            Channel::Whatsapp => App::Whatsapp,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Facebook,
    Instagram,
    MessengerE2ee,
    Whatsapp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateOrder {
    Dmy,
    Mdy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    Tells,
    Rhythm,
    People,
    Where,
    Meta,
    Watching,
    Voice,
    Coverage,
    Game,
}

// ---------- choices (main thread keeps these; replayed into each new worker) ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeChoice {
    pub thread_key: ThreadKey,
    pub person_key: Option<PersonKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DateOrderChoice {
    pub file_id: FileId,
    pub order: DateOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchDecision {
    Confirm,
    Reject,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchChoice {
    pub a: PersonKey,
    pub b: PersonKey,
    pub decision: MatchDecision,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    pub tz: String,
    pub hide_names: bool,
    pub me: Vec<MeChoice>,
    pub date_order: Vec<DateOrderChoice>,
    pub matches: Vec<MatchChoice>,
}

impl Default for Choices {
    fn default() -> Self {
        Choices {
            tz: "UTC".into(),
            hide_names: false,
            me: Vec::new(),
            date_order: Vec::new(),
            matches: Vec::new(),
        }
    }
}

// ---------- shared ----------

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DateRange {
    pub from: LocalDate,
    pub to: LocalDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionId {
    #[default]
    Activity,
    Conversation,
    Initiation,
    ReplyTime,
    LateNight,
    QuietStretch,
    PatternShift,
    Closeness,
    Drift,
    Return,
    ExportEnd,
    ChannelMove,
    MetaInterest,
    MetaUnlisted,
    Watching,
    MessageLength,
    EmojiShare,
    QuestionShare,
    DoubleText,
    CoverageOverlap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub id: DefinitionId,
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub n: u32,
    pub range: DateRange,
    pub definition: DefinitionId,
    pub overlap: Option<DateRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Seg {
    Text { v: String },
    Num { v: String },
    Person { v: String, person_key: PersonKey },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bar {
    pub label: String,
    pub value: i64,
    pub highlight: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthValue {
    pub month: Month,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthMark {
    pub month: Month,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartUnit {
    Count,
    Permille,
    Seconds,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Chart {
    Bars { unit: ChartUnit, bars: Vec<Bar> },
    Series { unit: ChartUnit, points: Vec<MonthValue>, marks: Vec<MonthMark> },
    Split { unit: ChartUnit, left: Bar, right: Bar },
    Channels { quarters: Vec<QuarterChannels> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    Initiation,
    ReplyGap,
    ChannelMove,
    Drift,
    Return,
    LateNightShift,
    MetaStale,
    MetaUnlisted,
    PeakHour,
    Voice,
    Watching,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub kind: FindingKind,
    pub strength: Permille,
    pub sentence: Vec<Seg>,
    pub person_keys: Vec<PersonKey>,
    pub stat: Stat,
    pub chart: Chart,
    pub screen: Screen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingReason {
    NoMessages,
    NoOneToOne,
    WhoIsYouPending,
    NeedTwoChannels,
    NoMetaInferences,
    NoLikesOrFollows,
    NoViewData,
    NoOwnMessages,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub reason: MissingReason,
    pub needs: Vec<SourceKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature<T> {
    pub available: bool,
    pub data: Option<T>,
    pub missing: Option<Missing>,
}

impl<T> Feature<T> {
    pub fn ok(data: T) -> Self {
        Feature { available: true, data: Some(data), missing: None }
    }
    pub fn missing(reason: MissingReason, needs: Vec<SourceKind>) -> Self {
        Feature { available: false, data: None, missing: Some(Missing { reason, needs }) }
    }
}

// ---------- rhythm ----------

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Heatmap {
    /// cells[weekday 0=Mon][hour]
    pub cells: Vec<Vec<u32>>,
    pub max: u32,
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelHeatmap {
    pub channel: Channel,
    pub heatmap: Heatmap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearShare {
    pub year: i32,
    pub share: Permille,
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LateNight {
    pub start_hour: u8,
    pub end_hour: u8,
    pub by_year: Vec<YearShare>,
    pub stat: Stat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuietStretch {
    pub range: DateRange,
    pub days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shift {
    pub from: Month,
    pub to: Month,
    pub sentence: Vec<Seg>,
    pub points: Vec<MonthValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rhythm {
    pub heatmap: Heatmap,
    pub by_channel: Vec<ChannelHeatmap>,
    pub late_night: LateNight,
    pub quiet: Vec<QuietStretch>,
    pub shifts: Vec<Shift>,
    pub stat: Stat,
}

// ---------- people ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonStatus {
    Steady,
    Drifted,
    Returned,
    ExportEnded,
    New,
    TooLittleData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Initiation {
    pub you: u32,
    pub them: u32,
    pub share: Option<Permille>,
    pub stat: Stat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub you: Option<Seconds>,
    pub them: Option<Seconds>,
    pub n_you: u32,
    pub n_them: u32,
    pub stat: Stat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonSummary {
    pub person_key: PersonKey,
    pub member_keys: Vec<PersonKey>,
    pub name: String,
    pub channels: Vec<Channel>,
    pub messages: u32,
    pub range: DateRange,
    pub covered_until: LocalDate,
    pub closeness: Vec<MonthValue>,
    pub initiation: Initiation,
    pub reply: Reply,
    pub status: PersonStatus,
    pub status_month: Option<Month>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupSummary {
    pub thread_key: ThreadKey,
    pub title: String,
    pub channel: Channel,
    pub members: u32,
    pub messages: u32,
    pub your_share: Option<Permille>,
    pub range: DateRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct People {
    pub persons: Vec<PersonSummary>,
    pub more: u32,
    pub groups: Vec<GroupSummary>,
    pub stat: Stat,
}

// ---------- where you talk ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarterChannels {
    pub quarter: Quarter,
    pub counts: ChannelCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelMove {
    pub from: Channel,
    pub to: Channel,
    pub month: Month,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonChannels {
    pub person_key: PersonKey,
    pub name: String,
    pub quarters: Vec<QuarterChannels>,
    pub moves: Vec<ChannelMove>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhereYouTalk {
    pub overall: Vec<QuarterChannels>,
    pub people: Vec<PersonChannels>,
    pub stat: Stat,
}

// ---------- according to Meta ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestStatus {
    Backed,
    Stale,
    Unbacked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterestRow {
    pub label: String,
    pub source: SourceKind,
    pub status: InterestStatus,
    pub topic: Option<String>,
    pub evidence: u32,
    pub last_evidence: Option<Month>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlistedTopic {
    pub topic: String,
    pub evidence: u32,
    pub since: Month,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearCount {
    pub year: i32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicYears {
    pub topic: String,
    pub by_year: Vec<YearCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Advertisers {
    pub count: u32,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccordingToMeta {
    pub interests: Vec<InterestRow>,
    pub unlisted: Vec<UnlistedTopic>,
    pub topics: Vec<TopicYears>,
    pub advertisers: Advertisers,
    pub stat: Stat,
}

// ---------- watching ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchWeek {
    pub week: LocalDate,
    pub viewed: u32,
    pub engaged: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchTotals {
    pub posts_viewed: u32,
    pub videos_watched: u32,
    pub ads_viewed: u32,
    pub likes: u32,
    pub comments: u32,
    pub posts: u32,
    pub messages: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watching {
    pub window: DateRange,
    pub weeks: Vec<WatchWeek>,
    pub totals: WatchTotals,
    pub views_per_action: Option<u32>,
    pub stat: Stat,
}

// ---------- voice ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VoiceChannel {
    Channel(Channel),
    All(AllTag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllTag {
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceRow {
    pub channel: VoiceChannel,
    pub messages: u32,
    pub median_length: u32,
    pub emoji_share: Permille,
    pub question_share: Permille,
    pub double_text_share: Permille,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCount {
    pub token: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearLength {
    pub year: i32,
    pub median_length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub rows: Vec<VoiceRow>,
    pub top_emoji: Vec<TokenCount>,
    pub top_words: Vec<TokenCount>,
    pub length_by_year: Vec<YearLength>,
    pub stat: Stat,
}

// ---------- coverage / what's in here ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileCategory {
    Archive,
    Messages,
    E2eeMessages,
    WhatsappChat,
    Posts,
    Comments,
    Likes,
    StoryInteractions,
    Views,
    Connections,
    Ads,
    Interests,
    Profile,
    Media,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    HtmlExport,
    TruncatedJson,
    InvalidJson,
    Empty,
    UnknownType,
    TooLarge,
    UnsupportedCompression,
    EncryptedZip,
    Unreadable,
    EngineError,
    UnrecognizedShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeCode {
    HtmlExport,
    NoE2eeDownload,
    WhatsappMayBeCut,
    AndroidMinutePrecision,
    TimezoneAssumed,
    MessageRequestsSkipped,
    FilteredThreadsSkipped,
    UnrecognizedWhatsappLines,
    ShortViewWindow,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCounts {
    pub messages: u32,
    pub threads: u32,
    pub likes: u32,
    pub comments: u32,
    pub posts: u32,
    pub views: u32,
    pub follows: u32,
    pub inferences: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary {
    pub export_id: ExportId,
    pub source: SourceKind,
    pub label: String,
    pub layout: String,
    pub file_ids: Vec<FileId>,
    pub sample: bool,
    pub range: Option<DateRange>,
    pub counts: ExportCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub export_id: ExportId,
    pub range: DateRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCoverage {
    pub source: SourceKind,
    pub spans: Vec<Span>,
    pub months: Vec<MonthValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCounts {
    pub read: u32,
    pub skipped: u32,
    /// Recognised but deliberately not read (login/IP/contacts/location files, unused categories).
    pub not_used: u32,
    pub media_ignored: u32,
    /// f64 in JS; fine up to 2^53 bytes.
    pub bytes_read: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFile {
    pub file_id: FileId,
    pub path: Option<String>,
    pub category: FileCategory,
    pub reason: SkipReason,
    pub record_index: Option<u32>,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlap {
    pub a: SourceKind,
    pub b: SourceKind,
    pub range: DateRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub code: NoticeCode,
    pub source: Option<SourceKind>,
    pub count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub by_source: Vec<SourceCoverage>,
    pub files: FileCounts,
    pub skipped: Vec<SkippedFile>,
    pub overlaps: Vec<Overlap>,
    pub notices: Vec<Notice>,
}

// ---------- prompts, matches, game ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    pub person_key: PersonKey,
    pub name: String,
    pub messages: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhoIsYouPrompt {
    pub thread_key: ThreadKey,
    pub label: String,
    pub participants: Vec<Participant>,
    pub suggested: Option<PersonKey>,
    pub answer: Option<PersonKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DateOrderPrompt {
    pub file_id: FileId,
    pub label: String,
    pub examples: Vec<String>,
    pub answer: Option<DateOrder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompts {
    pub who_is_you: Vec<WhoIsYouPrompt>,
    pub date_order: Vec<DateOrderPrompt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchReason {
    SameName,
    NameMatchesUsername,
    SimilarName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchState {
    Suggested,
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchSuggestion {
    pub a: PersonKey,
    pub b: PersonKey,
    pub a_name: String,
    pub b_name: String,
    pub a_app: App,
    pub b_app: App,
    pub reason: MatchReason,
    pub state: MatchState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameKind {
    TextsFirst,
    FastestReply,
    LateNightYear,
    TopEmoji,
    BusiestHour,
    MetaWrong,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameOption {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameQuestion {
    pub id: String,
    pub kind: GameKind,
    pub prompt: String,
    pub options: Vec<GameOption>,
    pub answer: String,
    pub reveal: Vec<Seg>,
    pub screen: Screen,
}

// ---------- the view ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewState {
    #[default]
    Empty,
    Ready,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub tz: String,
    pub hide_names: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewModel {
    pub protocol: u32,
    pub state: ViewState,
    pub sample: bool,
    pub settings: Settings,
    pub owner: Owner,
    pub range: Option<DateRange>,
    pub exports: Vec<ExportSummary>,
    pub prompts: Prompts,
    pub matches: Vec<MatchSuggestion>,
    pub tells: Vec<Finding>,
    pub rhythm: Feature<Rhythm>,
    pub people: Feature<People>,
    #[serde(rename = "where")]
    pub where_you_talk: Feature<WhereYouTalk>,
    pub meta: Feature<AccordingToMeta>,
    pub watching: Feature<Watching>,
    pub voice: Feature<Voice>,
    pub coverage: Coverage,
    pub game: Vec<GameQuestion>,
    pub definitions: Vec<Definition>,
}

impl ViewModel {
    /// Deterministic JSON (struct field order + Vec order only).
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The view the worker sends right after `init`, before any file.
    pub fn empty(choices: &Choices) -> Self {
        ViewModel {
            protocol: PROTOCOL_VERSION,
            state: ViewState::Empty,
            sample: false,
            settings: Settings { tz: choices.tz.clone(), hide_names: choices.hide_names },
            owner: Owner::default(),
            range: None,
            exports: Vec::new(),
            prompts: Prompts::default(),
            matches: Vec::new(),
            tells: Vec::new(),
            rhythm: Feature::missing(MissingReason::NoMessages, vec![]),
            people: Feature::missing(MissingReason::NoMessages, vec![]),
            where_you_talk: Feature::missing(MissingReason::NeedTwoChannels, vec![]),
            meta: Feature::missing(MissingReason::NoMetaInferences, vec![]),
            watching: Feature::missing(MissingReason::NoViewData, vec![]),
            voice: Feature::missing(MissingReason::NoOwnMessages, vec![]),
            coverage: Coverage::default(),
            game: Vec::new(),
            definitions: crate::config::definitions(&crate::config::Thresholds::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_view_round_trips() {
        let src = include_str!("../testdata/view.example.json");
        let v: ViewModel = serde_json::from_str(src).expect("view.example.json matches view.rs");
        let back = serde_json::to_value(&v).unwrap();
        let orig: serde_json::Value = serde_json::from_str(src).unwrap();
        assert_eq!(back, orig, "view.rs and view.example.json disagree on some field");
    }

    #[test]
    fn empty_view_serializes() {
        let v = ViewModel::empty(&Choices::default());
        let s = serde_json::to_string(&v).unwrap();
        assert!(s.contains("\"where\""));
    }
}
