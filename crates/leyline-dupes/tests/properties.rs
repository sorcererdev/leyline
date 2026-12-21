//! Families of copies, on generated definitions.

use std::time::Instant;

use sorcerer_leyline_dupes::{Def, Level, Params, Report, Section, alike_pairs, report};
use sorcerer_leyline_lang::{Hash, similarity};

/// The threshold these tests were written for: the generators place their copies, and
/// `near_the_threshold` its pairs, around it, whatever the crate ships.
const THRESHOLD: f64 = 0.6;

fn params() -> Params {
    Params {
        threshold: THRESHOLD,
        ..Params::new(20)
    }
}

/// A hash named by `label`: its bytes, padded with zeros.
fn hash(label: &str) -> Hash {
    let mut bytes = [0u8; 32];
    for (b, c) in bytes.iter_mut().zip(label.bytes()) {
        *b = c;
    }
    Hash(bytes)
}

/// What a definition's own text gives: everything but where it is and how long it is.
/// Its runs and counts follow from its frame, as they do from a real one.
struct Own {
    kind: &'static str,
    tree: String,
    skeleton: String,
    frame: String,
    size: u64,
    runs: Vec<u64>,
    identifiers: u32,
    values: u32,
}

/// Up to six frames, each with one or two skeletons of one or two trees; runs drawn
/// near one shared list, so that some frames are alike.
fn owns(rng: &mut Rng) -> Vec<Own> {
    let mut out = Vec::new();
    for f in 0..1 + rng.below(6) {
        let kind = if rng.below(4) == 0 {
            "class"
        } else {
            "function"
        };
        let mut runs: Vec<u64> = (0..8 + rng.below(8) as u64)
            .map(|i| {
                if rng.below(4) == 0 {
                    100 + rng.below(30) as u64
                } else {
                    i
                }
            })
            .collect();
        runs.sort_unstable();
        // Now and then just under a floor, so that an item more crosses it.
        let size = match rng.below(4) {
            0 => 19,
            1 => 49,
            _ => 10 + rng.below(60) as u64,
        };
        let (identifiers, values) = (rng.below(6) as u32, rng.below(6) as u32);
        for s in 0..1 + rng.below(2) {
            for t in 0..1 + rng.below(2) {
                out.push(Own {
                    kind,
                    tree: format!("f{f}s{s}t{t}"),
                    skeleton: format!("f{f}s{s}"),
                    frame: format!("f{f}"),
                    size,
                    runs: runs.clone(),
                    identifiers,
                    values,
                });
            }
        }
    }
    out
}

/// A few files of a few definitions each, some inside others, some test code, and now
/// and then a module.
fn generate(seed: u64) -> Vec<Def> {
    let mut rng = Rng::new(seed);
    let owns = owns(&mut rng);
    let mut defs = Vec::new();
    for file in 0..1 + rng.below(8) as u32 {
        let test = rng.below(4) == 0;
        for index in 0..1 + rng.below(5) as u32 {
            let own = &owns[rng.below(owns.len())];
            let parent = (index > 0 && rng.below(3) == 0).then(|| rng.below(index as usize) as u32);
            let kind = if rng.below(12) == 0 {
                "module"
            } else {
                own.kind
            };
            defs.push(Def {
                address: format!("f{file}.py:d{index}"),
                kind: kind.to_string(),
                file,
                index,
                parent,
                tree: hash(&own.tree),
                skeleton: hash(&own.skeleton),
                frame: hash(&own.frame),
                // Definitions of one frame can differ by an item (`''` and `'x'`).
                size: own.size + rng.below(2) as u64,
                lines: 1 + rng.below(80) as u32,
                runs: own.runs.clone(),
                identifiers: own.identifiers,
                values: own.values,
                test,
            });
        }
    }
    defs
}

/// Each definition's own runs and those of everything inside it, sorted.
fn whole_runs(defs: &[Def]) -> Vec<Vec<u64>> {
    let mut out: Vec<Vec<u64>> = defs.iter().map(|d| d.runs.clone()).collect();
    for d in defs {
        // A container is a definition earlier in the file.
        let mut up = d.parent;
        let mut below = d.index;
        while let Some(p) = up.filter(|&p| p < below) {
            let j = defs
                .iter()
                .position(|e| e.file == d.file && e.index == p)
                .unwrap();
            out[j].extend(&d.runs);
            (up, below) = (defs[j].parent, p);
        }
    }
    for r in &mut out {
        r.sort_unstable();
    }
    out
}

/// A report written with addresses for indexes, to compare two inputs' reports.
fn by_address(r: &Report, defs: &[Def]) -> String {
    let section = |s: &Section| {
        let mut out = format!("{} {}\n", s.definitions, s.lines_repeated);
        for f in &s.families {
            out.push_str(&format!(
                "{:?} {:?} {}\n",
                f.level, f.likeness, f.lines_repeated
            ));
            for m in &f.members {
                out.push_str(&format!("  {} {:?}\n", defs[m.def].address, m.exact));
            }
        }
        out
    };
    format!("code\n{}tests\n{}", section(&r.code), section(&r.tests))
}

const SEEDS: u64 = 400;

#[test]
fn every_pair_of_an_alike_family_is_alike() {
    let params = params();
    let mut families = 0;
    for seed in 0..SEEDS {
        let defs = generate(seed);
        let runs = whole_runs(&defs);
        let r = report(&defs, Level::Alike, &params);
        for f in r.code.families.iter().chain(&r.tests.families) {
            if f.level != Level::Alike {
                assert_eq!(f.likeness, None);
                continue;
            }
            families += 1;
            let mut lowest = 1.0f64;
            for (i, a) in f.members.iter().enumerate() {
                for b in &f.members[i + 1..] {
                    let score = similarity(&runs[a.def], &runs[b.def]);
                    assert!(score >= THRESHOLD, "seed {seed}: {score}");
                    lowest = lowest.min(score);
                }
            }
            assert_eq!(f.likeness, Some(lowest), "seed {seed}");
        }
    }
    assert!(families >= 20, "only {families} alike families");
}

#[test]
fn input_order_does_not_matter() {
    let params = params();
    for seed in 0..SEEDS {
        let defs = generate(seed);
        for loosest in [Level::Identical, Level::Names, Level::Values, Level::Alike] {
            let expected = by_address(&report(&defs, loosest, &params), &defs);
            let mut shuffled = defs.clone();
            let mut rng = Rng::new(seed + 1_000_000);
            for i in (1..shuffled.len()).rev() {
                shuffled.swap(i, rng.below(i + 1));
            }
            let got = by_address(&report(&shuffled, loosest, &params), &shuffled);
            assert_eq!(got, expected, "seed {seed}, {loosest:?}");
        }
    }
}

#[test]
fn a_definition_is_in_one_family_at_most() {
    let params = params();
    let mut shared = 0;
    for seed in 0..SEEDS {
        let defs = generate(seed);
        for loosest in [Level::Identical, Level::Names, Level::Values, Level::Alike] {
            let r = report(&defs, loosest, &params);
            let mut seen = vec![false; defs.len()];
            for f in r.code.families.iter().chain(&r.tests.families) {
                for m in &f.members {
                    assert!(
                        !seen[m.def],
                        "seed {seed}, {loosest:?}: {} in two families",
                        defs[m.def].address
                    );
                    seen[m.def] = true;
                }
            }
            shared += r.code.definitions + r.tests.definitions;
        }
    }
    assert!(shared >= 1000, "only {shared} definitions in families");
}

/// The pairs of `units` at or above `threshold`, by scoring every pair.
fn every_pair(units: &[Vec<u64>], threshold: f64) -> Vec<(usize, usize, f64)> {
    let mut out = Vec::new();
    for i in 0..units.len() {
        for j in i + 1..units.len() {
            let score = similarity(&units[i], &units[j]);
            if score >= threshold {
                out.push((i, j, score));
            }
        }
    }
    out
}

/// `base` with about one element in `1 / every` replaced, dropped or added.
fn mutated(rng: &mut Rng, base: &[u64], every: usize, alphabet: usize) -> Vec<u64> {
    let mut r: Vec<u64> = Vec::new();
    for &v in base {
        match rng.below(every * 3) {
            0 => r.push(rng.below(alphabet) as u64),
            1 => {}
            2 => r.extend([v, rng.below(alphabet) as u64]),
            _ => r.push(v),
        }
    }
    r.sort_unstable();
    r
}

/// Short lists over a small alphabet, some empty: many ties, and many pairs exactly at
/// a threshold.
fn short_lists(rng: &mut Rng) -> Vec<Vec<u64>> {
    let alphabet = 2 + rng.below(6);
    (0..2 + rng.below(40))
        .map(|_| {
            let mut r: Vec<u64> = (0..rng.below(11))
                .map(|_| rng.below(alphabet) as u64)
                .collect();
            r.sort_unstable();
            r
        })
        .collect()
}

/// Longer lists over a larger alphabet, in families of near copies: most pairs share
/// little, so the filters drop them, and some sit near any threshold.
fn long_lists(rng: &mut Rng) -> Vec<Vec<u64>> {
    let alphabet = 50 + rng.below(400);
    let mut out = Vec::new();
    for _ in 0..1 + rng.below(8) {
        let mut base: Vec<u64> = (0..10 + rng.below(50))
            .map(|_| rng.below(alphabet) as u64)
            .collect();
        base.sort_unstable();
        for _ in 0..1 + rng.below(6) {
            let every = 1 + rng.below(8);
            out.push(mutated(rng, &base, every, alphabet));
        }
    }
    // In no particular order.
    for i in (1..out.len()).rev() {
        out.swap(i, rng.below(i + 1));
    }
    out
}

#[test]
fn pairs_equal_brute_force() {
    let thresholds = [THRESHOLD, 1.0, 0.9, 0.75, 0.7, 0.5, 1.0 / 3.0, 0.3, 0.05];
    let (mut found, mut at_threshold, mut at_bound) = (0, 0, 0);
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        for units in [short_lists(&mut rng), long_lists(&mut rng)] {
            for &t in &thresholds {
                let brute = every_pair(&units, t);
                found += brute.len();
                for &(i, j, score) in &brute {
                    let (a, b) = (units[i].len(), units[j].len());
                    if score == t {
                        at_threshold += 1;
                        // Its sizes alone put it at the threshold (3 of 5, 6 of 10).
                        if a.min(b) as f64 / a.max(b) as f64 == t {
                            at_bound += 1;
                        }
                    }
                }
                assert_eq!(alike_pairs(&units, t), brute, "seed {seed}, threshold {t}");
            }
        }
    }
    assert!(found >= 10_000, "only {found} pairs");
    assert!(
        at_threshold >= 500,
        "only {at_threshold} pairs at a threshold"
    );
    assert!(
        at_bound >= 100,
        "only {at_bound} pairs at the bound of their sizes"
    );
}

/// 3,500 distinct units of 150 to 250 runs each, and the pairs planted among them.
fn many_units() -> (Vec<Vec<u64>>, Vec<(usize, usize)>) {
    let mut rng = Rng::new(3500);
    let alphabet = 5000;
    let mut units: Vec<Vec<u64>> = (0..3500)
        .map(|_| {
            let mut r: Vec<u64> = (0..150 + rng.below(101))
                .map(|_| rng.below(alphabet) as u64)
                .collect();
            r.sort_unstable();
            r
        })
        .collect();
    // Forty near copies: one in about twenty runs changed.
    let mut planted = Vec::new();
    for k in 0..40 {
        let (from, to) = (k * 80, k * 80 + 40);
        units[to] = mutated(&mut rng, &units[from], 20, alphabet);
        planted.push((from, to));
    }
    (units, planted)
}

#[test]
fn three_thousand_five_hundred_distinct_units_in_seconds() {
    let (units, planted) = many_units();
    let start = Instant::now();
    let pairs = alike_pairs(&units, THRESHOLD);
    let took = start.elapsed();
    println!("alike_pairs on 3,500 units of 150 to 250 runs: {took:?}");
    // Random lists of this size share a few runs: the planted pairs, and only they.
    let found: Vec<(usize, usize)> = pairs.iter().map(|&(i, j, _)| (i, j)).collect();
    assert_eq!(found, planted);
    // About 0.1 s in a release build, 1 s in a debug one; scoring every pair took 4 s.
    // On the CI machine a debug build takes 3 to 4 s, and scoring every pair would take
    // about 14 s there.
    assert!(took.as_secs_f64() < 10.0, "{took:?}");
}

#[test]
fn two_thousand_of_one_frame_are_one_unit() {
    // Generated code: two thousand functions that differ in a name and a number.
    let defs: Vec<Def> = (0..2000u32)
        .map(|i| Def {
            address: format!("gen.py:handler_{i:04}"),
            kind: "function".to_string(),
            file: 0,
            index: i,
            parent: None,
            tree: hash(&format!("t{i}")),
            skeleton: hash(&format!("s{i}")),
            frame: hash("frame"),
            size: 80,
            lines: 12,
            runs: (0..76).collect(),
            identifiers: 9,
            values: 2,
            test: false,
        })
        .collect();
    let start = Instant::now();
    let r = report(&defs, Level::Alike, &params());
    let took = start.elapsed();
    assert_eq!(r.code.families.len(), 1);
    let f = &r.code.families[0];
    assert_eq!((f.level, f.members.len()), (Level::Values, 2000));
    assert_eq!(f.lines_repeated, 12 * 1999);
    assert!(took.as_secs() < 10, "{took:?}");
}

/// Two thousand functions of 100 runs, each with 12 of a shared list's 100 runs
/// changed, or one in ten with 13. Two keep at least 75 runs in common, and so score at
/// least 0.6, unless both have 13 changed and none in the same place: then they score
/// just under. Large groups form, and a function outside one, alike to all of it but
/// one or two, is refused by it again at each of its pairs with the group.
fn near_the_threshold() -> Vec<Def> {
    let mut rng = Rng::new(2000);
    (0..2000u32)
        .map(|i| {
            let mut runs: Vec<u64> = (0..100).collect();
            let mut changed = 0;
            // One in ten has 13 changed: only a pair of those can fall under the threshold.
            let changes = if rng.below(10) == 0 { 13 } else { 12 };
            while changed < changes {
                let at = rng.below(100);
                if runs[at] < 100 {
                    runs[at] = 1_000 + u64::from(i) * 100 + at as u64;
                    changed += 1;
                }
            }
            runs.sort_unstable();
            Def {
                address: format!("gen.py:near_{i:04}"),
                kind: "function".to_string(),
                file: 0,
                index: i,
                parent: None,
                tree: hash(&format!("t{i}")),
                skeleton: hash(&format!("s{i}")),
                frame: hash(&format!("f{i}")),
                size: 100,
                lines: 20,
                runs,
                identifiers: 9,
                values: 2,
                test: false,
            }
        })
        .collect()
}

#[test]
fn two_thousand_near_the_threshold_join_in_seconds() {
    let defs = near_the_threshold();
    let runs: Vec<Vec<u64>> = defs.iter().map(|d| d.runs.clone()).collect();
    let pairs = alike_pairs(&runs, THRESHOLD);
    let all = defs.len() * (defs.len() - 1) / 2;
    // Nearly every pair is alike, and a few thousand are not.
    let under = all - pairs.len();
    assert!((1000..20_000).contains(&under), "{under} of {all} under");
    let start = Instant::now();
    let r = report(&defs, Level::Alike, &params());
    let took = start.elapsed();
    println!("report on 2,000 functions near the threshold: {took:?}");
    let f = &r.code.families;
    println!(
        "{} families, the largest of {}",
        f.len(),
        f[0].members.len()
    );
    assert!(f.len() >= 2 && f.iter().all(|f| f.level == Level::Alike));
    assert!(f[0].members.len() > 1000);
    // 0.6 s in a release build, 4.5 s in a debug one; checking each refusal again,
    // unit by unit, took 185 s in a release build. A hosted macOS runner took 10.8 s in a
    // debug build, so the limit is 60 s, which still catches the 185 s case by a factor of
    // three.
    assert!(took.as_secs_f64() < 60.0, "{took:?}");
}

/// A small deterministic generator (splitmix64 seeding, xorshift64*).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }

    /// A number in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    }
}
