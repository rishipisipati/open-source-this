//! Every threshold in one place. METRICS.md quotes these; `definitions()` renders them
//! into the view so the UI text always matches the numbers actually used.

use crate::view::{Definition, DefinitionId};

#[derive(Debug, Clone, PartialEq)]
pub struct Thresholds {
    // --- conversations and replies ---
    /// A new conversation starts after this much silence in a thread.
    pub new_conversation_gap_s: u32,
    /// Replies longer than this are not replies (still inside one conversation by definition,
    /// since gap < new_conversation_gap_s); kept equal to the gap.
    pub max_reply_s: u32,
    /// Reply medians need at least this many replies on each side.
    pub min_replies_per_side: u32,
    /// Initiation share needs at least this many conversations.
    pub min_conversations: u32,
    /// Initiation is a finding when your share is >= this or <= 1000 - this (permille).
    pub initiation_finding_permille: u16,
    /// Reply gap is a finding when the slower median is >= ratio x faster and >= min_gap_s apart.
    pub reply_gap_ratio: u32,
    pub reply_gap_min_diff_s: u32,
    /// "Double text": you send again after >= this gap with no reply in between, same conversation.
    pub double_text_gap_s: u32,

    // --- rhythm ---
    /// Late night = local hours in [start, end) wrapping midnight: 23:00-04:59.
    pub late_night_start_hour: u8,
    pub late_night_end_hour: u8,
    /// Pattern shift: month's late-night share exceeds the trailing 12-month median
    /// by at least this many permille points, with >= min_month_actions actions.
    pub shift_min_delta_permille: u16,
    pub shift_min_month_actions: u32,
    /// Quiet stretch: no own action for at least this many days, inside covered time.
    pub quiet_min_days: u32,

    // --- drift / return (1:1 relationships) ---
    /// Baseline = mean monthly messages over the 12 months before the window.
    pub drift_baseline_months: u32,
    pub drift_min_baseline_per_month: u32,
    /// Drifted: 3-month trailing mean < this share of baseline ...
    pub drift_drop_permille: u16,
    pub drift_window_months: u32,
    /// ... and the person's sources still cover at least this many months after the drop.
    pub drift_min_covered_after_months: u32,
    /// Returned: after >= quiet months below the drift level, back to >= this share of the
    /// old baseline for >= window months.
    pub return_min_quiet_months: u32,
    pub return_recover_permille: u16,

    // --- where you talk ---
    /// A channel "move": the channel holding the majority of a person's messages changes
    /// and stays changed for >= this many months, with >= min messages per month.
    pub move_min_months: u32,
    pub move_min_messages: u32,

    // --- coverage ---
    /// Two sources "overlap" on days where both have coverage; comparisons need >= this many days.
    pub min_overlap_days: u32,
    /// Notice when view data covers fewer days than this.
    pub short_view_window_days: u32,

    // --- Meta inferences ---
    /// A Meta interest is "stale" when its last backing like/follow is older than this
    /// many months before the export's end.
    pub stale_after_months: u32,
    /// An unlisted topic needs at least this many likes/follows in the last 12 months.
    pub unlisted_min_evidence: u32,

    // --- voice ---
    /// A token reaches the main thread only if you sent it at least this many times.
    pub min_token_sends: u32,
    pub max_top_emoji: usize,
    pub max_top_words: usize,

    // --- view size caps (10x safety) ---
    pub max_persons: usize,
    pub max_closeness_persons: usize,
    pub max_groups: usize,
    pub max_findings: usize,
    pub min_findings: usize,

    // --- parsing safety ---
    /// Hard cap on one decompressed ZIP entry that must be held in memory (JSON).
    pub max_json_entry_bytes: u64,
    /// Hard cap on one streamed text entry (WhatsApp _chat.txt).
    pub max_text_entry_bytes: u64,
    /// Max entries read from one archive's central directory.
    pub max_zip_entries: u32,
    /// Tokens longer than this (in chars) are never counted.
    pub max_token_chars: usize,
    /// Distinct-token cap for the voice vocabulary; further new tokens are dropped.
    pub max_vocabulary: usize,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            new_conversation_gap_s: 6 * 3600,
            max_reply_s: 6 * 3600,
            min_replies_per_side: 20,
            min_conversations: 30,
            initiation_finding_permille: 650,
            reply_gap_ratio: 3,
            reply_gap_min_diff_s: 10 * 60,
            double_text_gap_s: 10 * 60,

            late_night_start_hour: 23,
            late_night_end_hour: 5,
            shift_min_delta_permille: 80,
            shift_min_month_actions: 50,
            quiet_min_days: 7,

            drift_baseline_months: 12,
            drift_min_baseline_per_month: 10,
            drift_drop_permille: 200,
            drift_window_months: 3,
            drift_min_covered_after_months: 3,
            return_min_quiet_months: 6,
            return_recover_permille: 500,

            move_min_months: 3,
            move_min_messages: 5,

            min_overlap_days: 30,
            short_view_window_days: 120,

            stale_after_months: 12,
            unlisted_min_evidence: 10,

            min_token_sends: 5,
            max_top_emoji: 12,
            max_top_words: 20,

            max_persons: 200,
            max_closeness_persons: 50,
            max_groups: 50,
            max_findings: 8,
            min_findings: 5,

            max_json_entry_bytes: 256 << 20,
            max_text_entry_bytes: 2 << 30,
            max_zip_entries: 200_000,
            max_token_chars: 24,
            max_vocabulary: 200_000,
        }
    }
}

/// Plain-language definitions sent in every view. Analysis lane owns the wording;
/// numbers must come from `t`, never be typed into the text.
pub fn definitions(t: &Thresholds) -> Vec<Definition> {
    use DefinitionId as D;
    let h = |s: u32| s / 3600;
    let rows: [(D, &str, String); 20] = [
        (D::Activity, "Activity", "Things you did yourself: messages you sent, posts, comments, likes and reactions.".into()),
        (D::Conversation, "Conversation", format!("A new conversation starts after {} hours with no message in that chat.", h(t.new_conversation_gap_s))),
        (D::Initiation, "Who starts", format!("Who sent the first message of each conversation. Shown with at least {} conversations.", t.min_conversations)),
        (D::ReplyTime, "Reply time", format!("From the other person's last message in a run to the first reply, inside one conversation. Median, shown with at least {} replies each way.", t.min_replies_per_side)),
        (D::LateNight, "Late night", format!("Your activity between {:02}:00 and {:02}:59 in the chosen timezone.", t.late_night_start_hour, (t.late_night_end_hour + 23) % 24)),
        (D::QuietStretch, "Quiet stretch", format!("At least {} days in a row with no activity, inside dates your exports cover.", t.quiet_min_days)),
        (D::PatternShift, "Shift", format!("Months where your late-night share sat at least {} points above your usual level.", t.shift_min_delta_permille / 10)),
        (D::Closeness, "Closeness", "Messages both ways per month in one-to-one chats. Volume, not quality.".into()),
        (D::Drift, "Went quiet", format!("Monthly messages fell below {}% of the year before and stayed there, while your exports still cover at least {} more months.", t.drift_drop_permille / 10, t.drift_min_covered_after_months)),
        (D::Return, "Came back", format!("After at least {} quiet months, messages returned to {}% of the old level.", t.return_min_quiet_months, t.return_recover_permille / 10)),
        (D::ExportEnd, "Export ends", "The chat stops where the export stops. That says nothing about the friendship.".into()),
        (D::ChannelMove, "Moved apps", format!("The app holding most of your messages with someone changed and stayed changed for {} months.", t.move_min_months)),
        (D::MetaInterest, "Meta's guesses", format!("Interests listed in your export, checked against pages and accounts you liked or followed. Stale: nothing backs it in the {} months before the export ends.", t.stale_after_months)),
        (D::MetaUnlisted, "Not on Meta's list", format!("Topics with at least {} likes or follows in your last year that Meta's list doesn't mention.", t.unlisted_min_evidence)),
        (D::Watching, "Watching", "Posts, videos and ads Meta says you viewed, against what you did yourself, only on dates with view data.".into()),
        (D::MessageLength, "Message length", "Characters per message you sent, median.".into()),
        (D::EmojiShare, "Emoji", "Share of your messages with at least one emoji.".into()),
        (D::QuestionShare, "Questions", "Share of your messages containing a question mark.".into()),
        (D::DoubleText, "Double texts", format!("You wrote again at least {} minutes later with no reply in between.", t.double_text_gap_s / 60)),
        (D::CoverageOverlap, "Overlap", format!("Comparisons only use dates both sides cover, at least {} days.", t.min_overlap_days)),
    ];
    rows.into_iter().map(|(id, title, text)| Definition { id, title: title.into(), text }).collect()
}
