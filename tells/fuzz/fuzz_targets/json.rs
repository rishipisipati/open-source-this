#![no_main]
// One JSON document, under each Meta path the parsers know (first byte picks the path),
// plus the loose encrypted-Messenger entry point.
mod common;
use tells_core::zipread::ZipWriter;

const PATHS: &[&str] = &[
    "your_facebook_activity/messages/inbox/x_1/message_1.json",
    "your_facebook_activity/comments_and_reactions/likes_and_reactions_1.json",
    "your_facebook_activity/comments_and_reactions/comments.json",
    "your_facebook_activity/posts/your_posts_1.json",
    "ads_information/advertisers_using_your_activity_or_information.json",
    "logged_information/other_logged_information/ads_interests.json",
    "personal_information/profile_information/profile_information.json",
    "your_instagram_activity/likes/liked_posts.json",
    "your_instagram_activity/comments/post_comments_1.json",
    "connections/followers_and_following/following.json",
    "your_instagram_activity/ai/interest_categories.json",
    "personal_information/personal_information/personal_information.json",
];

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((&pick, doc)) = data.split_first() else { return };
    let mut z = ZipWriter::new();
    z.add(PATHS[pick as usize % PATHS.len()], doc, 0);
    common::parse("export-fuzz.zip", &z.finish());
    common::parse("chat.json", doc);
});
