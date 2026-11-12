use chrono::{Days, Duration, NaiveDate, Utc};
use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use std::str::FromStr;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS properties (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    short TEXT NOT NULL,
    city TEXT NOT NULL,
    color TEXT NOT NULL,
    nightly_rate INTEGER NOT NULL,
    max_guests INTEGER NOT NULL,
    wifi TEXT NOT NULL,
    checkin_time TEXT NOT NULL,
    checkout_time TEXT NOT NULL,
    ical_token TEXT NOT NULL UNIQUE,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS reservations (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id) ON DELETE CASCADE,
    guest_name TEXT NOT NULL,
    channel TEXT NOT NULL,
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    guests INTEGER NOT NULL,
    total INTEGER NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    external_uid TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_res_property_dates ON reservations(property_id, start_date, end_date);
CREATE UNIQUE INDEX IF NOT EXISTS idx_res_external ON reservations(property_id, external_uid);
CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    reservation_id TEXT NOT NULL REFERENCES reservations(id) ON DELETE CASCADE,
    direction TEXT NOT NULL,
    body TEXT NOT NULL,
    sent_at TEXT NOT NULL,
    read INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_msg_res ON messages(reservation_id, sent_at);
CREATE TABLE IF NOT EXISTS templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    body TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
"#;

pub async fn connect(url: &str) -> Result<SqlitePool, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = sqlx::pool::PoolOptions::new()
        .max_connections(if url.contains(":memory:") { 1 } else { 5 })
        .connect_with(opts)
        .await?;
    for stmt in SCHEMA.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query(stmt).execute(&pool).await?;
    }
    Ok(pool)
}

/// Tiny deterministic PRNG so the demo data looks the same on every fresh boot.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo + 1)
    }
}

const FIRST: &[&str] = &[
    "Amara", "Lucas", "Priya", "Mateo", "Hannah", "Kenji", "Sofia", "Daniel", "Chloe", "Ravi",
    "Isabel", "Noah", "Leila", "Owen", "Yuki", "Grace", "Tomás", "Nadia", "Elijah", "Mei", "Zara",
    "Felix", "Ava", "Jonah", "Ingrid", "Marcus", "Anika", "Theo", "Rosa", "Samuel",
];
const LAST: &[&str] = &[
    "Okafor",
    "Brennan",
    "Raman",
    "Alvarez",
    "Lindqvist",
    "Watanabe",
    "Marchetti",
    "Osei",
    "Dubois",
    "Menon",
    "Cortez",
    "Feldman",
    "Haddad",
    "McAllister",
    "Tanaka",
    "Whitfield",
    "Herrera",
    "Petrova",
    "Brooks",
    "Lin",
    "Ahmed",
    "Hoffmann",
    "Sinclair",
    "Reyes",
    "Solberg",
    "Bell",
    "Shah",
    "Laurent",
    "Delgado",
    "Adeyemi",
    "Novak",
    "Kowalski",
];

fn guest_name(i: usize) -> String {
    format!(
        "{} {}",
        FIRST[i % FIRST.len()],
        LAST[(i * 7 + i / FIRST.len()) % LAST.len()]
    )
}

/// (guest question, host reply)
const INBOUND: &[(&str, &str)] = &[
    (
        "Hi! Is early check-in possible? Our flight lands at 10am.",
        "We'll do our best — I'll message you as soon as the cleaners finish.",
    ),
    (
        "Do you have a pack-n-play for a toddler?",
        "Absolutely — it'll be set up in the second bedroom.",
    ),
    (
        "Is there parking for two cars?",
        "Yes, there's space for two in the driveway.",
    ),
    (
        "We're bringing a small dog — is that okay?",
        "Small dogs are welcome! There's a bowl and a bed in the hall closet.",
    ),
    (
        "What's the best way to get the keys?",
        "There's a lockbox by the front door — the code arrives the morning of check-in.",
    ),
    (
        "Could we get a late checkout on our last day?",
        "Noon works — nobody is arriving that day.",
    ),
    (
        "Is the hot tub available year-round?",
        "It is! Covers are in the shed; please replace it after use.",
    ),
    (
        "Any coffee shops you'd recommend nearby?",
        "Two blocks east there's a great little roaster — try the cardamom bun.",
    ),
];

pub async fn seed_if_empty(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM properties")
        .fetch_one(pool)
        .await?;
    if count > 0 {
        return Ok(());
    }
    let today = Utc::now().date_naive();
    seed(pool, today).await
}

pub async fn seed(pool: &SqlitePool, today: NaiveDate) -> Result<(), sqlx::Error> {
    let props: &[(&str, &str, &str, &str, i64, i64, &str)] = &[
        (
            "Cedar Hollow Cabin",
            "CDR",
            "Asheville, NC",
            "#B5532F",
            189,
            6,
            "CedarHollow / pinecone42",
        ),
        (
            "Saltbox on Tern Street",
            "SLT",
            "Provincetown, MA",
            "#2F6F8F",
            245,
            4,
            "Saltbox-Guest / lowtide88",
        ),
        (
            "The Juniper Loft",
            "JNP",
            "Santa Fe, NM",
            "#6B7F3A",
            159,
            2,
            "Juniper / adobe-sky",
        ),
        (
            "Lakeview A-Frame",
            "LKV",
            "Lake Placid, NY",
            "#7A4E8C",
            210,
            8,
            "AFrame5G / loons&lakes",
        ),
        (
            "Marigold Bungalow",
            "MRG",
            "Austin, TX",
            "#C98A1B",
            139,
            4,
            "Marigold / tacotuesday",
        ),
        (
            "Driftline Studio",
            "DRF",
            "Cannon Beach, OR",
            "#3E7B6F",
            175,
            3,
            "Driftline / haystack-rock",
        ),
    ];
    let mut rng = Lcg(20261111);
    let now = Utc::now();
    let mut guest_i = 0usize;

    let mut tx = pool.begin().await?;
    for (pos, (name, short, city, color, rate, max, wifi)) in props.iter().enumerate() {
        let pid = format!("prop_{}", short.to_lowercase());
        sqlx::query(
            "INSERT INTO properties (id,name,short,city,color,nightly_rate,max_guests,wifi,checkin_time,checkout_time,ical_token,position) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(&pid)
        .bind(name)
        .bind(short)
        .bind(city)
        .bind(color)
        .bind(rate)
        .bind(max)
        .bind(wifi)
        .bind("16:00")
        .bind("10:00")
        .bind(uuid::Uuid::new_v4().simple().to_string())
        .bind(pos as i64)
        .execute(&mut *tx)
        .await?;

        let mut cursor = today - Days::new(rng.range(14, 24));
        let horizon = today + Days::new(75);
        while cursor < horizon {
            let gap = match rng.range(0, 9) {
                0..=3 => 0,
                4..=6 => 1,
                7 => 2,
                _ => rng.range(3, 6),
            };
            cursor = cursor + Days::new(gap);
            let nights = rng.range(2, 7);
            let end = cursor + Days::new(nights);
            let roll = rng.range(0, 99);
            let channel = match roll {
                0..=37 => "airbnb",
                38..=59 => "direct",
                60..=79 => "vrbo",
                80..=92 => "booking",
                _ => "block",
            };
            let (guest, guests, total) = if channel == "block" {
                (String::new(), 0, 0)
            } else {
                let g = guest_name(guest_i);
                guest_i += 1;
                (
                    g,
                    rng.range(1, *max as u64) as i64,
                    rate * nights as i64 + 85,
                )
            };
            let rid = format!("res_{}", uuid::Uuid::new_v4().simple());
            let notes = if channel == "block" { "Owner stay" } else { "" };
            sqlx::query(
                "INSERT INTO reservations (id,property_id,guest_name,channel,start_date,end_date,guests,total,notes,external_uid,created_at) VALUES (?,?,?,?,?,?,?,?,?,NULL,?)",
            )
            .bind(&rid)
            .bind(&pid)
            .bind(&guest)
            .bind(channel)
            .bind(cursor.to_string())
            .bind(end.to_string())
            .bind(guests)
            .bind(total)
            .bind(notes)
            .bind(now.to_rfc3339())
            .execute(&mut *tx)
            .await?;

            // Conversations for stays around "now".
            let days_out = (cursor - today).num_days();
            if channel != "block" && (-3..=12).contains(&days_out) {
                let first = guest.split(' ').next().unwrap_or("there");
                let base = now - Duration::hours(rng.range(2, 70) as i64);
                let (question, answer) = INBOUND[(guest_i * 5 + pos) % INBOUND.len()];
                let replied = rng.range(0, 2) == 0;
                let mut all: Vec<(&str, String, bool)> = vec![
                    ("out", format!("Hi {first}, thanks for booking {name}! We're looking forward to hosting you."), true),
                    ("in", question.to_string(), replied),
                ];
                if replied {
                    all.push(("out", answer.to_string(), true));
                }
                for (i, (dir, body, read)) in all.into_iter().enumerate() {
                    sqlx::query("INSERT INTO messages (id,reservation_id,direction,body,sent_at,read) VALUES (?,?,?,?,?,?)")
                        .bind(format!("msg_{}", uuid::Uuid::new_v4().simple()))
                        .bind(&rid)
                        .bind(dir)
                        .bind(body)
                        .bind((base + Duration::minutes(i as i64 * 47)).to_rfc3339())
                        .bind(read)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            cursor = end;
        }
    }

    let templates = [
        ("Check-in instructions", "Hi {{first_name}}! Your stay at {{property}} starts {{checkin_date}}. Check-in is from {{checkin_time}} — the lockbox code will arrive the morning of. Wi-Fi: {{wifi}}."),
        ("Early check-in reply", "Hi {{first_name}}, we'll do our best! Cleaning usually wraps by 1pm on {{checkin_date}}; I'll message you the moment {{property}} is ready."),
        ("Checkout reminder", "Hi {{first_name}}, a friendly reminder that checkout is {{checkout_time}} on {{checkout_date}}. Just leave the keys on the counter. Safe travels!"),
        ("Review request", "Thanks for staying at {{property}}, {{first_name}}! If you enjoyed your {{nights}} nights, a quick review would mean the world to us."),
    ];
    for (i, (name, body)) in templates.iter().enumerate() {
        sqlx::query("INSERT INTO templates (id,name,body,position) VALUES (?,?,?,?)")
            .bind(format!("tpl_{i}"))
            .bind(name)
            .bind(body)
            .bind(i as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
