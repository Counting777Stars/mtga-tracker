//! Build once per set/cache generation. Normalize within a single source batch.
use crate::db::limited_ratings_repo::{rating_priority, valid_ratio, LimitedRatingRow as Row};
use crate::engine::strength::{fuse, Signal, Strength};
use std::collections::{BTreeMap, HashMap};

type Batch<'a> = (&'a str, i64);
type Stats<'a> = HashMap<(Batch<'a>, usize), (f64, f64)>;
const KEYS: [&str; 10] = [
    "gih", "gp", "oh", "gd", "alsa", "ata", "pickRate", "playRate", "gameRate", "iwd",
];

fn sample(r: &Row, k: usize) -> Option<(f64, f64)> {
    let (value, count) = match k {
        0 => (r.gih_wr?, r.gih_game_count),
        1 => (r.gp_wr?, r.game_count),
        2 => (r.oh_wr?, r.oh_game_count),
        3 => (r.gd_wr?, r.gd_game_count),
        4 => (r.alsa?, r.seen_count),
        5 => (r.avg_pick?, r.pick_count),
        6 => (valid_ratio(r.pick_count, r.seen_count)?, r.seen_count),
        7 => (r.play_rate?, r.pool_count),
        8 => (valid_ratio(r.game_count, r.pool_count)?, r.pool_count),
        _ => (r.iwd?, r.gih_game_count),
    };
    let n = count.unwrap_or(if k < 4 { 0 } else { 1 });
    (value.is_finite() && n > 0).then_some((value, n as f64))
}

fn distributions<'a>(rows: impl Iterator<Item = &'a Row>) -> Stats<'a> {
    let mut batches = HashMap::<_, Vec<f64>>::new();
    for r in rows {
        for k in 0..9 {
            if let Some((x, _)) = sample(r, k) {
                batches
                    .entry(((r.format.as_str(), r.fetched_at), k))
                    .or_default()
                    .push(x);
            }
        }
    }
    batches
        .into_iter()
        .filter_map(|(key, v)| {
            let n = v.len() as f64;
            let mean = v.iter().sum::<f64>() / n;
            let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();
            (n >= 2.0 && sd > 1e-12).then_some((key, (mean, sd)))
        })
        .collect()
}

fn calculate(rows: &[&Row], current: &str, stats: &Stats) -> Option<Strength> {
    let choose = |range: std::ops::Range<usize>| {
        for cross in [false, true] {
            for k in range.clone() {
                // Pool counts via sum(rate * denominator) / sum(denominator).
                // Compare against the same weighted mixture of batch populations.
                let (mut sum, mut n, mut mean, mut second) = (0., 0., 0., 0.);
                for r in rows.iter().filter(|r| (r.format != current) == cross) {
                    let Some((x, w)) = sample(r, k) else { continue };
                    let (m, s) = if k == 9 {
                        (0., 1.)
                    } else {
                        let Some(pair) = stats.get(&((r.format.as_str(), r.fetched_at), k)) else {
                            continue;
                        };
                        *pair
                    };
                    sum += x * w;
                    n += w;
                    mean += m * w;
                    second += (s * s + m * m) * w;
                }
                if n > 0.0 {
                    let sd = (second / n - (mean / n).powi(2)).sqrt();
                    if !sd.is_finite() || sd <= 0.0 {
                        continue;
                    }
                    let z = (sum - mean) / n / sd * if matches!(k, 4 | 5) { -1.0 } else { 1.0 };
                    return Some(Signal {
                        metric: KEYS[k],
                        z: z.clamp(-3., 3.),
                        n,
                        cross,
                    });
                }
            }
        }
        None
    };
    fuse(choose(0..4), choose(4..7), choose(7..9), choose(9..10))
}

#[derive(Default)]
pub struct Index {
    pub ids: HashMap<i64, Strength>,
    pub names: HashMap<String, Strength>,
}

pub fn build(rows: &[Row], format: &str, alt: &HashMap<i64, i64>) -> Index {
    let priority = rating_priority(format);
    let name = |r: &Row| {
        r.card_name_en
            .split(" // ")
            .next()
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    let base = |r: &Row| {
        r.arena_id
            .filter(|id| *id > 0)
            .map(|id| alt.get(&id).copied().unwrap_or(id))
    };
    let eligible = rows
        .iter()
        .filter(|r| priority.contains(&r.format.as_str()));
    let mut aliases = HashMap::new();
    for r in eligible.clone() {
        if let Some(id) = base(r).filter(|_| !name(r).is_empty()) {
            aliases
                .entry(name(r))
                .and_modify(|old: &mut i64| *old = (*old).min(id))
                .or_insert(id);
        }
    }
    let mut groups = BTreeMap::<_, BTreeMap<_, &Row>>::new();
    let mut ids = HashMap::<_, Vec<i64>>::new();
    for r in eligible {
        let key = name(r);
        let id = aliases.get(&key).copied().or_else(|| base(r));
        if id.is_none() && key.is_empty() {
            continue;
        }
        let group = (id, if id.is_none() { key } else { String::new() });
        if let Some(id) = base(r) {
            ids.entry(group.clone()).or_default().push(id);
        }
        let slot = groups
            .entry(group)
            .or_default()
            .entry(&r.format)
            .or_insert(r);
        // A duplicate printing with no usable data must not mask a populated row.
        let quality = |row: &Row| {
            let usable = (0..9).filter(|&k| sample(row, k).is_some()).count();
            (usable > 0, row.fetched_at, usable)
        };
        if quality(r) > quality(slot) {
            *slot = r;
        }
    }
    let stats = distributions(groups.values().flat_map(|g| g.values().copied()));
    let mut out = Index::default();
    for (key, group) in groups {
        let batch: Vec<_> = group.into_values().collect();
        if let Some(strength) = calculate(&batch, priority[0], &stats) {
            for id in ids.remove(&key).unwrap_or_default() {
                out.ids.insert(id, strength.clone());
            }
            for r in batch {
                let key = name(r);
                if !key.is_empty() {
                    out.names.insert(key, strength.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "rating_fusion_tests.rs"]
mod tests;
