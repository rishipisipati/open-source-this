#![allow(clippy::type_complexity)] // static seed tables are plain tuples on purpose
//! Demo data for the fictional coastal city of Port Calloway (~12.4 km x 9.8 km). All names are
//! invented. Geometry is in local metres (x east, y south from the NW corner; see `domain::geo`).

/// Land polygon: the sea lies south-east; the bay at x ~ 6-7 km is the Old Harbour.
pub const COAST: &[[i64; 2]] = &[
    [0, 0],
    [12400, 0],
    [12400, 5300],
    [11400, 5600],
    [10400, 6000],
    [9400, 6500],
    [8400, 6700],
    [7600, 6200],
    [6900, 5800],
    [6200, 6000],
    [5600, 6600],
    [4500, 7400],
    [3000, 8100],
    [1500, 8700],
    [0, 9000],
];

pub const WATER_LABEL: [i64; 2] = [9800, 8400];

/// (name, polygon, label point). Southern districts end ~150 m inland of the coast.
pub const DISTRICTS: &[(&str, &[[i64; 2]], [i64; 2])] = &[
    ("Old Harbour", &[[5600, 3400], [7600, 3400], [7600, 6050], [6900, 5650], [6200, 5850], [5600, 6450]], [6550, 4500]),
    ("Saltmarket", &[[3200, 3400], [5600, 3400], [5600, 6450], [4500, 7250], [3200, 7850]], [4400, 5200]),
    ("Brightwater", &[[0, 3400], [3200, 3400], [3200, 7850], [3000, 7950], [1500, 8550], [0, 8850]], [1600, 5600]),
    ("Lantern Quay", &[[7600, 3400], [10400, 3400], [10400, 5850], [9400, 6350], [8400, 6550], [7600, 6050]], [9000, 4700]),
    ("Gull Point", &[[10400, 3400], [12400, 3400], [12400, 5150], [11400, 5450], [10400, 5850]], [11400, 4300]),
    ("Foundry Row", &[[4400, 600], [8000, 600], [8000, 3400], [4400, 3400]], [6200, 2000]),
    ("Hillcrest", &[[0, 600], [4400, 600], [4400, 3400], [0, 3400]], [2200, 2000]),
    ("Northgate", &[[8000, 600], [12400, 600], [12400, 3400], [8000, 3400]], [10200, 2000]),
];

/// (name, class, polyline)
pub const ROADS: &[(&str, &str, &[[i64; 2]])] = &[
    (
        "Shore Road",
        "main",
        &[
            [200, 8500],
            [1500, 8250],
            [3000, 7650],
            [4500, 6950],
            [5600, 6150],
            [6200, 5600],
            [6900, 5350],
            [7600, 5700],
            [8400, 6200],
            [9400, 6000],
            [10400, 5500],
            [11400, 5100],
            [12200, 4850],
        ],
    ),
    ("Calloway Avenue", "main", &[[6400, 200], [6400, 1800], [6500, 3400], [6450, 5400]]),
    ("Ridge Road", "main", &[[100, 3400], [3200, 3300], [5600, 3450], [8000, 3350], [10400, 3450], [12300, 3300]]),
    ("Northgate Way", "main", &[[8000, 3350], [9400, 2400], [11000, 1500], [12300, 900]]),
    ("Mill Street", "minor", &[[4400, 1900], [6400, 1800], [8000, 2000]]),
    ("Lantern Lane", "minor", &[[7600, 4400], [9000, 4600], [10400, 4500], [11800, 4200]]),
    ("Market Street", "minor", &[[3200, 5200], [4400, 5000], [5600, 4800], [6450, 4700]]),
    ("Dune Walk", "minor", &[[600, 6400], [1800, 6200], [3200, 5800]]),
    ("Hill Path", "minor", &[[800, 1200], [2200, 2000], [3600, 2600]]),
];

pub const PARKS: &[(&str, &[[i64; 2]])] = &[
    ("Hillcrest Commons", &[[1200, 1000], [2800, 1000], [3000, 2200], [1400, 2400]]),
    ("Gull Point Reserve", &[[11200, 3700], [12200, 3700], [12200, 4900], [11400, 5200], [11000, 4600]]),
    ("Saltmarsh Gardens", &[[3600, 6000], [4600, 5800], [4800, 6600], [3800, 7000]]),
];

/// Weekly hours per code, Monday first; (open, close) minutes, close may pass midnight.
pub fn hours(code: &str) -> [Vec<(i32, i32)>; 7] {
    let all = |o: i32, c: i32| -> [Vec<(i32, i32)>; 7] { std::array::from_fn(|_| vec![(o, c)]) };
    let days = |open_days: &[usize], o: i32, c: i32| -> [Vec<(i32, i32)>; 7] {
        std::array::from_fn(|d| if open_days.contains(&d) { vec![(o, c)] } else { vec![] })
    };
    match code {
        "H" | "A" => all(0, 1439),
        "V" => all(480, 1140),
        "P" => all(360, 1260),
        "T" => all(540, 1080),
        "E" => all(450, 840),
        "R" => all(660, 1320),
        "Z" => all(1140, 1350),
        "U" => all(390, 540),
        "W" => all(540, 1260),
        "M" => {
            let mut w = days(&[1, 2, 3, 4, 5, 6], 600, 1020);
            w[3] = vec![(600, 1200)];
            w
        }
        "G" => days(&[2, 3, 4, 5, 6], 660, 1080),
        "Y" => days(&[0, 1, 2, 3, 4, 5], 540, 1200),
        "O" => days(&[3, 4, 5, 6], 1080, 1380),
        "C" => std::array::from_fn(|d| if d < 5 { vec![(420, 960)] } else { vec![(480, 960)] }),
        "B" => days(&[1, 2, 3, 4, 5, 6], 390, 840),
        "L" => std::array::from_fn(|d| if d == 0 { vec![] } else { vec![(720, 870), (1080, 1350)] }),
        "D" => days(&[2, 3, 4, 5, 6], 1050, 1380),
        "K" => std::array::from_fn(|d| match d {
            0 => vec![],
            6 => vec![(540, 900)],
            _ => vec![(480, 1080)],
        }),
        "F" => days(&[1, 2, 3, 4, 5], 360, 720),
        "Q" => days(&[3, 4, 5, 6], 1020, 1380),
        "X" => days(&[2, 3, 4, 5, 6], 600, 960),
        "S" => std::array::from_fn(|d| if d == 6 { vec![(660, 1020)] } else { vec![(600, 1140)] }),
        "a" => days(&[5, 6], 600, 1020),
        "N" => std::array::from_fn(|d| if d == 4 || d == 5 { vec![(1020, 1560)] } else { vec![(1020, 1500)] }),
        "J" => days(&[3, 4, 5], 1260, 1620),
        "m" => days(&[1, 2, 3, 4, 5, 6], 1140, 1470),
        _ => all(540, 1080),
    }
}

/// District indexes into `DISTRICTS`.
const OH: usize = 0;
const SM: usize = 1;
const BW: usize = 2;
const LQ: usize = 3;
const GP: usize = 4;
const FR: usize = 5;
const HC: usize = 6;
const NG: usize = 7;

/// (name, kind, district, tags, price_level, typical cost in dollars, duration min, rating tenths, hours code)
pub type PlaceSeed = (&'static str, &'static str, usize, &'static str, i16, i32, i16, i16, &'static str);

pub const PLACES: &[PlaceSeed] = &[
    // ---- stays
    ("Harbour Lantern Inn", "stay", OH, "architecture history views", 3, 210, 480, 46, "H"),
    ("Gull Point Family Suites", "stay", GP, "family beach nature", 2, 160, 480, 44, "H"),
    ("Foundry Loft Hotel", "stay", FR, "design architecture art", 3, 240, 480, 47, "H"),
    ("Saltmarket Rooms", "stay", SM, "markets local food", 1, 95, 480, 42, "H"),
    ("Brightwater Beach House", "stay", BW, "beach wellness views", 3, 260, 480, 45, "H"),
    ("Hillcrest Guesthouse", "stay", HC, "nature views local", 1, 85, 480, 43, "H"),
    ("Northgate Hostel", "stay", NG, "local nightlife", 0, 40, 480, 39, "H"),
    ("Quayside Grand", "stay", LQ, "views architecture wellness", 4, 380, 480, 46, "H"),
    ("The Ropewalk", "stay", OH, "history design", 2, 170, 480, 44, "H"),
    ("Dune Cottage Rooms", "stay", BW, "beach family", 1, 110, 480, 41, "H"),
    ("Tannery Suites", "stay", FR, "design local", 2, 150, 480, 43, "H"),
    ("Lighthouse Keeper's Lodge", "stay", GP, "views history nature", 3, 220, 480, 48, "H"),
    // ---- sights
    ("Tidehall Gallery", "sight", OH, "art architecture design", 1, 14, 75, 46, "G"),
    ("Calloway Maritime Museum", "sight", OH, "history family architecture", 2, 18, 90, 45, "M"),
    ("Old Customs House", "sight", OH, "history architecture", 0, 0, 45, 42, "V"),
    ("Harbour Wall Lookout", "sight", OH, "views local", 0, 0, 30, 44, "A"),
    ("Net Loft Studios", "sight", OH, "art design local", 1, 8, 60, 43, "G"),
    ("St. Brendan's Chapel", "sight", OH, "history architecture", 0, 3, 30, 41, "V"),
    ("Cooper's Clock Tower", "sight", SM, "history views architecture", 1, 6, 45, 43, "V"),
    ("Printworks Museum", "sight", SM, "history design art", 1, 12, 75, 44, "M"),
    ("Saltmarsh Gardens", "sight", SM, "nature family wellness", 0, 0, 60, 45, "P"),
    ("Brightwater Boardwalk", "sight", BW, "beach views family", 0, 0, 45, 46, "A"),
    ("Sandpiper Dunes", "sight", BW, "nature beach", 0, 0, 60, 44, "P"),
    ("Shell Grotto", "sight", BW, "history family", 1, 7, 40, 40, "T"),
    ("Lantern Quay Arts Centre", "sight", LQ, "art music design", 2, 16, 90, 45, "M"),
    ("Signal Hill Steps", "sight", LQ, "views architecture", 0, 0, 30, 43, "A"),
    ("Ferry Terminal Murals", "sight", LQ, "art local", 0, 0, 30, 41, "A"),
    ("Ice House Gallery", "sight", LQ, "art design", 1, 10, 60, 44, "G"),
    ("Gull Point Lighthouse", "sight", GP, "views history", 1, 9, 60, 48, "T"),
    ("Gull Point Reserve", "sight", GP, "nature views family", 0, 0, 90, 47, "P"),
    ("Seal Rocks Overlook", "sight", GP, "nature views", 0, 0, 30, 45, "A"),
    ("Foundry Design Museum", "sight", FR, "design architecture art", 2, 20, 120, 48, "M"),
    ("Kiln Yard Galleries", "sight", FR, "art design local", 0, 0, 60, 45, "G"),
    ("Steelworks Hall", "sight", FR, "architecture history design", 1, 10, 60, 44, "M"),
    ("Type & Press Archive", "sight", FR, "design history", 1, 8, 60, 43, "G"),
    ("Weaver's Row Facades", "sight", FR, "architecture design", 0, 0, 30, 42, "A"),
    ("Hillcrest Observatory", "sight", HC, "views history family", 2, 15, 90, 47, "O"),
    ("Hillcrest Commons", "sight", HC, "nature family views", 0, 0, 60, 45, "P"),
    ("Reservoir Tower", "sight", HC, "views architecture", 1, 5, 40, 42, "V"),
    ("Botanic Glasshouse", "sight", HC, "nature architecture wellness", 1, 9, 75, 46, "M"),
    ("Northgate Barracks", "sight", NG, "history architecture", 1, 10, 75, 42, "M"),
    ("Old Rail Depot", "sight", NG, "history design architecture", 0, 0, 45, 41, "V"),
    ("Calloway City Library", "sight", NG, "architecture history design", 0, 0, 45, 44, "Y"),
    // ---- food
    ("Oyster & Ash", "food", OH, "food local", 3, 58, 90, 47, "D"),
    ("Harbour Fry", "food", OH, "food family local", 1, 16, 45, 42, "R"),
    ("Tidewater Coffee", "food", OH, "coffee local", 1, 6, 30, 45, "C"),
    ("The Chandlery", "food", OH, "food history", 3, 52, 90, 46, "L"),
    ("Mussel Shack", "food", OH, "food beach local", 2, 24, 60, 44, "L"),
    ("Brine & Barley", "food", OH, "food local", 2, 32, 75, 43, "R"),
    ("Wharf Fish Market", "food", OH, "markets food local", 1, 10, 45, 44, "F"),
    ("Saltmarket Hall", "food", SM, "markets food local", 1, 15, 75, 47, "K"),
    ("Spice Lane Dumplings", "food", SM, "food local", 1, 14, 45, 45, "R"),
    ("Copper Pot Bakery", "food", SM, "food coffee local", 1, 7, 30, 46, "B"),
    ("Fishmongers' Row", "food", SM, "markets food", 1, 12, 45, 44, "F"),
    ("Grain & Grind", "food", SM, "coffee food", 1, 7, 30, 43, "C"),
    ("Mercado Calloway", "food", SM, "markets food shopping", 1, 18, 60, 45, "K"),
    ("Pickle & Rye Deli", "food", SM, "food local", 1, 13, 40, 42, "R"),
    ("Dune Grill", "food", BW, "food beach", 2, 28, 75, 42, "R"),
    ("Kelp & Kale", "food", BW, "food wellness", 2, 22, 60, 44, "R"),
    ("Lifeguard Lunch Hut", "food", BW, "food beach family", 0, 9, 30, 40, "T"),
    ("Salt Spray Gelato", "food", BW, "food family beach", 0, 5, 20, 45, "T"),
    ("Quay Noodle Bar", "food", LQ, "food nightlife", 1, 15, 45, 44, "R"),
    ("Lantern Supper Club", "food", LQ, "food music nightlife", 3, 65, 120, 46, "D"),
    ("Ferryman's Cafe", "food", LQ, "coffee local", 1, 7, 30, 43, "C"),
    ("Smokehouse 19", "food", LQ, "food local", 2, 30, 75, 45, "L"),
    ("The Glass Pantry", "food", LQ, "food design", 3, 48, 90, 46, "D"),
    ("Gull Point Crab House", "food", GP, "food family views", 2, 34, 75, 45, "L"),
    ("Keeper's Kitchen", "food", GP, "food views local", 2, 26, 60, 43, "R"),
    ("Puffin Pancakes", "food", GP, "food family coffee", 1, 12, 45, 44, "E"),
    ("Bluff Garden Cafe", "food", GP, "coffee views nature", 1, 9, 40, 44, "C"),
    ("Anvil Coffee Roasters", "food", FR, "coffee design", 1, 6, 30, 48, "C"),
    ("Forge Kitchen", "food", FR, "food design local", 3, 54, 90, 47, "D"),
    ("Rivet Ramen", "food", FR, "food local", 1, 16, 45, 45, "R"),
    ("The Pattern Room", "food", FR, "food design architecture", 4, 95, 120, 48, "D"),
    ("Slag & Sugar Patisserie", "food", FR, "food coffee design", 1, 9, 30, 46, "B"),
    ("Loom Cafe", "food", FR, "coffee design art", 1, 7, 40, 44, "C"),
    ("Hilltop Tearooms", "food", HC, "coffee views local", 1, 11, 45, 44, "C"),
    ("Orchard Table", "food", HC, "food local nature", 2, 36, 90, 46, "L"),
    ("Ridge Pizza", "food", HC, "food family", 1, 18, 60, 42, "R"),
    ("Northgate Night Market", "food", NG, "markets food nightlife", 1, 16, 75, 46, "Q"),
    ("Depot Diner", "food", NG, "food family local", 1, 14, 45, 41, "R"),
    ("Barracks Bistro", "food", NG, "food history", 2, 30, 75, 43, "L"),
    ("Gate Street Tacos", "food", NG, "food local", 0, 10, 30, 44, "R"),
    ("Morning Glory Bakery", "food", NG, "food coffee", 1, 6, 30, 45, "B"),
    ("Marigold Thai", "food", NG, "food local", 1, 19, 60, 44, "L"),
    // ---- activities
    ("Harbour Kayak Tours", "activity", OH, "nature views family", 2, 45, 120, 46, "T"),
    ("Ghosts of the Old Harbour Walk", "activity", OH, "history local", 1, 15, 90, 43, "Z"),
    ("Sailmakers' Workshop", "activity", OH, "design history local", 2, 35, 120, 45, "T"),
    ("Saltmarket Cooking School", "activity", SM, "food local markets", 3, 85, 180, 48, "X"),
    ("Vintage Row Shops", "activity", SM, "shopping local design", 1, 25, 60, 42, "S"),
    ("Cheese Cave Tasting", "activity", SM, "food local", 2, 28, 60, 45, "T"),
    ("Saltmarket Antiques Fair", "activity", SM, "shopping history markets", 0, 10, 60, 42, "a"),
    ("Brightwater Surf School", "activity", BW, "beach nature family", 2, 55, 120, 46, "T"),
    ("Tide Pool Rambles", "activity", BW, "nature family beach", 0, 5, 60, 44, "T"),
    ("Sunrise Beach Yoga", "activity", BW, "wellness beach", 1, 15, 60, 45, "U"),
    ("Dune Bike Hire", "activity", BW, "nature family", 1, 20, 120, 41, "T"),
    ("Brightwater Lido", "activity", BW, "wellness beach family", 1, 9, 120, 44, "W"),
    ("Quay Ferry Loop", "activity", LQ, "views family", 1, 8, 60, 43, "T"),
    ("Bathhouse at Lantern Quay", "activity", LQ, "wellness architecture", 3, 60, 120, 47, "W"),
    ("Glassblowing Studio", "activity", LQ, "design art local", 2, 40, 90, 46, "T"),
    ("Harbour Lights Cruise", "activity", LQ, "views nightlife", 2, 35, 90, 44, "Z"),
    ("Lantern Quay Book Barge", "activity", LQ, "shopping local", 0, 12, 45, 45, "S"),
    ("Gull Point Climbing Wall", "activity", GP, "family nature", 1, 22, 90, 42, "W"),
    ("Whale Watch Charters", "activity", GP, "nature views family", 3, 75, 180, 47, "T"),
    ("Lighthouse Mini Golf", "activity", GP, "family", 1, 12, 60, 40, "T"),
    ("Foundry Makers' Market", "activity", FR, "shopping design markets", 1, 30, 75, 46, "a"),
    ("Letterpress Workshop", "activity", FR, "design art", 2, 45, 120, 47, "X"),
    ("Concept Store Crawl", "activity", FR, "shopping design", 2, 60, 90, 44, "S"),
    ("Ceramics Drop-in", "activity", FR, "art design family", 2, 35, 120, 45, "T"),
    ("Foundry Row Street Art Walk", "activity", FR, "art design local", 0, 0, 60, 45, "A"),
    ("Ridge Trail Hike", "activity", HC, "nature views wellness", 0, 0, 150, 47, "P"),
    ("Hillcrest Farm Visit", "activity", HC, "family nature food", 1, 14, 90, 44, "T"),
    ("Forest Bathing Circle", "activity", HC, "wellness nature", 1, 20, 90, 43, "X"),
    ("Northgate Climbing Gym", "activity", NG, "family wellness", 1, 18, 90, 43, "W"),
    ("Records & Relics", "activity", NG, "shopping music local", 1, 20, 45, 44, "S"),
    ("Depot Escape Rooms", "activity", NG, "family local", 2, 30, 60, 42, "W"),
    ("Northgate Bike Tour", "activity", NG, "history local", 1, 25, 120, 43, "T"),
    // ---- night
    ("The Drowned Sailor", "night", OH, "nightlife history local", 1, 18, 90, 44, "N"),
    ("Harbour Jazz Cellar", "night", OH, "music nightlife", 2, 25, 120, 47, "m"),
    ("Lamplighter Wine Bar", "night", OH, "nightlife food", 2, 30, 90, 45, "N"),
    ("Saltmarket Tap Room", "night", SM, "nightlife local food", 1, 16, 90, 43, "N"),
    ("The Brine Cocktail Bar", "night", SM, "nightlife design", 3, 36, 90, 46, "N"),
    ("Bonfire Beach Bar", "night", BW, "nightlife beach music", 1, 20, 120, 42, "N"),
    ("Moonwake Club", "night", BW, "nightlife music", 2, 30, 180, 40, "J"),
    ("Lantern Hall", "night", LQ, "music nightlife", 2, 35, 150, 46, "m"),
    ("Pier Six Karaoke", "night", LQ, "nightlife music family", 1, 15, 90, 39, "N"),
    ("Ferry Lights Rooftop", "night", LQ, "nightlife views", 3, 32, 90, 45, "N"),
    ("Quay Comedy Club", "night", LQ, "nightlife local", 2, 22, 120, 44, "m"),
    ("The Keeper's Arms", "night", GP, "nightlife local history", 1, 14, 90, 43, "N"),
    ("Crucible Club", "night", FR, "nightlife music design", 2, 28, 180, 45, "J"),
    ("The Blueprint Bar", "night", FR, "nightlife design", 3, 34, 90, 47, "N"),
    ("Smelter Sound System", "night", FR, "music nightlife", 2, 24, 150, 44, "m"),
    ("Stargazer Wine Terrace", "night", HC, "views nightlife food", 3, 38, 90, 46, "N"),
    ("Gatehouse Brewery", "night", NG, "nightlife food local", 1, 18, 90, 45, "N"),
    ("Northgate Social", "night", NG, "nightlife music", 1, 16, 120, 42, "J"),
    ("Vinyl Vault Bar", "night", NG, "music nightlife shopping", 1, 15, 90, 44, "N"),
    ("The Signal Box", "night", NG, "nightlife history", 2, 22, 90, 43, "N"),
];

/// (name, earliest start, max walk m, [(tag, weight)])
pub type MemberSeed = (&'static str, i16, i32, &'static [(&'static str, i16)]);

pub struct TripSeed {
    pub title: &'static str,
    pub start_date: (i32, u32, u32),
    pub days: i16,
    pub budget_cents: i32,
    pub pace: &'static str,
    pub mode: &'static str,
    pub stay: &'static str,
    pub members: &'static [MemberSeed],
    /// Saved plan: None = leave unsaved; Some(empty) = run Fold (seed 0) and save its proposal;
    /// otherwise these days of (place name, pinned start).
    pub plan: Option<&'static [&'static [(&'static str, Option<i16>)]]>,
}

pub const TRIPS: &[TripSeed] = &[
    TripSeed {
        title: "Family harbour days",
        start_date: (2026, 7, 9),
        days: 4,
        budget_cents: 9000,
        pace: "relaxed",
        mode: "transit",
        stay: "Gull Point Family Suites",
        members: &[
            ("Dana", 480, 8000, &[("history", 3), ("architecture", 2), ("food", 1)]),
            ("Theo", 450, 10000, &[("nature", 3), ("beach", 2), ("views", 1)]),
            ("Ava", 540, 4000, &[("family", 3), ("beach", 3), ("shopping", 1)]),
            ("Leo", 660, 6000, &[("music", 3), ("nightlife", 2), ("design", 1)]),
        ],
        plan: None,
    },
    TripSeed {
        title: "Slow food weekend",
        start_date: (2026, 3, 13),
        days: 3,
        budget_cents: 21200,
        pace: "balanced",
        mode: "walk",
        stay: "Harbour Lantern Inn",
        members: &[
            ("Joss", 510, 5000, &[("food", 3), ("art", 2), ("coffee", 1)]),
            ("Mara", 615, 8000, &[("food", 3), ("markets", 2), ("wellness", 2)]),
        ],
        plan: Some(&[]),
    },
    TripSeed {
        title: "Two-day design sprint",
        start_date: (2026, 4, 13),
        days: 2,
        budget_cents: 15000,
        pace: "packed",
        mode: "transit",
        stay: "Foundry Loft Hotel",
        members: &[
            ("Rin", 480, 9000, &[("design", 3), ("architecture", 3), ("art", 2), ("coffee", 2)]),
            ("Sol", 540, 8000, &[("design", 2), ("shopping", 2), ("art", 1), ("nightlife", 2)]),
        ],
        // Monday 13 April: the Foundry Design Museum is closed on Mondays (the demo's conflict).
        plan: Some(&[
            &[
                ("Anvil Coffee Roasters", None),
                ("Foundry Design Museum", None),
                ("Weaver's Row Facades", None),
                ("Concept Store Crawl", None),
                ("Rivet Ramen", None),
                ("The Blueprint Bar", None),
            ],
            &[
                ("Slag & Sugar Patisserie", None),
                ("Steelworks Hall", None),
                ("Loom Cafe", None),
                ("Ceramics Drop-in", None),
                ("Foundry Row Street Art Walk", None),
                ("Smelter Sound System", Some(1200)),
            ],
        ]),
    },
];
