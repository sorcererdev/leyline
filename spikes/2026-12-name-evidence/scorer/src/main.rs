// Throwaway. Scores pairs of definitions as `State::pair_score` does for a pair without
// members (crates/leyline-history/src/matching/similar.rs): no score when either end is
// under MIN_SIZE; otherwise the similarity of their shingles, and at least SKELETON_FLOOR
// when their skeletons are equal.
//
// stdin, tab-separated: id, old file on disk, old path, old name, new file on disk, new
// path, new name. stdout, tab-separated: id, then for each end kind, size, members (0/1),
// first line, last line; then the score or `-`. An end not found prints `?` for the pair.
use sorcerer_leyline_lang::{Budget, for_path, parse_file, similarity};
use std::io::{BufRead, Write};

const MIN_SIZE: u32 = 8;
const SKELETON_FLOOR: f64 = 0.8;

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.unwrap();
        let f: Vec<&str> = line.split('\t').collect();
        let (id, old_file, old_path, old_name, new_file, new_path, new_name) =
            (f[0], f[1], f[2], f[3], f[4], f[5], f[6]);
        let (old_src, new_src) = (std::fs::read(old_file).unwrap(), std::fs::read(new_file).unwrap());
        let (Some(ol), Some(nl)) = (for_path(old_path), for_path(new_path)) else {
            writeln!(out, "{id}\t?").unwrap();
            continue;
        };
        let old = parse_file(ol, &old_src, Budget::unlimited()).unwrap();
        let new = parse_file(nl, &new_src, Budget::unlimited()).unwrap();
        let find = |p: &sorcerer_leyline_lang::ParsedFile, name: &str| {
            p.defs().defs.iter().position(|d| d.name == name)
        };
        let (Some(o), Some(n)) = (find(&old, old_name), find(&new, new_name)) else {
            writeln!(out, "{id}\t?").unwrap();
            continue;
        };
        let (od, nd) = (&old.defs().defs[o], &new.defs().defs[n]);
        let members = |p: &sorcerer_leyline_lang::ParsedFile, i: usize| {
            p.defs().defs.iter().any(|d| d.parent == Some(i as u32)) as u8
        };
        let (om, nm) = (members(&old, o), members(&new, n));
        let score = if om == 1 || nm == 1 || od.size < MIN_SIZE || nd.size < MIN_SIZE {
            "-".to_string()
        } else {
            let a = old.shingles(o).unwrap().unwrap_or_default();
            let b = new.shingles(n).unwrap().unwrap_or_default();
            let s = similarity(&a, &b);
            let s = if od.skeleton == nd.skeleton { s.max(SKELETON_FLOOR) } else { s };
            format!("{s:.6}")
        };
        writeln!(
            out,
            "{id}\t{}\t{}\t{om}\t{}\t{}\t{}\t{}\t{nm}\t{}\t{}\t{score}",
            od.kind, od.size, od.start_line, od.end_line, nd.kind, nd.size, nd.start_line, nd.end_line
        )
        .unwrap();
    }
}
