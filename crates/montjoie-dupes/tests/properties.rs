//! Families of copies, on generated definitions.

use std::time::Instant;

use montjoie_dupes::{ALIKE_THRESHOLD, Def, Level, Params, Report, Section, alike_pairs, report};
use montjoie_lang::{Hash, similarity};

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
        let (size, identifiers, values) = (
            10 + rng.below(60) as u64,
            rng.below(6) as u32,
            rng.below(6) as u32,
        );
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
                size: own.size,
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
    let params = Params::new(20);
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
                    assert!(score >= ALIKE_THRESHOLD, "seed {seed}: {score}");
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
    let params = Params::new(20);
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
fn pairs_equal_brute_force() {
    let (mut found, mut at_threshold) = (0, 0);
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        // Short lists over a small alphabet, some empty: many ties, and pairs whose sizes
        // alone put them exactly at the threshold (3 of 5, 6 of 10) and still reach it.
        let alphabet = 2 + rng.below(6);
        let units: Vec<Vec<u64>> = (0..2 + rng.below(40))
            .map(|_| {
                let mut r: Vec<u64> = (0..rng.below(11))
                    .map(|_| rng.below(alphabet) as u64)
                    .collect();
                r.sort_unstable();
                r
            })
            .collect();
        let mut brute = Vec::new();
        for i in 0..units.len() {
            for j in i + 1..units.len() {
                let score = similarity(&units[i], &units[j]);
                if score >= ALIKE_THRESHOLD {
                    brute.push((i, j, score));
                }
                let (short, long) = (
                    units[i].len().min(units[j].len()),
                    units[i].len().max(units[j].len()),
                );
                if score == ALIKE_THRESHOLD && short as f64 / long as f64 == ALIKE_THRESHOLD {
                    at_threshold += 1;
                }
            }
        }
        found += brute.len();
        assert_eq!(alike_pairs(&units, ALIKE_THRESHOLD), brute, "seed {seed}");
    }
    assert!(found >= 1000, "only {found} pairs");
    assert!(at_threshold >= 20, "only {at_threshold} pairs at the bound");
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
    let r = report(&defs, Level::Alike, &Params::new(20));
    let took = start.elapsed();
    assert_eq!(r.code.families.len(), 1);
    let f = &r.code.families[0];
    assert_eq!((f.level, f.members.len()), (Level::Values, 2000));
    assert_eq!(f.lines_repeated, 12 * 1999);
    assert!(took.as_secs() < 10, "{took:?}");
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
