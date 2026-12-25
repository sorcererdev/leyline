//! The constants lineages are computed under, each defined once.
//!
//! A store records a hash of [`fingerprint`] (with the ignore set and each language's
//! data, see `lineage_params`): lineages computed under other values are recomputed.

/// Items of `shape` text below which a definition is tiny: equal content alone does not
/// link two tiny definitions across both a rename and a move, and similarity never
/// scores one.
pub const MIN_SIZE: u32 = 8;

/// The similarity at or above which two definitions renamed or moved and edited are
/// linked, as a guess.
pub const SIMILARITY_THRESHOLD: f64 = 0.55;

/// The score of two definitions with equal skeletons, when their similarity is lower.
pub const SKELETON_FLOOR: f64 = 0.8;

/// The share of direct members at or above which a container with members (a file, a
/// class) continues another.
pub const MODULE_OVERLAP: f64 = 0.5;

/// How many of its best candidates each definition keeps in the similarity pass: a
/// pair that neither of its ends keeps is never linked (see `matching/similar.rs` for
/// exactly when that changes an answer).
pub const SIMILAR_CANDIDATES: usize = 64;

/// The score at or above which the last pass may link a scored pair whose name pair the
/// users of the names voted for (see `matching/referenced.rs`).
pub const REFERENCED_FLOOR: f64 = 0.25;

/// The most name pairs one witness may vote for: a witness that dropped `d` gone names
/// and gained `g` new ones votes only when `d * g` is at most this. At most 16, so that
/// every share of a whole vote is a whole number.
pub const WITNESS_SPREAD: u64 = 4;
const _: () = assert!(WITNESS_SPREAD <= 16);

/// The score at or above which the last pass links a definition deleted and one created
/// in the same commit under the same name, each alone of that name, as a guess: the
/// name stands in for the votes, and the code must still be this alike (see
/// `matching/referenced.rs`).
pub const NAME_FLOOR: f64 = 0.25;

/// How many consecutive items of a `shape` text make one shingle.
pub const SHINGLE: usize = sorcerer_leyline_lang::domain::similarity::SHINGLE;
const _: () = assert!(SHINGLE == 3);

/// The size at or above which identical definitions are listed as duplicates. It
/// changes no lineage, so it is not in the [`fingerprint`].
pub const DUPES_MIN_SIZE: u32 = 20;

/// The version of everything that decides what a store holds for a history and that no
/// other part of the lineage parameters covers. The rule: it is raised by any change,
/// in any crate, that can alter a stored event, a guess, a `copied_from` or a file's
/// state for some history: the matcher's passes and their order, the events derived
/// from a matching, the merge rules, the copy lookup, which files are read. (A constant
/// above, the ignore set, a language's normalisation version and a language's data
/// files are covered on their own.) A store built under another version recomputes its
/// lineages.
/// 2: `members_changed`; a guess supplies no rename; `references_updated` judged
/// identifier by identifier.
/// 3: a container that follows its members scores no higher than their links; a merge
/// does not repeat a `reordered` another parent has; a file can be a copy of a file;
/// the similarity pass keeps a bounded number of candidates.
/// 4: `reordered` at a merge is decided from the order each parent has: it is recorded
/// where a merge moved a member another parent gave it, or reordered a container it
/// took from another parent, and left out only when the order differs from no parent's
/// or one parent has it whole.
/// 5: a last pass links what every other left, by what the users of a name did.
/// 6: the last pass ends with a round that links a deleted and a created definition of
/// one name.
/// 7: the round by name does not link two definitions whose containers are both unlinked
/// and differently named.
pub const EVENTS_VERSION: u32 = 7;

/// [`REFERENCED_FLOOR`], or under the `tuning` feature `LEYLINE_TUNE_REFERENCED_FLOOR`
/// when it is set.
#[cfg(not(feature = "tuning"))]
pub fn referenced_floor() -> f64 {
    REFERENCED_FLOOR
}

#[cfg(feature = "tuning")]
pub fn referenced_floor() -> f64 {
    static VALUE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| tuned("LEYLINE_TUNE_REFERENCED_FLOOR", REFERENCED_FLOOR))
}

/// [`WITNESS_SPREAD`], or under the `tuning` feature `LEYLINE_TUNE_WITNESS_SPREAD` when
/// it is set.
#[cfg(not(feature = "tuning"))]
pub fn witness_spread() -> u64 {
    WITNESS_SPREAD
}

#[cfg(feature = "tuning")]
pub fn witness_spread() -> u64 {
    static VALUE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| {
        let spread = tuned("LEYLINE_TUNE_WITNESS_SPREAD", WITNESS_SPREAD);
        assert!(
            spread <= 16,
            "LEYLINE_TUNE_WITNESS_SPREAD is {spread}, more than 16"
        );
        spread
    })
}

/// The environment variable `name` parsed, or `default` when it is unset. Read once per
/// constant; a value that does not parse is a mistake in the tuning run, so it panics.
#[cfg(feature = "tuning")]
fn tuned<T: std::str::FromStr>(name: &str, default: T) -> T {
    match std::env::var(name) {
        Ok(text) => text
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name}={text:?} is not a valid value")),
        Err(std::env::VarError::NotPresent) => default,
        Err(e) => panic!("{name}: {e}"),
    }
}

/// The constants' names and values in a fixed order, as bytes: each line
/// `name=value\n`, floats by their exact bits.
pub fn fingerprint() -> Vec<u8> {
    let lines = [
        format!("MIN_SIZE={MIN_SIZE}"),
        format!(
            "SIMILARITY_THRESHOLD={:#018x}",
            SIMILARITY_THRESHOLD.to_bits()
        ),
        format!("SKELETON_FLOOR={:#018x}", SKELETON_FLOOR.to_bits()),
        format!("MODULE_OVERLAP={:#018x}", MODULE_OVERLAP.to_bits()),
        format!("SHINGLE={SHINGLE}"),
        format!("SIMILAR_CANDIDATES={SIMILAR_CANDIDATES}"),
        format!("REFERENCED_FLOOR={:#018x}", referenced_floor().to_bits()),
        format!("WITNESS_SPREAD={}", witness_spread()),
        format!("NAME_FLOOR={:#018x}", NAME_FLOOR.to_bits()),
        format!("MAX_FILE_BYTES={}", crate::MAX_FILE_BYTES),
        format!("EVENTS_VERSION={EVENTS_VERSION}"),
    ];
    let mut bytes = Vec::new();
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_fingerprint_names_every_constant_in_order() {
        let text = String::from_utf8(super::fingerprint()).unwrap();
        let names: Vec<&str> = text.lines().map(|l| l.split('=').next().unwrap()).collect();
        // `DUPES_MIN_SIZE` is not among them: it changes no lineage.
        assert_eq!(
            names,
            [
                "MIN_SIZE",
                "SIMILARITY_THRESHOLD",
                "SKELETON_FLOOR",
                "MODULE_OVERLAP",
                "SHINGLE",
                "SIMILAR_CANDIDATES",
                "REFERENCED_FLOOR",
                "WITNESS_SPREAD",
                "NAME_FLOOR",
                "MAX_FILE_BYTES",
                "EVENTS_VERSION"
            ]
        );
        assert!(text.starts_with("MIN_SIZE=8\nSIMILARITY_THRESHOLD=0x3fe199999999999a\n"));
        assert!(text.contains(
            "\nSIMILAR_CANDIDATES=64\nREFERENCED_FLOOR=0x3fd0000000000000\nWITNESS_SPREAD=4\n"
        ));
        assert!(text.ends_with(
            "NAME_FLOOR=0x3fd0000000000000\nMAX_FILE_BYTES=1048576\nEVENTS_VERSION=7\n"
        ));
    }
}
