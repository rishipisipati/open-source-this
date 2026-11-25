//! Relevance model: hashed (2^18) unigram+bigram TF-IDF, logistic regression by SGD (8 epochs,
//! L2 1e-4, fixed order by doc id => deterministic). Explanation = top |w·x| contributions.

use std::collections::HashMap;

pub const DIMS: usize = 1 << 18;
pub const EPOCHS: usize = 8;
pub const L2: f64 = 1e-4;
pub const LR: f64 = 0.5;
pub const SEED: u64 = 42;
pub const MIN_CODES: i64 = 50;

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Unigrams + bigrams of the lowercased word stream (very short tokens dropped).
pub fn terms(text: &str) -> Vec<String> {
    let w: Vec<String> = crate::domain::normalize::words(text)
        .into_iter()
        .filter(|w| w.len() > 1)
        .collect();
    let mut out = w.clone();
    out.extend(w.windows(2).map(|p| format!("{} {}", p[0], p[1])));
    out
}

pub fn slot(term: &str) -> u32 {
    (fnv(term) % DIMS as u64) as u32
}

/// Sparse L2-normalised TF-IDF vector: (slot, value), sorted by slot.
pub type Sparse = Vec<(u32, f32)>;

pub struct Vectorizer {
    pub idf: HashMap<u32, f32>,
    pub n_docs: usize,
    /// First term seen per slot (for human-readable explanations).
    pub names: HashMap<u32, String>,
}

impl Vectorizer {
    pub fn fit(docs: &[&str]) -> (Vectorizer, Vec<Sparse>) {
        let mut df: HashMap<u32, u32> = HashMap::new();
        let mut names: HashMap<u32, String> = HashMap::new();
        let mut tfs: Vec<HashMap<u32, u32>> = Vec::with_capacity(docs.len());
        for d in docs {
            let mut tf: HashMap<u32, u32> = HashMap::new();
            for t in terms(d) {
                let s = slot(&t);
                *tf.entry(s).or_default() += 1;
                names.entry(s).or_insert(t);
            }
            for s in tf.keys() {
                *df.entry(*s).or_default() += 1;
            }
            tfs.push(tf);
        }
        let n = docs.len();
        let idf: HashMap<u32, f32> = df
            .into_iter()
            .map(|(s, d)| {
                (
                    s,
                    (((n as f64 + 1.0) / (f64::from(d) + 1.0)).ln() + 1.0) as f32,
                )
            })
            .collect();
        let v = Vectorizer {
            idf,
            n_docs: n,
            names,
        };
        let vecs = tfs.into_iter().map(|tf| v.weigh(tf)).collect();
        (v, vecs)
    }

    fn weigh(&self, tf: HashMap<u32, u32>) -> Sparse {
        let mut v: Sparse = tf
            .into_iter()
            .map(|(s, c)| {
                (
                    s,
                    ((1.0 + f64::from(c).ln()) * f64::from(*self.idf.get(&s).unwrap_or(&1.0)))
                        as f32,
                )
            })
            .collect();
        let norm = v
            .iter()
            .map(|(_, x)| f64::from(*x).powi(2))
            .sum::<f64>()
            .sqrt();
        if norm > 0.0 {
            for (_, x) in &mut v {
                *x = (f64::from(*x) / norm) as f32;
            }
        }
        v.sort_unstable_by_key(|(s, _)| *s);
        v
    }
}

pub struct Model {
    pub w: Vec<f64>,
    pub b: f64,
}

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}

impl Model {
    /// Train on (vector, label) examples in the given (doc id) order.
    pub fn train(examples: &[(&Sparse, bool)]) -> Model {
        let mut w = vec![0.0f64; DIMS];
        let mut b = 0.0f64;
        let pos = examples.iter().filter(|e| e.1).count().max(1) as f64;
        let neg = examples.iter().filter(|e| !e.1).count().max(1) as f64;
        // Class weights balance the (usually rare) responsive class.
        let (wp, wn) = ((pos + neg) / (2.0 * pos), (pos + neg) / (2.0 * neg));
        // Lazy L2 via a global scale factor keeps each step O(nnz).
        let mut scale = 1.0f64;
        for epoch in 0..EPOCHS {
            let lr = LR / (1.0 + epoch as f64);
            for (x, y) in examples {
                let z: f64 = x
                    .iter()
                    .map(|(s, v)| w[*s as usize] * scale * f64::from(*v))
                    .sum::<f64>()
                    + b;
                let p = sigmoid(z);
                let yv = if *y { 1.0 } else { 0.0 };
                let g = (p - yv) * if *y { wp } else { wn };
                scale *= 1.0 - lr * L2;
                for (s, v) in x.iter() {
                    w[*s as usize] -= lr * g * f64::from(*v) / scale;
                }
                b -= lr * g;
            }
            if scale < 1e-6 {
                for x in &mut w {
                    *x *= scale;
                }
                scale = 1.0;
            }
        }
        for x in &mut w {
            *x *= scale;
        }
        Model { w, b }
    }

    pub fn score(&self, x: &Sparse) -> f64 {
        sigmoid(
            x.iter()
                .map(|(s, v)| self.w[*s as usize] * f64::from(*v))
                .sum::<f64>()
                + self.b,
        )
    }

    /// Top `k` contributions w·x by absolute value: (slot, contribution).
    pub fn explain(&self, x: &Sparse, k: usize) -> Vec<(u32, f64)> {
        let mut c: Vec<(u32, f64)> = x
            .iter()
            .map(|(s, v)| (*s, self.w[*s as usize] * f64::from(*v)))
            .filter(|(_, c)| *c != 0.0)
            .collect();
        c.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then(a.0.cmp(&b.0)));
        c.truncate(k);
        c
    }

    /// Top `k` positive and negative weights among the given slots.
    pub fn top_terms(
        &self,
        slots: impl Iterator<Item = u32>,
        k: usize,
    ) -> (Vec<(u32, f64)>, Vec<(u32, f64)>) {
        let mut all: Vec<(u32, f64)> = slots.map(|s| (s, self.w[s as usize])).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let pos: Vec<_> = all.iter().filter(|x| x.1 > 0.0).take(k).copied().collect();
        let neg: Vec<_> = all
            .iter()
            .rev()
            .filter(|x| x.1 < 0.0)
            .take(k)
            .copied()
            .collect();
        (pos, neg)
    }
}

/// 20 equal bins over [0, 1]: (lo, hi, count).
pub fn histogram(scores: &[f64]) -> Vec<(f64, f64, i64)> {
    let mut h = vec![0i64; 20];
    for s in scores {
        h[((s * 20.0).floor() as usize).min(19)] += 1;
    }
    h.into_iter()
        .enumerate()
        .map(|(i, c)| (i as f64 / 20.0, (i + 1) as f64 / 20.0, c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_and_explains_deterministically() {
        let docs: Vec<String> = (0..60)
            .map(|i| {
                if i % 3 == 0 {
                    format!("shipment delay penalty clause invoice dispute number {i}")
                } else {
                    format!("team lunch friday pizza order number {i}")
                }
            })
            .collect();
        let refs: Vec<&str> = docs.iter().map(String::as_str).collect();
        let (v, x) = Vectorizer::fit(&refs);
        let ex: Vec<(&Sparse, bool)> = x.iter().enumerate().map(|(i, s)| (s, i % 3 == 0)).collect();
        let m = Model::train(&ex);
        let test = v.weigh(
            [
                (slot("penalty"), 1),
                (slot("clause"), 1),
                (slot("penalty clause"), 1),
            ]
            .into_iter()
            .collect(),
        );
        let lunch = v.weigh(
            [(slot("lunch"), 1), (slot("pizza"), 1)]
                .into_iter()
                .collect(),
        );
        assert!(m.score(&test) > 0.8, "{}", m.score(&test));
        assert!(m.score(&lunch) < 0.2, "{}", m.score(&lunch));
        let e = m.explain(&x[0], 8);
        assert!(e.len() <= 8 && e[0].1 > 0.0);
        let m2 = Model::train(&ex);
        assert_eq!(
            m.w[slot("penalty") as usize],
            m2.w[slot("penalty") as usize]
        );
        let (pos, neg) = m.top_terms(v.names.keys().copied(), 3);
        assert!(pos.iter().all(|p| p.1 > 0.0) && neg.iter().all(|n| n.1 < 0.0));
        let h = histogram(&[0.0, 0.5, 1.0]);
        assert_eq!((h.len(), h[0].2, h[10].2, h[19].2), (20, 1, 1, 1));
    }
}
