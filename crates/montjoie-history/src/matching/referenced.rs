//! The last pass: what the users of a name did.
//!
//! First the evidence (design 8.1, 8.2): which names are gone and which are new among
//! the definitions still unmatched, and the votes the pairs already linked without a
//! guess give to each (gone name, new name) pair. Then the pass (design 8.3, 8.4):
//! for a name pair with votes, an old definition of the gone name and a new one of the
//! new name, of the same kind, are linked as a guess when their containers are linked
//! (the same place), or when each name has only that one definition (elsewhere), and
//! pass 3's score for them is at least [`referenced_floor`]. A pair pass 3 does not
//! score (design 14) is never linked. Outer definitions go first, so that a class
//! linked here makes its methods the same place.
//! The pass takes only what no earlier pass linked, and supplies no rename.
//!
//! [`referenced_floor`]: crate::params::referenced_floor

use std::collections::{BTreeMap, BTreeSet};

use super::MatchError;
use super::state::{At, OrderKey, State};
use crate::params::referenced_floor;

/// One whole vote: the least common multiple of 1..=16.
pub(super) const VOTE: u64 = 720_720;

pub(super) struct Evidence {
    /// Votes per (old bare name, new bare name).
    pub votes: BTreeMap<(String, String), u64>,
    /// The definitions unmatched when the pass starts, modules left out, whose bare
    /// name is gone (old side) or new (new side), by that name, in order.
    pub old_by_name: BTreeMap<String, Vec<At>>,
    pub new_by_name: BTreeMap<String, Vec<At>>,
}

impl State<'_, '_> {
    /// The evidence as the links stand now. Each witness is read once, and gives at
    /// most `witness_spread()` votes.
    pub(super) fn evidence(&mut self) -> Result<Evidence, MatchError> {
        // Every bare name each side defines, modules left out, linked or not.
        let defined = |table: &super::state::Table| -> BTreeSet<String> {
            table
                .all()
                .filter(|&at| !table.is_module(at))
                .map(|at| table.info(at).bare.clone())
                .collect()
        };
        let (old_names, new_names) = (defined(&self.old), defined(&self.new));
        let mut old_by_name: BTreeMap<String, Vec<At>> = BTreeMap::new();
        for at in self.gone() {
            let bare = &self.old.info(at).bare;
            if !self.old.is_module(at) && !bare.is_empty() && !new_names.contains(bare) {
                old_by_name.entry(bare.clone()).or_default().push(at);
            }
        }
        let mut new_by_name: BTreeMap<String, Vec<At>> = BTreeMap::new();
        for at in self.came() {
            let bare = &self.new.info(at).bare;
            if !self.new.is_module(at) && !bare.is_empty() && !old_names.contains(bare) {
                new_by_name.entry(bare.clone()).or_default().push(at);
            }
        }

        let mut votes: BTreeMap<(String, String), u64> = BTreeMap::new();
        if !old_by_name.is_empty() && !new_by_name.is_empty() {
            let spread = crate::params::witness_spread();
            let witnesses: Vec<(At, At)> = self
                .new
                .all()
                .filter_map(|n| match self.new_link(n) {
                    Some(link) if link.guess.is_none() => Some((link.other, n)),
                    _ => None,
                })
                // Equal `shape`, equal identifiers: nothing dropped or gained.
                .filter(|&(o, n)| self.old.def(o).shape != self.new.def(n).shape)
                .collect();
            for (o, n) in witnesses {
                let before: BTreeSet<String> = self.old.identifiers(o)?.iter().cloned().collect();
                let after: BTreeSet<String> = self.new.identifiers(n)?.iter().cloned().collect();
                let dropped: Vec<&String> = before
                    .difference(&after)
                    .filter(|x| old_by_name.contains_key(*x))
                    .collect();
                let gained: Vec<&String> = after
                    .difference(&before)
                    .filter(|x| new_by_name.contains_key(*x))
                    .collect();
                let pairs = (dropped.len() as u64).saturating_mul(gained.len() as u64);
                if pairs == 0 || pairs > spread {
                    continue;
                }
                for &d in &dropped {
                    for &g in &gained {
                        let v = votes.entry((d.clone(), g.clone())).or_default();
                        *v = v.saturating_add(VOTE / pairs);
                    }
                }
            }
        }
        Ok(Evidence {
            votes,
            old_by_name,
            new_by_name,
        })
    }
}

/// A pair the last pass may link, with what orders it.
struct Candidate {
    same_place: bool,
    votes: u64,
    /// Pass 3's score, at least the floor.
    score: f64,
    key: OrderKey,
    old: At,
    new: At,
}

impl State<'_, '_> {
    /// The last pass (design 8.3, 8.4). The evidence is read once, before anything is
    /// linked. Each link is a guess at the candidate's score; the links made, members a
    /// container carries left out, are counted in `MatchWork::referenced`.
    pub(super) fn referenced(&mut self) -> Result<(), MatchError> {
        let e = self.evidence()?;
        if e.votes.is_empty() {
            return Ok(());
        }
        // The new definitions of each new name, by their container, in source order.
        let mut under: BTreeMap<(At, &str), Vec<At>> = BTreeMap::new();
        for (name, ats) in &e.new_by_name {
            for &n in ats {
                if let Some(p) = self.new.info(n).parent {
                    under.entry(((n.0, p), name.as_str())).or_default().push(n);
                }
            }
        }
        // The old definitions of each gone name that has votes, by depth.
        let mut by_depth: BTreeMap<u32, Vec<(At, &str)>> = BTreeMap::new();
        for (name, ats) in &e.old_by_name {
            if voted(&e.votes, name).next().is_none() {
                continue;
            }
            for &o in ats {
                let depth = self.old.info(o).depth;
                by_depth.entry(depth).or_default().push((o, name.as_str()));
            }
        }
        let floor = referenced_floor();
        let mut made = 0;
        for olds in by_depth.into_values() {
            let mut candidates = Vec::new();
            for (o, name) in olds {
                if self.old_link(o).is_some() {
                    continue;
                }
                // Where its container went, read when its depth is reached.
                let place = self
                    .old
                    .info(o)
                    .parent
                    .and_then(|p| self.old_link((o.0, p)));
                let place = place.map(|link| link.other);
                for (new_name, votes) in voted(&e.votes, name) {
                    // In the same place: the first free one there, in source order.
                    let here = place
                        .and_then(|c| under.get(&(c, new_name)))
                        .and_then(|ats| {
                            ats.iter()
                                .copied()
                                .find(|&n| self.new_link(n).is_none() && self.same_kind(o, n))
                        });
                    let (n, same_place) = match here {
                        Some(n) => (n, true),
                        None => {
                            // Elsewhere: each name has this one definition.
                            let (Some([_]), Some(&[n])) = (
                                e.old_by_name.get(name).map(Vec::as_slice),
                                e.new_by_name.get(new_name).map(Vec::as_slice),
                            ) else {
                                continue;
                            };
                            let there = self.new.info(n).parent.map(|p| (n.0, p));
                            if self.new_link(n).is_some() || !self.same_kind(o, n) || place == there
                            {
                                continue;
                            }
                            (n, false)
                        }
                    };
                    // A pair pass 3 does not score has too little to compare: never linked.
                    let Some(score) = self.pair_score(o, n)?.filter(|&s| s >= floor) else {
                        continue;
                    };
                    candidates.push(Candidate {
                        same_place,
                        votes,
                        score,
                        key: self.order_key(o, n),
                        old: o,
                        new: n,
                    });
                }
            }
            candidates.sort_by(|a, b| {
                b.same_place
                    .cmp(&a.same_place)
                    .then(b.votes.cmp(&a.votes))
                    .then(b.score.total_cmp(&a.score))
                    .then_with(|| a.key.cmp(&b.key))
            });
            for c in candidates {
                if self.free(c.old, c.new) {
                    self.link(c.old, c.new, Some(c.score));
                    made += 1;
                }
            }
        }
        super::count(|w| w.referenced += made);
        Ok(())
    }
}

/// The new names the gone name `old` has votes for, with the votes, in name order.
fn voted<'e>(
    votes: &'e BTreeMap<(String, String), u64>,
    old: &'e str,
) -> impl Iterator<Item = (&'e str, u64)> + 'e {
    votes
        .range((old.to_string(), String::new())..)
        .take_while(move |((o, _), _)| o == old)
        .filter(|&(_, &v)| v > 0)
        .map(|((_, n), &v)| (n.as_str(), v))
}

#[cfg(test)]
mod tests {
    use montjoie_lang::{Budget, for_path, parse_file};

    use super::{Evidence, VOTE};
    use crate::matching::state::{At, State};
    use crate::matching::{Side, SideFile};

    fn side<'a>(files: &[(&str, &'a str)]) -> Side<'a> {
        Side {
            files: files
                .iter()
                .map(|(path, source)| SideFile {
                    path: path.to_string(),
                    parsed: parse_file(
                        for_path(path).unwrap(),
                        source.as_bytes(),
                        Budget::unlimited(),
                    )
                    .unwrap(),
                    lineages: Vec::new(),
                })
                .collect(),
        }
    }

    /// Builds the state, runs every pass up to and including `follow`, as `match_with`
    /// does, and hands the state to `f`.
    fn with_state<R>(
        old: &[(&str, &str)],
        new: &[(&str, &str)],
        f: impl FnOnce(&mut State) -> R,
    ) -> R {
        let (old, new) = (side(old), side(new));
        let mut st = State::new(&old, &new, Default::default());
        st.pair_given(&[]);
        st.kept();
        st.same_tree();
        st.same_shape();
        st.derive_renames();
        st.same_shape_after_renames().unwrap();
        st.similar().unwrap();
        st.follow().unwrap();
        f(&mut st)
    }

    fn evidence_of(old: &[(&str, &str)], new: &[(&str, &str)]) -> Evidence {
        with_state(old, new, |st| st.evidence().unwrap())
    }

    /// The definition called `name` (not a module) on one side.
    fn find(st: &State, old: bool, name: &str) -> At {
        let table = if old { &st.old } else { &st.new };
        table
            .all()
            .find(|&at| !table.is_module(at) && table.def(at).name == name)
            .unwrap_or_else(|| panic!("no definition {name}"))
    }

    fn votes(e: &Evidence) -> Vec<(&str, &str, u64)> {
        e.votes
            .iter()
            .map(|((a, b), v)| (a.as_str(), b.as_str(), *v))
            .collect()
    }

    /// Two long bodies, different enough that the similarity pass does not link them.
    const FETCH_ROWS: &str = "def fetch_rows(conn, table):\n    cursor = conn.cursor()\n    cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    cursor.close()\n    return rows\n\n";
    const LOAD_TABLE: &str = "def load_table(conn, name):\n    result = []\n    for line in open(name):\n        if line.strip():\n            result.append(line.split(\",\"))\n    conn.log(len(result))\n    return result\n\n";
    const COUNT_ROWS: &str = "def count_rows(store, key):\n    total = 0\n    while store.has(key):\n        total += store.pop(key) or 1\n    print(\"counted\", total)\n    return total\n\n";

    /// Neither end of the old/new pair is linked once the existing passes have run.
    fn unlinked(old: &[(&str, &str)], new: &[(&str, &str)], o: &str, n: &str) -> bool {
        with_state(old, new, |st| {
            let (o, n) = (find(st, true, o), find(st, false, n));
            st.old_link(o).is_none() && st.new_link(n).is_none()
        })
    }

    #[test]
    fn one_user_swapping_one_name_gives_a_whole_vote() {
        let old_src = format!("{FETCH_ROWS}def report(c):\n    return len(fetch_rows(c, \"t\"))\n");
        let new_src = format!("{LOAD_TABLE}def report(c):\n    return len(load_table(c, \"t\"))\n");
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "fetch_rows", "load_table"));
        let e = evidence_of(&old, &new);
        assert_eq!(
            e.votes
                .get(&("fetch_rows".to_string(), "load_table".to_string())),
            Some(&VOTE)
        );
        assert_eq!(e.votes.len(), 1);
        assert_eq!(e.old_by_name.keys().collect::<Vec<_>>(), ["fetch_rows"]);
        assert_eq!(e.new_by_name.keys().collect::<Vec<_>>(), ["load_table"]);
        assert_eq!(e.old_by_name["fetch_rows"], [(0, 1)]);
        assert_eq!(e.new_by_name["load_table"], [(0, 1)]);
    }

    #[test]
    fn a_user_that_dropped_two_and_gained_one_gives_half_to_each() {
        let old_src = format!(
            "{FETCH_ROWS}{COUNT_ROWS}def report(c):\n    return fetch_rows(c, \"t\") + count_rows(c, \"t\")\n"
        );
        let new_src = format!("{LOAD_TABLE}def report(c):\n    return load_table(c, \"t\")\n");
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "fetch_rows", "load_table"));
        assert!(unlinked(&old, &new, "count_rows", "load_table"));
        let e = evidence_of(&old, &new);
        assert_eq!(
            votes(&e),
            [
                ("count_rows", "load_table", VOTE / 2),
                ("fetch_rows", "load_table", VOTE / 2)
            ]
        );
    }

    #[test]
    fn votes_from_several_users_add_up() {
        let users = |name: &str| {
            format!(
                "def report(c):\n    return len({name}(c, \"t\"))\n\n\
                 def summary(c):\n    print({name}(c, \"s\"))\n\n\
                 def export(c, out):\n    out.write(str({name}(c, \"e\")))\n"
            )
        };
        let old_src = format!("{FETCH_ROWS}{}", users("fetch_rows"));
        let new_src = format!("{LOAD_TABLE}{}", users("load_table"));
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "fetch_rows", "load_table"));
        let e = evidence_of(&old, &new);
        assert_eq!(votes(&e), [("fetch_rows", "load_table", 3 * VOTE)]);
    }

    /// Definitions `prefix1..=prefixN`, each returning its own distinct value, and a
    /// user that adds up calls to all of them.
    fn many(prefix: &str, count: usize, value: impl Fn(usize) -> String) -> String {
        let mut src = String::new();
        let mut calls = Vec::new();
        for i in 1..=count {
            src.push_str(&format!("def {prefix}{i}():\n    return {}\n\n", value(i)));
            calls.push(format!("{prefix}{i}()"));
        }
        src.push_str(&format!("def user():\n    return {}\n", calls.join(" + ")));
        src
    }

    #[test]
    fn a_user_over_the_spread_gives_nothing() {
        let ints = |i: usize| i.to_string();
        let strs = |i: usize| format!("\"{}\"", "x".repeat(i));
        // Drops three gone names and gains two new ones: 6 pairs, over 4.
        let (o, n) = (many("old", 3, ints), many("new", 2, strs));
        let e = evidence_of(&[("a.py", o.as_str())], &[("a.py", n.as_str())]);
        assert_eq!(e.old_by_name.len(), 3);
        assert_eq!(e.new_by_name.len(), 2);
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
        // Five for one is 5, over 4 as well: the spread bounds the product, not either.
        let (o, n) = (many("old", 5, ints), many("new", 1, strs));
        let e = evidence_of(&[("a.py", o.as_str())], &[("a.py", n.as_str())]);
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
        // Two for two is 4, within the spread: a quarter of a vote to each pair.
        let (o, n) = (many("old", 2, ints), many("new", 2, strs));
        let e = evidence_of(&[("a.py", o.as_str())], &[("a.py", n.as_str())]);
        assert_eq!(e.votes.len(), 4);
        assert!(e.votes.values().all(|&v| v == VOTE / 4));
        // Four for one is 4 too.
        let (o, n) = (many("old", 4, ints), many("new", 1, strs));
        let e = evidence_of(&[("a.py", o.as_str())], &[("a.py", n.as_str())]);
        assert_eq!(e.votes.len(), 4);
        assert!(e.votes.values().all(|&v| v == VOTE / 4));
    }

    #[test]
    fn an_old_name_still_defined_takes_no_part() {
        // `Shop.fetch` is renamed to `Shop.load` and rewritten while `Cache` keeps a
        // `fetch` of its own: by bare name the evidence cannot tell them apart.
        let shop =
            |name: &str, body: &str| format!("class Shop:\n    def {name}(self, key):\n{body}\n");
        let fetch_body = "        cursor = self.conn.cursor()\n        cursor.execute(\"select * from \" + key)\n        rows = cursor.fetchall()\n        cursor.close()\n        return rows\n";
        let load_body = "        result = []\n        for line in open(key):\n            if line.strip():\n                result.append(line.split(\",\"))\n        self.log(len(result))\n        return result\n";
        let cache =
            "class Cache:\n    def fetch(self, key):\n        return self.items.get(key, None)\n\n";
        let old_src = format!(
            "{}{cache}def report(shop):\n    return shop.fetch(\"t\")\n",
            shop("fetch", fetch_body)
        );
        let new_src = format!(
            "{}{cache}def report(shop):\n    return shop.load(\"t\")\n",
            shop("load", load_body)
        );
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "Shop.fetch", "Shop.load"));
        let e = evidence_of(&old, &new);
        assert!(e.old_by_name.is_empty());
        assert_eq!(e.new_by_name.keys().collect::<Vec<_>>(), ["load"]);
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
    }

    #[test]
    fn a_new_name_that_already_existed_takes_no_part() {
        // A class on the old side already had a `load_table`: the name is not new.
        let cache = "class Cache:\n    def load_table(self, key):\n        return self.items.get(key, None)\n\n";
        let old_src =
            format!("{FETCH_ROWS}{cache}def report(c):\n    return len(fetch_rows(c, \"t\"))\n");
        let new_src =
            format!("{LOAD_TABLE}{cache}def report(c):\n    return len(load_table(c, \"t\"))\n");
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "fetch_rows", "load_table"));
        let e = evidence_of(&old, &new);
        assert_eq!(e.old_by_name.keys().collect::<Vec<_>>(), ["fetch_rows"]);
        assert!(e.new_by_name.is_empty());
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
    }

    #[test]
    fn a_class_is_no_witness_to_its_own_method() {
        let indent = |s: &str| {
            s.lines()
                .map(|l| {
                    if l.is_empty() {
                        String::new()
                    } else {
                        format!("    {l}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let old_src = format!("class Shop:\n{}\n", indent(FETCH_ROWS));
        let new_src = format!("class Shop:\n{}\n", indent(LOAD_TABLE));
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "Shop.fetch_rows", "Shop.load_table"));
        with_state(&old, &new, |st| {
            let link = st.new_link(find(st, false, "Shop")).unwrap();
            assert_eq!((link.other, link.guess), (find(st, true, "Shop"), None));
        });
        let e = evidence_of(&old, &new);
        assert_eq!(e.old_by_name.keys().collect::<Vec<_>>(), ["fetch_rows"]);
        assert_eq!(e.new_by_name.keys().collect::<Vec<_>>(), ["load_table"]);
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
    }

    #[test]
    fn a_guessed_link_is_no_witness() {
        // The only user is itself renamed and edited, and linked by the similarity pass.
        let user = |own: &str, called: &str| {
            format!(
                "def {own}(conn, tables, out):\n    lines = []\n    for name in tables:\n        rows = {called}(conn, name)\n        lines.append(name + \": \" + str(len(rows)))\n        out.write(\"\\n\".join(lines))\n    out.flush()\n    return len(lines)\n"
            )
        };
        let old_src = format!("{FETCH_ROWS}{}", user("report", "fetch_rows"));
        let new_src = format!("{LOAD_TABLE}{}", user("report_all", "load_table"));
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        assert!(unlinked(&old, &new, "fetch_rows", "load_table"));
        with_state(&old, &new, |st| {
            let link = st.new_link(find(st, false, "report_all")).unwrap();
            assert_eq!(link.other, find(st, true, "report"));
            assert!(link.guess.is_some());
        });
        let e = evidence_of(&old, &new);
        assert_eq!(e.old_by_name.keys().collect::<Vec<_>>(), ["fetch_rows"]);
        assert_eq!(e.new_by_name.keys().collect::<Vec<_>>(), ["load_table"]);
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
    }

    #[test]
    fn a_file_shell_is_a_witness() {
        let old = [("a.py", FETCH_ROWS), ("b.py", "from a import fetch_rows\n")];
        let new = [("a.py", LOAD_TABLE), ("b.py", "from a import load_table\n")];
        assert!(unlinked(&old, &new, "fetch_rows", "load_table"));
        let e = evidence_of(&old, &new);
        assert_eq!(votes(&e), [("fetch_rows", "load_table", VOTE)]);
    }

    #[test]
    fn an_operator_name_votes_like_any_other() {
        // The engine's identifiers carry an operator's name (`<+>` here) like any other
        // identifier, so a user that swapped one operator for another votes for the
        // pair, and no empty name takes part.
        let old_src = "module M where\n\n(<+>) :: [Int] -> [Int] -> [Int]\nxs <+> ys = filter even (map (* 2) xs) ++ reverse (take 3 ys)\n\ncombine :: [Int] -> [Int]\ncombine zs = zs <+> zs\n";
        let new_src = "module M where\n\n(<++>) :: [Int] -> [Int] -> [Int]\nas <++> bs = zipWith max (drop 1 as) (concatMap (replicate 2) bs)\n\ncombine :: [Int] -> [Int]\ncombine zs = zs <++> zs\n";
        let (old, new) = ([("M.hs", old_src)], [("M.hs", new_src)]);
        assert!(unlinked(&old, &new, "<+>", "<++>"));
        let e = evidence_of(&old, &new);
        assert_eq!(e.old_by_name.keys().collect::<Vec<_>>(), ["<+>"]);
        assert_eq!(e.new_by_name.keys().collect::<Vec<_>>(), ["<++>"]);
        assert_eq!(votes(&e), [("<+>", "<++>", VOTE)]);
    }
}
