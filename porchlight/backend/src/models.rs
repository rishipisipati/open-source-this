use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Property {
    pub id: String,
    pub name: String,
    pub short: String,
    pub city: String,
    pub color: String,
    pub nightly_rate: i64,
    pub max_guests: i64,
    pub wifi: String,
    pub checkin_time: String,
    pub checkout_time: String,
    pub ical_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, PartialEq)]
pub struct Reservation {
    pub id: String,
    pub property_id: String,
    pub guest_name: String,
    pub channel: String,
    /// Check-in date (inclusive), YYYY-MM-DD
    pub start_date: String,
    /// Check-out date (exclusive), YYYY-MM-DD
    pub end_date: String,
    pub guests: i64,
    pub total: i64,
    pub notes: String,
    pub external_uid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Message {
    pub id: String,
    pub reservation_id: String,
    /// "in" (from guest), "out" (to guest) or "note" (internal)
    pub direction: String,
    pub body: String,
    pub sent_at: String,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ThreadSummary {
    pub reservation_id: String,
    pub last_body: String,
    pub last_direction: String,
    pub last_at: String,
    pub unread: i64,
    pub count: i64,
}

pub const CHANNELS: &[&str] = &["direct", "airbnb", "vrbo", "booking", "block"];
