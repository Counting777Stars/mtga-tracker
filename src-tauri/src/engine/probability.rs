//! Exact hypergeometric odds for the deck tracker ("at least one copy within N draws").

/// Probability of drawing at least one copy when drawing `draws` cards without replacement
/// from a library of `library` cards containing `copies` copies.
///
/// Computed through the complementary product form so no factorials overflow:
/// `P(no hit) = Π (n-k-i)/(n-i)` for `i in 0..draws`.
pub fn hypergeom_at_least_one(library: i32, copies: i32, draws: i32) -> f64 {
    if library <= 0 || copies <= 0 || draws <= 0 {
        return 0.0;
    }
    if copies >= library || draws >= library {
        return 1.0;
    }
    let non_target = library - copies;
    if non_target < draws {
        return 1.0;
    }

    let mut miss = 1.0_f64;
    for index in 0..draws {
        let remaining_non_target = f64::from(non_target - index);
        let remaining_total = f64::from(library - index);
        miss *= remaining_non_target / remaining_total;
    }
    (1.0 - miss).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(left: f64, right: f64) {
        assert!((left - right).abs() < 1e-9, "{left} vs {right}");
    }

    #[test]
    fn matches_closed_form_values() {
        // 33 cards left, 4 lands: P(>=1 in 1) = 4/33
        approx(hypergeom_at_least_one(33, 4, 1), 4.0 / 33.0);
        // P(>=1 in 2) = 1 - C(29,2)/C(33,2)
        approx(
            hypergeom_at_least_one(33, 4, 2),
            1.0 - (29.0 * 28.0) / (33.0 * 32.0),
        );
    }

    #[test]
    fn handles_degenerate_inputs() {
        assert_eq!(hypergeom_at_least_one(0, 4, 1), 0.0);
        assert_eq!(hypergeom_at_least_one(10, 12, 1), 1.0);
        assert_eq!(hypergeom_at_least_one(10, 0, 1), 0.0);
        assert_eq!(hypergeom_at_least_one(10, 1, 0), 0.0);
    }
}
