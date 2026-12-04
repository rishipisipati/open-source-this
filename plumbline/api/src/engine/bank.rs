//! Plain input structs describing the blueprint and the bank as the engine sees them.

use super::types::ItemStatus;

#[derive(Debug, Clone)]
pub struct DomainSpec {
    pub id: i64,
    pub name: String,
    /// Basis points (weights sum to 10000).
    pub weight_bp: i32,
    pub position: i16,
    pub prior_p: f64,
    pub prior_r_pb: f64,
}

#[derive(Debug, Clone)]
pub struct BlueprintSpec {
    /// Domains in display (position) order.
    pub domains: Vec<DomainSpec>,
    pub target_p_min: f64,
    pub target_p_max: f64,
    pub kr20_target: f64,
    pub max_exposure: i64,
}

impl BlueprintSpec {
    pub fn domain(&self, id: i64) -> Option<&DomainSpec> {
        self.domains.iter().find(|d| d.id == id)
    }

    pub fn domain_name(&self, id: i64) -> String {
        self.domain(id).map_or_else(|| format!("domain {id}"), |d| d.name.clone())
    }

    pub fn in_band(&self, p: f64) -> bool {
        p >= self.target_p_min && p <= self.target_p_max
    }

    /// Largest-remainder apportionment of `length` slots by domain weight.
    /// Returned in domain order; ties on the remainder go to the earlier domain.
    pub fn quotas(&self, length: i32) -> Vec<(i64, i32)> {
        let total_w: i64 = self.domains.iter().map(|d| i64::from(d.weight_bp.max(0))).sum();
        if total_w == 0 || length <= 0 {
            return self.domains.iter().map(|d| (d.id, 0)).collect();
        }
        let len = i64::from(length);
        let mut rows: Vec<(usize, i64, i64)> = self
            .domains
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let num = i64::from(d.weight_bp.max(0)) * len;
                (i, num / total_w, num % total_w)
            })
            .collect();
        let assigned: i64 = rows.iter().map(|r| r.1).sum();
        let mut left = len - assigned;
        let mut by_rem: Vec<usize> = (0..rows.len()).collect();
        by_rem.sort_by(|&a, &b| rows[b].2.cmp(&rows[a].2).then(a.cmp(&b)));
        let mut idx = 0;
        while left > 0 && !by_rem.is_empty() {
            let r = by_rem[idx % by_rem.len()];
            rows[r].1 += 1;
            left -= 1;
            idx += 1;
        }
        rows.iter().map(|(i, q, _)| (self.domains[*i].id, *q as i32)).collect()
    }
}

/// One bank item with its effective statistics (pooled history or domain prior).
#[derive(Debug, Clone)]
pub struct BankItem {
    pub id: i64,
    pub code: String,
    pub domain_id: i64,
    pub status: ItemStatus,
    pub p: f64,
    pub r_pb: f64,
    /// True when p / r_pb are domain priors (not enough history).
    pub estimated: bool,
    pub exposure: i64,
}

impl BankItem {
    pub fn over_exposed(&self, bp: &BlueprintSpec) -> bool {
        self.exposure > bp.max_exposure
    }
}

/// Symmetric enemy relation for a set of items.
#[derive(Debug, Clone, Default)]
pub struct Enemies {
    pairs: std::collections::BTreeSet<(i64, i64)>,
}

impl Enemies {
    pub fn new(pairs: impl IntoIterator<Item = (i64, i64)>) -> Self {
        Enemies { pairs: pairs.into_iter().map(|(a, b)| if a < b { (a, b) } else { (b, a) }).filter(|(a, b)| a != b).collect() }
    }

    pub fn are_enemies(&self, a: i64, b: i64) -> bool {
        let k = if a < b { (a, b) } else { (b, a) };
        self.pairs.contains(&k)
    }

    pub fn pairs(&self) -> impl Iterator<Item = &(i64, i64)> {
        self.pairs.iter()
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    pub fn blueprint() -> BlueprintSpec {
        let d = |id: i64, name: &str, w: i32, pos: i16| DomainSpec {
            id,
            name: name.to_string(),
            weight_bp: w,
            position: pos,
            prior_p: 0.65,
            prior_r_pb: 0.25,
        };
        BlueprintSpec {
            domains: vec![
                d(1, "Provisioning", 2000, 1),
                d(2, "Networking", 2000, 2),
                d(3, "Security & IAM", 2500, 3),
                d(4, "Monitoring & Incident Response", 2000, 4),
                d(5, "Cost & Governance", 1500, 5),
            ],
            target_p_min: 0.40,
            target_p_max: 0.85,
            kr20_target: 0.85,
            max_exposure: 500,
        }
    }

    pub fn item(id: i64, domain: i64, p: f64, r: f64) -> BankItem {
        BankItem {
            id,
            code: format!("PL-{id:04}"),
            domain_id: domain,
            status: ItemStatus::Approved,
            p,
            r_pb: r,
            estimated: false,
            exposure: 100,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;

    #[test]
    fn quotas_largest_remainder() {
        let bp = blueprint();
        let q: Vec<i32> = bp.quotas(60).into_iter().map(|x| x.1).collect();
        assert_eq!(q, vec![12, 12, 15, 12, 9]);
        let q: Vec<i32> = bp.quotas(7).into_iter().map(|x| x.1).collect();
        // exact: 1.4 1.4 1.75 1.4 1.05 -> floors 1 1 1 1 1, remainder 2 -> SEC (.75) then Provisioning (.4, earliest)
        assert_eq!(q, vec![2, 1, 2, 1, 1]);
        assert_eq!(q.iter().sum::<i32>(), 7);
    }
}
