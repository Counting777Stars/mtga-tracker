//! #171: pure comparisons of verified opening lists. No inference from the
//! remaining library, display names, timestamps or last game of a match.
use super::boundary::MatchOutcome;
use std::collections::{BTreeMap, BTreeSet};

type Counts = BTreeMap<i32, i32>;

/// The caller must verify the actual format. Generic queue labels such as
/// constructed.play and constructed.ladder cannot establish this scope.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConstructedFormat {
    Standard,
    Alchemy,
    Explorer,
    Pioneer,
    Historic,
    Timeless,
    StandardBrawl,
    HistoricBrawl,
}

/// Input from a trusted completed match. Preserve absent fields when parsing.
/// The owner is a local opaque account digest, never a nickname or raw user id.
pub struct OpeningList<'a> {
    pub owner: Option<[u8; 32]>,
    pub format: Option<ConstructedFormat>,
    pub game_number: i32,
    pub main: &'a Counts,
    pub sideboard: Option<&'a Counts>,
    pub commanders: Option<&'a [i32]>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Snapshot {
    owner: [u8; 32],
    format: ConstructedFormat,
    pub(crate) main: Counts,
    pub(crate) sideboard: Option<Counts>,
    pub(crate) commanders: Option<Counts>,
}

fn total(cards: &Counts) -> Option<i32> {
    cards.iter().try_fold(0_i32, |sum, (&id, &n)| {
        if id <= 0 || n <= 0 {
            return None;
        }
        sum.checked_add(n)
    })
}

impl Snapshot {
    pub fn from_opening(input: OpeningList<'_>) -> Option<Self> {
        let owner = input.owner?;
        let format = input.format?;
        if owner == [0; 32] || input.game_number != 1 {
            return None;
        }
        let main_size = total(input.main)?;
        if let Some(side) = input.sideboard {
            total(side)?;
        }
        let mut commanders = Counts::new();
        for &id in input.commanders.unwrap_or_default() {
            let n = commanders.entry(id).or_default();
            *n = n.checked_add(1)?;
        }
        let commander_count = total(&commanders)?;
        // Brawl input must have commanders separated from the main list.
        if main_size == 0 {
            return None;
        }
        let valid = match format {
            ConstructedFormat::StandardBrawl => {
                commander_count > 0 && main_size.checked_add(commander_count)? == 60
            }
            ConstructedFormat::HistoricBrawl => {
                commander_count > 0 && main_size.checked_add(commander_count)? == 100
            }
            _ => commander_count == 0 && main_size >= 60,
        };
        valid.then(|| Self {
            owner,
            format,
            main: input.main.clone(),
            sideboard: input.sideboard.cloned(),
            commanders: input.commanders.map(|_| commanders),
        })
    }

    /// Incomplete zones are viewable, but not sufficient to collapse matches
    /// into one exact version. This never infers a common deck family.
    pub fn same_complete_list(&self, other: &Self) -> bool {
        // The format check in from_opening requires commanders for Brawl.
        // Ordinary constructed formats have no commander zone.
        self.sideboard.is_some() && self == other
    }

    pub fn changes_to(&self, next: &Self) -> Option<PrintingChanges> {
        if self.owner != next.owner || self.format != next.format {
            return None;
        }
        Some(PrintingChanges {
            main: changes(&self.main, &next.main),
            sideboard: self
                .sideboard
                .as_ref()
                .zip(next.sideboard.as_ref())
                .map(|(a, b)| changes(a, b)),
            commanders: self
                .commanders
                .as_ref()
                .zip(next.commanders.as_ref())
                .map(|(a, b)| changes(a, b)),
        })
    }
}

/// Printing-level only: a different arena ID may just be alternate art.
/// None means unknown on at least one side; Some([]) means unchanged.
pub struct PrintingChanges {
    pub main: Vec<PrintingDelta>,
    pub sideboard: Option<Vec<PrintingDelta>>,
    pub commanders: Option<Vec<PrintingDelta>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PrintingDelta {
    pub arena_id: i32,
    pub before: i32,
    pub after: i32,
}

fn changes(a: &Counts, b: &Counts) -> Vec<PrintingDelta> {
    let ids: BTreeSet<_> = a.keys().chain(b.keys()).copied().collect();
    ids.into_iter()
        .filter_map(|arena_id| {
            let before = a.get(&arena_id).copied().unwrap_or(0);
            let after = b.get(&arena_id).copied().unwrap_or(0);
            (before != after).then_some(PrintingDelta {
                arena_id,
                before,
                after,
            })
        })
        .collect()
}

#[derive(Default)]
pub struct Results {
    pub wins: usize,
    pub losses: usize,
    pub draws: usize,
    pub unknown: usize,
}

impl Results {
    /// One final outcome per match in an already owner-scoped query.
    /// Use the typed outcome before legacy Unknown -> "draw" serialization.
    pub fn for_matches(outcomes: &BTreeMap<String, MatchOutcome>) -> Self {
        let mut totals = Self::default();
        for outcome in outcomes.values() {
            match outcome {
                MatchOutcome::Win => totals.wins += 1,
                MatchOutcome::Loss => totals.losses += 1,
                MatchOutcome::Draw => totals.draws += 1,
                MatchOutcome::Unknown => totals.unknown += 1,
            }
        }
        totals
    }

    pub fn win_fraction(&self) -> Option<f64> {
        let known = self.wins + self.losses + self.draws;
        (known > 0).then(|| self.wins as f64 / known as f64)
    }
}

#[cfg(test)]
mod tests;
