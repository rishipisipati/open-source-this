//! Deterministic fictional corpus: "Harrow Bay Freight v. Coldwater Logistics". Fixed seed, every
//! address on a reserved `.example` domain, names from neutral lists. Produces mailbox copies
//! (exact dups), threads (10% header-stripped), forwards, draft memos (near-dups), attachments
//! (some recurring), privileged threads (some unmarked), law-firm/"legal" traps, responsive topics
//! and ~40 planted hot documents, with ground truth per message.

use rand_chacha::rand_core::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;

pub const MATTER_NAME: &str = "Harrow Bay Freight v. Coldwater Logistics";
/// 2024-01-01T00:00:00Z; the corpus spans 18 months.
pub const START: i64 = 1_704_067_200;
pub const SPAN: i64 = 547 * 24 * 3600;

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawAttachment {
    pub filename: String,
    pub mime: String,
    pub text: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Truth {
    pub responsive: bool,
    pub privileged: bool,
    pub hot: bool,
    pub topic: &'static str,
    pub thread_key: Option<String>,
    pub near_dup_key: Option<String>,
}

/// One mailbox copy of a message (shared by the generator and the Maildir import).
#[derive(Debug, Clone, PartialEq)]
pub struct RawMessage {
    pub custodian: usize,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub subject: String,
    pub from: Option<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub bcc: Vec<Person>,
    /// Unix seconds.
    pub date: Option<i64>,
    pub body: String,
    pub attachments: Vec<RawAttachment>,
    pub truth: Option<Truth>,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Corpus {
    pub matter_name: String,
    pub custodians: Vec<Person>,
    pub messages: Vec<RawMessage>,
}

struct Rng(ChaCha8Rng);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.0.next_u64() as f64 / u64::MAX as f64) < p
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }
}

const FIRST: [&str; 40] = [
    "Avery", "Blair", "Casey", "Dana", "Ellis", "Finley", "Gray", "Harper", "Indra", "Jordan",
    "Kai", "Logan", "Morgan", "Noel", "Oakley", "Parker", "Quinn", "Reese", "Sasha", "Tatum",
    "Uma", "Val", "Wren", "Yael", "Zion", "Arlo", "Bria", "Cyrus", "Delia", "Emeka", "Farah",
    "Gideon", "Hana", "Ivo", "Juno", "Kenji", "Lena", "Milo", "Nadia", "Omar",
];
const LAST: [&str; 40] = [
    "Abbot",
    "Brandt",
    "Castell",
    "Dunmore",
    "Everly",
    "Fairweather",
    "Galloway",
    "Hartigan",
    "Ingram",
    "Jessup",
    "Kowal",
    "Lindgren",
    "Merrow",
    "Northcott",
    "Oyelaran",
    "Pruitt",
    "Quarles",
    "Radley",
    "Sorensen",
    "Thackeray",
    "Ulloa",
    "Vance",
    "Whitcombe",
    "Yarrow",
    "Zeller",
    "Ashdown",
    "Birch",
    "Calloway",
    "Delacroix",
    "Eastman",
    "Fenwick",
    "Greer",
    "Holloway",
    "Ishikawa",
    "Jaramillo",
    "Kestrel",
    "Lockridge",
    "Mabry",
    "Nakashima",
    "Ormsby",
];
const ROLES: [&str; 8] = [
    "Operations",
    "Operations",
    "Operations",
    "Finance",
    "Sales",
    "Executive",
    "IT",
    "HR",
];

#[derive(Clone, Copy, PartialEq)]
enum Topic {
    Delays,
    Penalty,
    Invoices,
    Privileged,
    Lunch,
    It,
    Hr,
    OtherCustomer,
    Newsletter,
    LegalUnrelated,
    Vendor,
}

impl Topic {
    fn name(self) -> &'static str {
        match self {
            Topic::Delays => "shipment_delays",
            Topic::Penalty => "penalty_clause",
            Topic::Invoices => "disputed_invoices",
            Topic::Privileged => "privileged_counsel",
            Topic::Lunch => "lunch",
            Topic::It => "it_ticket",
            Topic::Hr => "hr_announcement",
            Topic::OtherCustomer => "other_customer",
            Topic::Newsletter => "law_newsletter",
            Topic::LegalUnrelated => "legal_unrelated",
            Topic::Vendor => "vendor_rates",
        }
    }
    fn responsive(self) -> bool {
        matches!(
            self,
            Topic::Delays | Topic::Penalty | Topic::Invoices | Topic::Privileged
        )
    }
    fn subjects(self) -> &'static [&'static str] {
        match self {
            Topic::Delays => &[
                "Harrow Bay containers held at port",
                "Revised ETA for Harrow Bay shipment",
                "Berth delay - Harrow Bay order {po}",
                "Missed delivery window {po}",
                "Shipment status for Harrow Bay",
            ],
            Topic::Penalty => &[
                "Penalty clause exposure",
                "Late delivery penalties under the MSA",
                "Section 9.2 liquidated damages",
                "Harrow Bay penalty calculation",
            ],
            Topic::Invoices => &[
                "Disputed invoice {inv}",
                "Harrow Bay short-pay on {inv}",
                "Credit memo request {inv}",
                "Invoice reconciliation - Harrow Bay",
            ],
            Topic::Privileged => &[
                "Harrow Bay claim - strategy",
                "Draft response to Harrow Bay demand letter",
                "Litigation hold questions",
                "Counsel review of delay notices",
            ],
            Topic::Lunch => &[
                "Lunch Friday?",
                "Team lunch order",
                "Birthday cake in the break room",
                "Coffee machine on 3",
            ],
            Topic::It => &[
                "Ticket {tk}: VPN not connecting",
                "Ticket {tk}: password reset",
                "Printer on dock 2 offline",
                "Laptop refresh schedule",
            ],
            Topic::Hr => &[
                "Open enrollment reminder",
                "Holiday schedule",
                "Updated travel policy",
                "Welcome our new dispatch lead",
            ],
            Topic::OtherCustomer => &[
                "Northgate Retail weekly volumes",
                "Fernhill Foods reefer booking",
                "Quote request - Fernhill Foods",
                "Northgate pallet count",
            ],
            Topic::Newsletter => &[
                "Pellmaw Law logistics briefing",
                "Pellmaw Law quarterly newsletter",
            ],
            Topic::LegalUnrelated => &[
                "Is the new yard truck street legal?",
                "Legal pad order for the dock office",
                "Parking permit for the yard",
            ],
            Topic::Vendor => &[
                "Portline rate update",
                "Bluecrate pallet pricing",
                "Fuel surcharge notice",
            ],
        }
    }
    fn sentences(self) -> &'static [&'static str] {
        match self {
            Topic::Delays => &[
                "The Harrow Bay containers are still held at the port because the berth allocation slipped again.",
                "Our carrier cannot confirm a slot before {date}, so order {po} will miss the delivery window.",
                "Dispatch says the reefer units for {po} were rolled to the next vessel.",
                "We need to tell Harrow Bay about the revised ETA before they escalate.",
                "The shipment delay is now nine days past the date in the schedule.",
                "Customs released the paperwork but the trucks were reassigned to another lane.",
                "I have attached the updated tracking export for the delayed loads.",
                "Harrow Bay called twice today asking why the containers have not moved.",
                "If the pallets are not on the road by {date} the whole batch is late.",
                "Can operations confirm how many of the forty containers actually shipped on time?",
            ],
            Topic::Penalty => &[
                "Under section 9.2 the penalty clause applies once a delivery is more than five days late.",
                "Finance estimates the liquidated damages at {amt} if every delayed load counts.",
                "The penalty clause caps exposure at ten percent of the monthly invoice.",
                "Harrow Bay is reading the late delivery penalties to include the reefer surcharge.",
                "We should model the penalty under both readings of the master services agreement.",
                "Sales promised Harrow Bay the penalty would be waived for the March loads.",
                "Our position is that the port delay is a force majeure event under the contract.",
            ],
            Topic::Invoices => &[
                "Harrow Bay short-paid invoice {inv} by {amt} and cited the shipment delays.",
                "The disputed invoices total {amt} across the spring billing cycle.",
                "Please hold the credit memo for {inv} until we agree on the delay days.",
                "Accounts receivable flagged {inv} as disputed in the aging report.",
                "Their remittance note says the deduction is for late delivery penalties.",
                "I reconciled the invoice lines against the bills of lading and found two mismatches.",
            ],
            Topic::Privileged => &[
                "Before we respond to the demand letter I want counsel to review the delay notices.",
                "Please treat this as a request for legal advice on our exposure under the MSA.",
                "Outside counsel suggests we preserve all dispatch logs for the Harrow Bay lanes.",
                "Here is my draft analysis of the penalty clause for your review.",
                "We should discuss whether the force majeure argument holds given the emails from March.",
                "I have outlined the litigation hold scope for operations and finance.",
            ],
            Topic::Lunch => &[
                "Anyone want to grab lunch on Friday at the place near the depot?",
                "I am ordering sandwiches for the team, reply with your choice by noon.",
                "There is leftover cake in the break room for anyone on the late shift.",
                "The coffee machine on the third floor is fixed again.",
                "Let's do tacos this time since we had pizza last week.",
            ],
            Topic::It => &[
                "Your ticket {tk} has been received and assigned to the service desk.",
                "Please restart the laptop and try connecting to the VPN again.",
                "The printer on dock 2 needs a new toner cartridge.",
                "Laptop refreshes for the dispatch team are scheduled for next month.",
                "We will apply security updates to the warehouse terminals tonight.",
            ],
            Topic::Hr => &[
                "Open enrollment for benefits closes at the end of the month.",
                "The office will be closed for the holiday on the dates listed below.",
                "The updated travel policy requires approval for trips over three days.",
                "Please welcome our new dispatch lead who joins the night shift.",
                "Remember to submit your timesheets by Friday afternoon.",
            ],
            Topic::OtherCustomer => &[
                "Northgate Retail volumes are up eight percent this week.",
                "Fernhill Foods wants a reefer booking for the coastal lane.",
                "Can you send Fernhill Foods a quote for two weekly pickups?",
                "Northgate asked for a revised pallet count on their standing order.",
                "The Northgate account renewal looks on track for the fall.",
            ],
            Topic::Newsletter => &[
                "In this issue: recent developments in freight contract law and carrier liability.",
                "Our logistics practice group summarises new rules on demurrage and detention.",
                "Register for our webinar on supply chain disputes next month.",
                "This newsletter is general information for clients and friends of the firm.",
            ],
            Topic::LegalUnrelated => &[
                "Is the new yard truck street legal or does it need a permit first?",
                "We are out of legal pads in the dock office again.",
                "The yard truck needs plates before it goes on the public road.",
                "Please order a box of legal size folders for the archive room.",
            ],
            Topic::Vendor => &[
                "Portline is raising the fuel surcharge starting next quarter.",
                "Bluecrate sent updated pallet pricing for the summer.",
                "The new rate card applies to all bookings after the first of the month.",
                "Please confirm the volume tier so we can lock in the rate.",
            ],
        }
    }
}

const HOT_LINES: [&str; 5] = [
    "Honestly we knew in February the Harrow Bay containers would miss the March window and chose not to tell them.",
    "Do not mention the reassigned trucks to Harrow Bay; blame the port in the notice.",
    "If they find out we moved their slot to Northgate the penalty clause is the least of our problems.",
    "Hold the delay notice until after invoice {inv} clears.",
    "Delete the old dispatch schedule before anyone asks for it.",
];

struct Gen {
    r: Rng,
    custodians: Vec<Person>,
    roles: Vec<&'static str>,
    harrow: Vec<Person>,
    counsel: Vec<Person>,
    vendors: Vec<Person>,
    customers: Vec<Person>,
    newsletter: Person,
    out: Vec<RawMessage>,
    size: usize,
    seq: u64,
    hot_left: usize,
    hot_p: f64,
}

fn person(first: &str, last: &str, domain: &str) -> Person {
    Person {
        name: format!("{first} {last}"),
        email: format!("{}.{}@{domain}", first.to_lowercase(), last.to_lowercase()),
    }
}

impl Gen {
    fn fill(&mut self, s: &str) -> String {
        let mut out = s.to_string();
        for (k, v) in [
            ("{po}", format!("PO-{}", 40_000 + self.r.below(9_000))),
            ("{inv}", format!("INV-{}", 7_000 + self.r.below(2_000))),
            ("{tk}", format!("{}", 31_000 + self.r.below(5_000))),
            (
                "{amt}",
                format!("${},{:03}", 10 + self.r.below(380), self.r.below(1000)),
            ),
            (
                "{date}",
                format!(
                    "{} {}",
                    ["March", "April", "May", "June", "July"][self.r.below(5)],
                    1 + self.r.below(28)
                ),
            ),
        ] {
            while out.contains(k) {
                out = out.replacen(k, &v, 1);
            }
        }
        out
    }

    fn sentences(&mut self, t: Topic, lo: usize, hi: usize) -> String {
        let n = self.r.range(lo, hi);
        let pool = t.sentences();
        let start = self.r.below(pool.len());
        let mut s: Vec<String> = Vec::new();
        for i in 0..n {
            let base = pool[(start + i * (1 + self.r.below(2))) % pool.len()];
            s.push(self.fill(base));
        }
        s.join(" ")
    }

    fn signature(&mut self, p: &Person, ix: Option<usize>) -> String {
        let title = ix.map_or("Coldwater Logistics", |i| self.roles[i]);
        format!("\n\n--\n{}\n{}\nColdwater Logistics", p.name, title)
    }

    fn mailboxes(&mut self, from: &Person, rcpts: &[Person]) -> Vec<usize> {
        let mut boxes = Vec::new();
        if let Some(i) = self.custodians.iter().position(|c| c == from) {
            boxes.push(i);
        }
        for r in rcpts {
            if let Some(i) = self.custodians.iter().position(|c| c == r) {
                if !boxes.contains(&i) && (boxes.is_empty() || self.r.chance(0.32)) {
                    boxes.push(i);
                }
            }
        }
        boxes
    }

    fn emit(&mut self, m: RawMessage, rcpts: &[Person]) {
        let Some(from) = m.from.clone() else {
            return;
        };
        for b in self.mailboxes(&from, rcpts) {
            if self.out.len() >= self.size {
                return;
            }
            let mut c = m.clone();
            c.custodian = b;
            self.out.push(c);
        }
    }

    fn pick_topic(&mut self) -> Topic {
        let x = self.r.below(1000);
        match x {
            0..=39 => Topic::Delays,
            40..=64 => Topic::Penalty,
            65..=89 => Topic::Invoices,
            90..=111 => Topic::Privileged,
            112..=279 => Topic::Lunch,
            280..=459 => Topic::It,
            460..=599 => Topic::Hr,
            600..=799 => Topic::OtherCustomer,
            800..=824 => Topic::Newsletter,
            825..=874 => Topic::LegalUnrelated,
            _ => Topic::Vendor,
        }
    }

    fn internal(&mut self, n: usize, not: &Person) -> Vec<Person> {
        let mut v = Vec::new();
        while v.len() < n {
            let c = self.custodians[1 + self.r.below(self.custodians.len() - 1)].clone();
            if &c != not && !v.contains(&c) {
                v.push(c);
            }
        }
        v
    }

    fn participants(&mut self, t: Topic) -> (Person, Vec<Person>, Vec<Person>) {
        let sender = self.custodians[1 + self.r.below(self.custodians.len() - 1)].clone();
        match t {
            Topic::Delays
            | Topic::Penalty
            | Topic::Invoices
            | Topic::OtherCustomer
            | Topic::Vendor => {
                let ext = match t {
                    Topic::OtherCustomer => self.r.pick(&self.customers.clone()).clone(),
                    Topic::Vendor => self.r.pick(&self.vendors.clone()).clone(),
                    _ => self.r.pick(&self.harrow.clone()).clone(),
                };
                let n_int = self.r.below(3);
                let mut to = vec![];
                if self.r.chance(0.5) {
                    to.push(ext);
                }
                to.extend(self.internal(n_int.max(usize::from(to.is_empty())), &sender));
                let ncc = self.r.below(3);
                let cc = self
                    .internal(ncc, &sender)
                    .into_iter()
                    .filter(|p| !to.contains(p))
                    .collect();
                (sender, to, cc)
            }
            Topic::Privileged => {
                let inhouse = self.custodians[0].clone();
                let mut to = vec![inhouse];
                if self.r.chance(0.6) {
                    to.push(self.r.pick(&self.counsel.clone()).clone());
                }
                let ncc = self.r.below(2);
                let cc = self
                    .internal(ncc, &sender)
                    .into_iter()
                    .filter(|p| !to.contains(p))
                    .collect();
                (sender, to, cc)
            }
            Topic::Newsletter => {
                let n = 1 + self.r.below(4);
                let nl = self.newsletter.clone();
                let to = self.internal(n, &nl);
                (self.newsletter.clone(), to, vec![])
            }
            _ => {
                let n = 1 + self.r.below(4);
                (sender.clone(), self.internal(n, &sender), vec![])
            }
        }
    }

    fn attachments(&mut self, t: Topic) -> Vec<RawAttachment> {
        if !self.r.chance(0.15) {
            return vec![];
        }
        let n = 1 + usize::from(self.r.chance(0.3)) + usize::from(self.r.chance(0.15));
        (0..n)
            .map(|_| {
                if self.r.chance(0.3) {
                    let k = self.r.below(4);
                    return recurring(k);
                }
                match self.r.below(4) {
                    0 => {
                        let mut csv = String::from("invoice,po,amount,status\n");
                        for _ in 0..self.r.range(3, 8) {
                            let line = self.fill("{inv},{po},{amt},open\n");
                            csv.push_str(&line);
                        }
                        RawAttachment {
                            filename: format!("invoice_lines_{}.csv", self.r.below(900) + 100),
                            mime: "text/csv".into(),
                            text: csv,
                            note: None,
                        }
                    }
                    1 => {
                        let body = self.sentences(t, 3, 6);
                        RawAttachment {
                            filename: format!("notes_{}.txt", self.r.below(900) + 100),
                            mime: "text/plain".into(),
                            text: body,
                            note: None,
                        }
                    }
                    2 => {
                        let body = self.sentences(t, 2, 4);
                        RawAttachment {
                            filename: "agenda.md".into(),
                            mime: "text/markdown".into(),
                            text: format!("# Agenda\n\n- {body}\n"),
                            note: None,
                        }
                    }
                    _ => {
                        let body = self.sentences(t, 4, 7);
                        docx(
                            &format!("Contract_Draft_{}.docx", self.r.below(90) + 10),
                            &body,
                        )
                    }
                }
            })
            .collect()
    }

    fn next_mid(&mut self) -> String {
        self.seq += 1;
        format!(
            "<{}.{:08x}@mail.coldwater.example>",
            self.seq,
            self.r.0.next_u32()
        )
    }

    fn thread(&mut self, tix: usize) {
        let t = self.pick_topic();
        let len = match self.r.below(100) {
            0..=39 => 1,
            40..=74 => self.r.range(2, 4),
            75..=94 => self.r.range(5, 10),
            _ => self.r.range(11, 25),
        };
        let len = if matches!(t, Topic::Newsletter) {
            1
        } else {
            len
        };
        let stripped = self.r.chance(0.10);
        let marked = t == Topic::Privileged && self.r.chance(0.6);
        let key = format!("t{tix}");
        let subj_t = *self.r.pick(t.subjects());
        let subj0 = self.fill(subj_t);
        let (from0, to0, cc0) = self.participants(t);
        let mut date = START + (self.r.0.next_u64() % (SPAN as u64 - 30 * 86_400)) as i64;
        let mut msgs: Vec<RawMessage> = Vec::new();
        for k in 0..len {
            if self.out.len() >= self.size {
                return;
            }
            let hot = t.responsive()
                && t != Topic::Privileged
                && self.hot_left > 0
                && self.r.chance(self.hot_p);
            if hot {
                self.hot_left -= 1;
            }
            let mut text = self.sentences(t, 3, 8);
            if hot {
                let hl = *self.r.pick(&HOT_LINES);
                let h = self.fill(hl);
                text = format!("{text} {h}");
            }
            if marked {
                text =
                    format!("PRIVILEGED & CONFIDENTIAL - ATTORNEY-CLIENT COMMUNICATION\n\n{text}");
            }
            let (m, rcpts) = if k == 0 {
                let sig_ix = self.custodians.iter().position(|c| *c == from0);
                let sig = if t == Topic::Newsletter {
                    "\n\nPellmaw Law LLP".to_string()
                } else {
                    self.signature(&from0, sig_ix)
                };
                let mid = (!stripped).then(|| self.next_mid());
                let mut all = to0.clone();
                all.extend(cc0.iter().cloned());
                (
                    RawMessage {
                        custodian: 0,
                        message_id: mid,
                        in_reply_to: None,
                        references: vec![],
                        subject: subj0.clone(),
                        from: Some(from0.clone()),
                        to: to0.clone(),
                        cc: cc0.clone(),
                        bcc: vec![],
                        date: Some(date),
                        body: format!("{text}{sig}"),
                        attachments: self.attachments(t),
                        truth: None,
                        source_path: None,
                    },
                    all,
                )
            } else {
                let pi = if self.r.chance(0.8) {
                    msgs.len() - 1
                } else {
                    self.r.below(msgs.len())
                };
                let parent = msgs[pi].clone();
                date += 600 + (self.r.0.next_u64() % (3 * 86_400)) as i64;
                let forward = self.r.chance(0.1);
                let Some(pfrom) = parent.from.clone() else {
                    continue;
                };
                let mut pool: Vec<Person> = parent
                    .to
                    .iter()
                    .chain(parent.cc.iter())
                    .filter(|p| self.custodians.contains(p))
                    .cloned()
                    .collect();
                if pool.is_empty() {
                    pool.push(self.custodians[1 + self.r.below(self.custodians.len() - 1)].clone());
                }
                let from = self.r.pick(&pool).clone();
                let (to, cc, subject, attachments, body_tail) = if forward {
                    let to = self.internal(1, &from);
                    let tail = format!(
                        "\n\n---------- Forwarded message ----------\nFrom: {} <{}>\nSubject: {}\n\n{}",
                        pfrom.name, pfrom.email, parent.subject, parent.body
                    );
                    (
                        to,
                        vec![],
                        format!("Fwd: {}", parent.subject),
                        parent.attachments.clone(),
                        tail,
                    )
                } else {
                    let mut to = vec![pfrom.clone()];
                    let mut cc = vec![];
                    if self.r.chance(0.5) {
                        cc = parent
                            .to
                            .iter()
                            .chain(parent.cc.iter())
                            .filter(|p| **p != from && **p != pfrom)
                            .cloned()
                            .collect();
                    }
                    to.retain(|p| *p != from);
                    if to.is_empty() {
                        to = self.internal(1, &from);
                    }
                    let quoted: String = parent.body.lines().map(|l| format!("> {l}\n")).collect();
                    let tail = format!(
                        "\n\nOn {}, {} wrote:\n{}",
                        fmt_date(parent.date.unwrap_or(date)),
                        pfrom.name,
                        quoted.trim_end()
                    );
                    let subj = if parent.subject.to_lowercase().starts_with("re:") {
                        parent.subject.clone()
                    } else {
                        format!("RE: {}", parent.subject)
                    };
                    (to, cc, subj, vec![], tail)
                };
                let note = if forward {
                    self.sentences(t, 1, 1)
                } else {
                    self.sentences(t, 1, 4)
                };
                let note = if hot { text.clone() } else { note };
                let sig_ix = self.custodians.iter().position(|c| *c == from);
                let sig = self.signature(&from, sig_ix);
                let mut refs = parent.references.clone();
                if let Some(pm) = &parent.message_id {
                    refs.push(pm.clone());
                }
                let mid = (!stripped).then(|| self.next_mid());
                let mut all = to.clone();
                all.extend(cc.iter().cloned());
                (
                    RawMessage {
                        custodian: 0,
                        message_id: mid,
                        in_reply_to: if forward || stripped {
                            None
                        } else {
                            parent.message_id.clone()
                        },
                        references: if stripped { vec![] } else { refs },
                        subject,
                        from: Some(from),
                        to,
                        cc,
                        bcc: vec![],
                        date: Some(date),
                        body: format!(
                            "{}{sig}{body_tail}",
                            if marked {
                                format!("PRIVILEGED & CONFIDENTIAL\n\n{note}")
                            } else {
                                note
                            }
                        ),
                        attachments,
                        truth: None,
                        source_path: None,
                    },
                    all,
                )
            };
            let mut m = m;
            m.truth = Some(Truth {
                responsive: t.responsive(),
                privileged: t == Topic::Privileged,
                hot,
                topic: t.name(),
                thread_key: (len > 1).then(|| key.clone()),
                near_dup_key: None,
            });
            msgs.push(m.clone());
            self.emit(m, &rcpts);
        }
    }

    /// Draft memo versions: near-duplicates with small edits, each version a new message with the
    /// draft also attached as a contract draft.
    fn drafts(&mut self, dix: usize) {
        let t = *self.r.pick(&[
            Topic::Penalty,
            Topic::Delays,
            Topic::OtherCustomer,
            Topic::Hr,
        ]);
        let base = self.sentences(t, 8, 12);
        let (from, to, cc) = self.participants(if t == Topic::Penalty {
            Topic::Delays
        } else {
            t
        });
        let mut date = START + (self.r.0.next_u64() % (SPAN as u64 - 30 * 86_400)) as i64;
        let title = self
            .r
            .pick(&[
                "Delay summary memo",
                "Rate review memo",
                "Account plan",
                "Process note",
            ])
            .to_string();
        let mut text = base;
        for v in 1..=self.r.range(2, 4) {
            if self.out.len() >= self.size {
                return;
            }
            if v > 1 {
                let w: Vec<&str> = text.split(' ').collect();
                let i = self.r.below(w.len());
                let mut w2: Vec<String> = w.iter().map(|s| s.to_string()).collect();
                w2[i] = format!("{} (revised)", w2[i]);
                text = w2.join(" ");
                date += 86_400;
            }
            let sig_ix = self.custodians.iter().position(|c| *c == from);
            let sig = self.signature(&from, sig_ix);
            let m = RawMessage {
                custodian: 0,
                message_id: Some(self.next_mid()),
                in_reply_to: None,
                references: vec![],
                subject: format!("Draft: {title} v{v}"),
                from: Some(from.clone()),
                to: to.clone(),
                cc: cc.clone(),
                bcc: vec![],
                date: Some(date),
                body: format!("Draft v{v} below for comments.\n\n{text}{sig}"),
                attachments: vec![docx(
                    &format!("{}_v{v}.docx", title.replace(' ', "_")),
                    &text,
                )],
                truth: Some(Truth {
                    responsive: t.responsive(),
                    privileged: false,
                    hot: false,
                    topic: t.name(),
                    thread_key: None,
                    near_dup_key: Some(format!("d{dix}")),
                }),
                source_path: None,
            };
            let mut all = to.clone();
            all.extend(cc.iter().cloned());
            self.emit(m, &all);
        }
    }
}

fn docx(filename: &str, text: &str) -> RawAttachment {
    RawAttachment {
        filename: filename.into(),
        mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into(),
        text: text.into(),
        note: Some(".docx stored as extracted text; binary extraction is out of scope".into()),
    }
}

fn recurring(k: usize) -> RawAttachment {
    match k {
        0 => RawAttachment {
            filename: "Coldwater_Rate_Card_2025.csv".into(),
            mime: "text/csv".into(),
            text: "lane,mode,rate_per_pallet\ncoastal,reefer,84.00\ncoastal,dry,61.50\ninland,dry,48.25\nport-drayage,container,310.00\n".into(),
            note: None,
        },
        1 => RawAttachment {
            filename: "Holiday_Schedule.txt".into(),
            mime: "text/plain".into(),
            text: "Office closures: New Year's Day, Memorial Day, Independence Day, Labor Day, Thanksgiving, Christmas Day. Dispatch runs a skeleton crew on each.".into(),
            note: None,
        },
        2 => RawAttachment {
            filename: "IT_Acceptable_Use_Policy.md".into(),
            mime: "text/markdown".into(),
            text: "# Acceptable use\n\nCompany laptops are for business use. Report lost devices to the service desk within one hour. Do not install unapproved software.\n".into(),
            note: None,
        },
        _ => docx(
            "MSA_Harrow_Bay_Executed.docx",
            "Master Services Agreement between Coldwater Logistics and Harrow Bay Freight. Section 9.2 Late Delivery: where a delivery is more than five days late, liquidated damages of two percent of the affected invoice per day apply, capped at ten percent of the monthly invoice. Section 14 Force Majeure: port closures and berth delays outside the carrier's control excuse performance.",
        ),
    }
}

pub fn fmt_date(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0)
        .map_or_else(String::new, |d| d.format("%a, %d %b %Y %H:%M").to_string())
}

/// Generate the corpus: exactly `size` message copies (mailbox documents), deterministic in `seed`.
pub fn generate(seed: u64, size: usize) -> Corpus {
    let mut r = Rng(ChaCha8Rng::seed_from_u64(seed));
    let mut used = std::collections::HashSet::new();
    let mut custodians = vec![Person {
        name: "Marta Okafor".into(),
        email: "marta.okafor@coldwater.example".into(),
    }];
    let mut roles = vec!["In-house Counsel"];
    let mut fresh = |r: &mut Rng, domain: &str| loop {
        let (f, l) = (FIRST[r.below(40)], LAST[r.below(40)]);
        if used.insert((f, l)) {
            return person(f, l, domain);
        }
    };
    for i in 0..23 {
        custodians.push(fresh(&mut r, "coldwater.example"));
        roles.push(ROLES[i % ROLES.len()]);
    }
    let harrow = (0..4).map(|_| fresh(&mut r, "harrowbay.example")).collect();
    let counsel = (0..2)
        .map(|_| fresh(&mut r, "pellmaw-law.example"))
        .collect();
    let vendors = vec![
        fresh(&mut r, "portline.example"),
        fresh(&mut r, "bluecrate.example"),
    ];
    let customers = vec![
        fresh(&mut r, "northgate-retail.example"),
        fresh(&mut r, "fernhill-foods.example"),
    ];
    let hot_target = (size * 40 / 20_000).max(2);
    let mut g = Gen {
        r,
        custodians,
        roles,
        harrow,
        counsel,
        vendors,
        customers,
        newsletter: Person {
            name: "Pellmaw Law Briefings".into(),
            email: "news@pellmaw-law.example".into(),
        },
        out: Vec::with_capacity(size),
        size,
        seq: 0,
        hot_left: hot_target,
        // ~9% of messages are responsive non-privileged; spread the planted hot docs over them.
        hot_p: (hot_target as f64 / (size as f64 * 0.07)).min(1.0),
    };
    let (mut tix, mut dix) = (0, 0);
    while g.out.len() < size {
        if g.r.chance(0.04) {
            g.drafts(dix);
            dix += 1;
        } else {
            g.thread(tix);
            tix += 1;
        }
    }
    // Mailbox order: by custodian, then date (as a mail export would list them).
    let mut messages = g.out;
    messages.sort_by_key(|m| (m.custodian, m.date));
    Corpus {
        matter_name: MATTER_NAME.into(),
        custodians: g.custodians,
        messages,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_fictional_and_shaped() {
        let a = generate(42, 2000);
        let b = generate(42, 2000);
        assert_eq!(a.messages, b.messages);
        assert_eq!(a.messages.len(), 2000);
        assert_eq!(a.custodians.len(), 24);
        for m in &a.messages {
            for p in m.from.iter().chain(&m.to).chain(&m.cc) {
                assert!(p.email.ends_with(".example"), "{}", p.email);
            }
        }
        let t = |f: fn(&Truth) -> bool| {
            a.messages
                .iter()
                .filter(|m| m.truth.as_ref().is_some_and(f))
                .count() as f64
                / 2000.0
        };
        let resp = t(|t| t.responsive);
        let privd = t(|t| t.privileged);
        assert!((0.06..0.25).contains(&resp), "responsive {resp}");
        assert!((0.01..0.08).contains(&privd), "privileged {privd}");
        let hot = a
            .messages
            .iter()
            .filter(|m| m.truth.as_ref().is_some_and(|t| t.hot))
            .count();
        assert!(hot >= 2, "hot {hot}");
        let with_att = a
            .messages
            .iter()
            .filter(|m| !m.attachments.is_empty())
            .count() as f64
            / 2000.0;
        assert!((0.05..0.3).contains(&with_att), "attachments {with_att}");
        let stripped = a.messages.iter().filter(|m| m.message_id.is_none()).count();
        assert!(stripped > 0);
        // Exact copies: the same message id in several mailboxes.
        let mut ids: Vec<&str> = a
            .messages
            .iter()
            .filter_map(|m| m.message_id.as_deref())
            .collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        let dup_share = 1.0 - ids.len() as f64 / n as f64;
        assert!((0.1..0.45).contains(&dup_share), "dup share {dup_share}");
        assert_ne!(generate(43, 200).messages, generate(42, 200).messages);
    }
}
