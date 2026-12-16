//! Shared Limited base score. No combat or draft context here.
#[derive(Debug, Clone, PartialEq)]
pub struct Strength {
    pub score: i32,
    pub cross: bool,
    pub metrics: Vec<&'static str>,
}

#[derive(Clone, Copy)]
pub struct Signal {
    pub metric: &'static str,
    pub z: f64,
    pub n: f64,
    pub cross: bool,
}

pub fn fuse(
    win: Option<Signal>,
    pick: Option<Signal>,
    play: Option<Signal>,
    iwd: Option<Signal>,
) -> Option<Strength> {
    let prior_weight = 25.0 * f64::from(pick.is_some()) + 15.0 * f64::from(play.is_some());
    let total = prior_weight + 60.0 * f64::from(win.is_some());
    if total == 0.0 {
        return None;
    }
    let prior = (25.0 * pick.map_or(0.0, |s| s.z) + 15.0 * play.map_or(0.0, |s| s.z))
        / prior_weight.max(1.0);
    let weight = win.map_or(0.0, |s| 60.0 / total * s.n / (s.n + 100.0));
    let z = weight * win.map_or(0.0, |s| s.z) + (1.0 - weight) * prior;
    let adjustment = iwd.map_or(0.0, |s| (s.z * 100.0).clamp(-5.0, 5.0));
    let used = [win, pick, play, iwd].into_iter().flatten();
    Some(Strength {
        score: (50.0 + 15.0 * z.clamp(-3.0, 3.0) + adjustment)
            .round()
            .clamp(0.0, 99.0) as i32,
        cross: used.clone().any(|s| s.cross),
        metrics: used.map(|s| s.metric).collect(),
    })
}

pub fn source(rated: usize, count: usize) -> &'static str {
    if rated == 0 {
        "local_heuristic"
    } else if rated == count {
        "17lands"
    } else {
        "mixed"
    }
}
