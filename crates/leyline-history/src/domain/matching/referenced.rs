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
//! Then a second round (design 9.1, 9.2), run whether or not any name had a vote: a
//! definition deleted and one created under the same name, each the only one of that
//! name left without a link on its side, neither a module nor a container, of the same
//! kind, are linked as a guess when pass 3's score for them is at least [`NAME_FLOOR`],
//! unless each sits directly in a container, neither container has a link, and the two
//! containers' names differ. A definition's name here, and a container's, is its own
//! name without its ordinal and without the prefixes its language ignores
//! (`sorcerer_leyline_lang::bare_name`).
//!
//! [`referenced_floor`]: crate::domain::params::referenced_floor

use std::collections::{BTreeMap, BTreeSet};

use super::state::{At, OrderKey, State, Table};
use crate::domain::params::{NAME_FLOOR, referenced_floor};
use crate::error::MatchError;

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
            let spread = crate::domain::params::witness_spread();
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
    /// The last pass (design 8.3, 8.4), then its round by name (design 9). The evidence
    /// is read once, before anything is linked. Each link is a guess at the candidate's
    /// score; the links made by both rounds, members a container carries left out, are
    /// counted in `MatchWork::referenced`. With no vote the first round links nothing,
    /// and the second still runs.
    pub(super) fn referenced(&mut self) -> Result<(), MatchError> {
        let e = self.evidence()?;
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
        made += self.name_round()?;
        super::count(|w| w.referenced += made);
        Ok(())
    }

    /// The round by name (design 9.1, 9.2), once every link by votes is made: an old
    /// and a new definition are linked as a guess at their score when neither has a
    /// link (rule 1), neither is a module or a container (2), their names are equal
    /// (3), each is the only one of that name among its side's definitions without a
    /// link, containers included (4), they are of the same kind (5), pass 3 scores
    /// them at least [`NAME_FLOOR`] (6), and, when each sits directly in a container
    /// and neither container has a link from any pass, the two containers' names,
    /// read as in rule 3, are equal (7). Returns how many it linked.
    fn name_round(&mut self) -> Result<u64, MatchError> {
        // Rules 1, 3 and 4: counted once, before the round links anything.
        let olds = unlinked_by_name(&self.old, self.gone());
        let news = unlinked_by_name(&self.new, self.came());
        let mut pairs = Vec::new();
        for (name, os) in &olds {
            let (&[o], Some(&[n])) = (os.as_slice(), news.get(name).map(Vec::as_slice)) else {
                continue;
            };
            // A link carries every member of the same name, whatever its code: a name
            // is too little to carry them on.
            if is_container(&self.old, o) || is_container(&self.new, n) || !self.same_kind(o, n) {
                continue;
            }
            // Rule 7: when what holds each is unlinked and named otherwise, a shared name
            // (one a language mandates, often) is too little.
            let old_holder = holder(&self.old, o).filter(|&p| self.old_link(p).is_none());
            let new_holder = holder(&self.new, n).filter(|&p| self.new_link(p).is_none());
            if let (Some(op), Some(np)) = (old_holder, new_holder)
                && name_of(&self.old, op) != name_of(&self.new, np)
            {
                continue;
            }
            // A pair pass 3 does not score has too little to compare: never linked.
            let Some(score) = self.pair_score(o, n)?.filter(|&s| s >= NAME_FLOOR) else {
                continue;
            };
            pairs.push((o, n, score));
        }
        // Each definition is in at most one pair (rule 4), so the order, by name, decides
        // nothing; each end is still checked free.
        let mut made = 0;
        for (o, n, score) in pairs {
            if self.free(o, n) {
                self.link(o, n, Some(score));
                made += 1;
            }
        }
        Ok(made)
    }
}

/// The definitions of `ats` (one side's, without a link) by their name as the round by
/// name compares it: the own name without its ordinal and without the prefixes the
/// language of its file ignores. Modules, definitions of a file with no language and
/// empty names take no part.
fn unlinked_by_name(table: &Table, ats: Vec<At>) -> BTreeMap<String, Vec<At>> {
    let mut out: BTreeMap<String, Vec<At>> = BTreeMap::new();
    for at in ats {
        let Some(lang) = table.files[at.0].lang else {
            continue;
        };
        if table.is_module(at) {
            continue;
        }
        let name = sorcerer_leyline_lang::domain::names::bare_name(lang, &table.info(at).own);
        if !name.is_empty() {
            out.entry(name.to_string()).or_default().push(at);
        }
    }
    out
}

/// The container directly around `at`, when there is one; a file's module is none.
fn holder(table: &Table, at: At) -> Option<At> {
    table
        .info(at)
        .parent
        .filter(|&p| !table.is_module((at.0, p)))
        .map(|p| (at.0, p))
}

/// `at`'s name as the round by name compares it (see [`unlinked_by_name`]); empty for a
/// definition of a file with no language.
fn name_of<'t>(table: &'t Table, at: At) -> &'t str {
    table.files[at.0].lang.map_or("", |lang| {
        sorcerer_leyline_lang::domain::names::bare_name(lang, &table.info(at).own)
    })
}

/// Of a kind its file's language lists among its containers (a class).
fn is_container(table: &Table, at: At) -> bool {
    table.files[at.0]
        .lang
        .is_some_and(|lang| lang.config.containers.contains(&table.def(at).kind))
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
    use sorcerer_leyline_lang::adapters::testing::grammars;
    use sorcerer_leyline_lang::{Budget, Grammars, for_path, parse_file};

    use super::{Evidence, VOTE};
    use crate::domain::matching::state::{At, State};
    use crate::domain::matching::{Side, SideFile};
    use crate::domain::params::{NAME_FLOOR, SIMILARITY_THRESHOLD};

    fn side<'a>(files: &[(&str, &'a str)]) -> Side<'a> {
        Side {
            files: files
                .iter()
                .map(|(path, source)| SideFile {
                    path: path.to_string(),
                    parsed: parse_file(
                        grammars().ready(for_path(path).unwrap()).unwrap(),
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

    /// What the last pass does with the definitions called `o` (old) and `n` (new).
    struct Outcome {
        /// The pair's score, asked after every earlier pass, before the last.
        score: Option<f64>,
        /// The guess of the link from `o` to `n` after the last pass, when there is one.
        linked: Option<Option<f64>>,
        /// Whether either end has any link after the last pass.
        o_linked: bool,
        n_linked: bool,
    }

    fn last_pass(old: &[(&str, &str)], new: &[(&str, &str)], o: &str, n: &str) -> Outcome {
        with_state(old, new, |st| {
            let (o, n) = (find(st, true, o), find(st, false, n));
            assert!(st.free(o, n), "an earlier pass linked an end");
            let score = st.pair_score(o, n).unwrap();
            st.referenced().unwrap();
            let link = st.old_link(o);
            Outcome {
                score,
                linked: link.filter(|l| l.other == n).map(|l| l.guess),
                o_linked: link.is_some(),
                n_linked: st.new_link(n).is_some(),
            }
        })
    }

    /// A module-level function of the old side, and what it became on the new side: a
    /// method of a class, its name given a leading underscore, half rewritten.
    const CHECK_TAGS: &str = "def check_tags(configs, **kwargs):\n    errors = []\n    for config in configs:\n        for tag in config.tags:\n            if not tag.isidentifier():\n                errors.append(\"bad tag \" + tag)\n    if kwargs.get(\"strict\") and errors:\n        raise ValueError(errors)\n    return errors\n";
    const ENGINE: &str = "class Engine:\n    def _check_tags(self):\n        errors = []\n        for config in self.configs:\n            for tag in config.tags:\n                if not tag.isidentifier():\n                    errors.append(\"unknown tag \" + tag)\n        self.log.debug(len(errors))\n        return errors\n";

    #[test]
    fn a_moved_and_rewritten_function_is_linked_by_its_name() {
        let (old, new) = ([("a.py", CHECK_TAGS)], [("b.py", ENGINE)]);
        let out = last_pass(&old, &new, "check_tags", "Engine._check_tags");
        let score = out.score.expect("scored");
        assert!(
            (NAME_FLOOR..SIMILARITY_THRESHOLD).contains(&score),
            "{score}"
        );
        assert_eq!(out.linked, Some(Some(score)));
    }

    #[test]
    fn a_pair_under_the_floor_is_not_linked() {
        let other = "class Engine:\n    def _check_tags(self):\n        total = 0\n        while self.store.has(self.key):\n            total += self.store.pop(self.key) or 1\n        print(\"counted\", total)\n        return total\n";
        let (old, new) = ([("a.py", CHECK_TAGS)], [("b.py", other)]);
        let out = last_pass(&old, &new, "check_tags", "Engine._check_tags");
        let score = out.score.expect("scored");
        assert!(score < NAME_FLOOR, "{score}");
        assert!(!out.o_linked && !out.n_linked);
    }

    #[test]
    fn two_created_definitions_of_the_name_link_nothing() {
        let runner = ENGINE.replace("class Engine", "class Runner");
        let new_src = format!("{ENGINE}\n\n{runner}");
        let (old, new) = ([("a.py", CHECK_TAGS)], [("b.py", new_src.as_str())]);
        with_state(&old, &new, |st| {
            let o = find(st, true, "check_tags");
            let ns = [
                find(st, false, "Engine._check_tags"),
                find(st, false, "Runner._check_tags"),
            ];
            for n in ns {
                assert!(st.free(o, n));
                let score = st.pair_score(o, n).unwrap().expect("scored");
                assert!(score >= NAME_FLOOR, "{score}");
            }
            st.referenced().unwrap();
            assert!(st.old_link(o).is_none());
            assert!(ns.iter().all(|&n| st.new_link(n).is_none()));
        });
    }

    /// A module-level `_check_tags` with a body unlike the others: no earlier pass links
    /// it to anything.
    const PRIVATE_CHECK: &str = "def _check_tags(store, key):\n    total = 0\n    while store.has(key):\n        total += store.pop(key) or 1\n    print(\"counted\", total)\n    return total\n";

    /// [`ENGINE`]'s method as a module-level function.
    fn engine_function() -> String {
        ENGINE
            .replace("class Engine:\n", "")
            .lines()
            .map(|l| l.strip_prefix("    ").unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn two_deleted_definitions_of_the_name_link_nothing() {
        // `check_tags` and `_check_tags` are both deleted: the one `_check_tags`
        // created, alike enough to the first, is linked to neither.
        let old_src = format!("{CHECK_TAGS}\n\n{PRIVATE_CHECK}");
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", ENGINE)]);
        with_state(&old, &new, |st| {
            let os = [find(st, true, "check_tags"), find(st, true, "_check_tags")];
            let n = find(st, false, "Engine._check_tags");
            assert!(os.iter().all(|&o| st.free(o, n)));
            let score = st.pair_score(os[0], n).unwrap().expect("scored");
            assert!(score >= NAME_FLOOR, "{score}");
            st.referenced().unwrap();
            assert!(os.iter().all(|&o| st.old_link(o).is_none()));
            assert!(st.new_link(n).is_none());
        });
    }

    #[test]
    fn a_container_of_the_name_counts_against_it() {
        // A function and a class of one name are deleted: the class takes no part in
        // the round, but it still makes the function not alone of its name.
        let class = "class _check_tags:\n    def run(self, store, key):\n        total = 0\n        while store.has(key):\n            total += store.pop(key) or 1\n        return total\n";
        let old_src = format!("{CHECK_TAGS}\n\n{class}");
        let new_src = engine_function();
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", new_src.as_str())]);
        with_state(&old, &new, |st| {
            let (o, c) = (find(st, true, "check_tags"), find(st, true, "_check_tags"));
            let n = find(st, false, "_check_tags");
            assert!(st.free(o, n) && st.old_link(c).is_none());
            let score = st.pair_score(o, n).unwrap().expect("scored");
            assert!(score >= NAME_FLOOR, "{score}");
            st.referenced().unwrap();
            assert!(st.old_link(o).is_none() && st.old_link(c).is_none());
            assert!(st.new_link(n).is_none());
        });
    }

    #[test]
    fn a_function_is_not_linked_to_a_class_of_its_name() {
        // The class has no members and its body is the function's, so the pair is
        // scored, and well: only what a class is keeps them apart.
        let class = "class check_tags:\n    errors = []\n    for config in configs:\n        for tag in config.tags:\n            if not tag.isidentifier():\n                errors.append(\"bad tag \" + tag)\n    if strict and errors:\n        raise ValueError(errors)\n";
        let (old, new) = ([("a.py", CHECK_TAGS)], [("b.py", class)]);
        let out = last_pass(&old, &new, "check_tags", "check_tags");
        let score = out.score.expect("scored");
        assert!(score >= NAME_FLOOR, "{score}");
        assert!(!out.o_linked && !out.n_linked);
    }

    #[test]
    fn a_function_is_not_linked_to_a_constant_of_its_name() {
        // Neither is a container; only their kinds differ.
        let old_src = "def check_tags(configs):\n    return sorted(tag for config in configs for tag in config.tags if tag.isidentifier())\n";
        let new_src = "check_tags = sorted(tag for config in CONFIGS for tag in config.tags if tag.isidentifier())\n";
        let (old, new) = ([("a.py", old_src)], [("b.py", new_src)]);
        let out = last_pass(&old, &new, "check_tags", "check_tags");
        let score = out.score.expect("scored");
        assert!(score >= NAME_FLOOR, "{score}");
        assert!(!out.o_linked && !out.n_linked);
    }

    #[test]
    fn a_class_is_not_linked_by_its_name() {
        // `Reader` moves to another file. `close` moves unchanged; `read` is rewritten;
        // `open` is dropped. The classes share a third of their members, under the
        // share at which a container follows another, and over the floor.
        let close = "    def close(self):\n        self.handle.close()\n        self.handle = None\n        self.done = True\n";
        let read_old = "    def read(self, size):\n        data = self.handle.read(size)\n        if not data:\n            self.done = True\n        self.count += len(data)\n        return data\n";
        let read_new = "    def read(self, size):\n        data = self.stream.read(size)\n        if not data:\n            self.done = True\n        self.total += len(data)\n        self.log(data)\n        return data\n";
        let open = "    def open(self, path):\n        self.handle = open(path, \"rb\")\n        self.count = 0\n        self.done = False\n";
        let old_src = format!("class Reader:\n{close}\n{read_old}\n{open}");
        let new_src = format!("class Reader:\n{close}\n{read_new}");
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", new_src.as_str())]);
        with_state(&old, &new, |st| {
            let (oc, nc) = (find(st, true, "Reader"), find(st, false, "Reader"));
            let (or, nr) = (
                find(st, true, "Reader.read"),
                find(st, false, "Reader.read"),
            );
            assert!(st.free(oc, nc) && st.free(or, nr));
            let class = st.pair_score(oc, nc).unwrap().expect("classes scored");
            assert!(class >= NAME_FLOOR, "{class}");
            let read = st.pair_score(or, nr).unwrap().expect("methods scored");
            assert!(read >= NAME_FLOOR, "{read}");
            assert_ne!(class, read);
            st.referenced().unwrap();
            assert!(st.old_link(oc).is_none() && st.new_link(nc).is_none());
            let link = st.old_link(or).expect("read linked");
            assert_eq!((link.other, link.guess), (nr, Some(read)));
        });
    }

    /// A method `read` and its rewrite, unindented (`class` indents its members). As
    /// methods, their pair scores at least the floor and no earlier pass links it.
    const READ_OLD: &str = "def read(self, size):\n    data = self.handle.read(size)\n    if not data:\n        self.done = True\n    self.count += len(data)\n    return data\n";
    const READ_NEW: &str = "def read(self, size):\n    data = self.stream.read(size)\n    if not data:\n        self.done = True\n    self.total += len(data)\n    self.log(data)\n    return data\n";
    /// Members unlike each other and unlike `read`, to keep two classes apart.
    const OPEN: &str = "def open(self, path):\n    self.handle = open(path, \"rb\")\n    self.count = 0\n    self.done = False\n";
    const SEND: &str = "def send(self, host, port):\n    sock = socket.create_connection((host, port))\n    sock.sendall(self.payload)\n    reply = sock.recv(4096)\n    sock.close()\n    return reply.decode()\n";

    /// `source`, each line indented by `levels` levels.
    fn indent(source: &str, levels: usize) -> String {
        let pad = "    ".repeat(levels);
        source
            .lines()
            .map(|l| {
                if l.is_empty() {
                    String::new()
                } else {
                    format!("{pad}{l}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    }

    /// A class `name` of `members`, nested in the classes `outer`, outermost first.
    fn class(outer: &[&str], name: &str, members: &[&str]) -> String {
        let mut src = String::new();
        for (depth, o) in outer.iter().enumerate() {
            src += &indent(&format!("class {o}:"), depth);
        }
        src += &indent(&format!("class {name}:"), outer.len());
        for m in members {
            src += &indent(m, outer.len() + 1);
            src += "\n";
        }
        src
    }

    /// Runs the last pass on the old method `o` and the new method `n`, after checking
    /// that both are free and scored at least [`NAME_FLOOR`] and that each of the
    /// classes `classes` (old name, new name) has a link as `linked` says. Returns the
    /// score and the link of `o` after the pass, with whether `n` has any link.
    fn methods_pass(
        old: &[(&str, &str)],
        new: &[(&str, &str)],
        (o, n): (&str, &str),
        classes: (&str, &str),
        linked: (bool, bool),
    ) -> (f64, Option<(At, Option<f64>)>, At, bool) {
        with_state(old, new, |st| {
            let (o, n) = (find(st, true, o), find(st, false, n));
            let (oc, nc) = (find(st, true, classes.0), find(st, false, classes.1));
            assert!(st.free(o, n), "an earlier pass linked an end");
            let score = st.pair_score(o, n).unwrap().expect("scored");
            assert!(score >= NAME_FLOOR, "{score}");
            assert_eq!(
                (st.old_link(oc).is_some(), st.new_link(nc).is_some()),
                linked,
                "the classes' links"
            );
            st.referenced().unwrap();
            let link = st.old_link(o).map(|l| (l.other, l.guess));
            (score, link, n, st.new_link(n).is_some())
        })
    }

    /// `method` renamed `run`.
    fn run(method: &str) -> String {
        method.replacen("def read(", "def run(", 1)
    }

    #[test]
    fn methods_of_two_unlinked_classes_of_other_names_are_not_linked() {
        let old_src = class(&[], "Reader", &[READ_OLD, OPEN]);
        let new_src = class(&[], "Loader", &[READ_NEW, SEND]);
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", new_src.as_str())]);
        let (_, link, _, n_linked) = methods_pass(
            &old,
            &new,
            ("Reader.read", "Loader.read"),
            ("Reader", "Loader"),
            (false, false),
        );
        assert_eq!(link, None);
        assert!(!n_linked);
    }

    #[test]
    fn a_container_s_name_is_read_as_a_definition_s_is() {
        let old_src = class(&[], "_Reader", &[READ_OLD, OPEN]);
        let new_src = class(&[], "Reader", &[READ_NEW, SEND]);
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", new_src.as_str())]);
        let (score, link, n, _) = methods_pass(
            &old,
            &new,
            ("_Reader.read", "Reader.read"),
            ("_Reader", "Reader"),
            (false, false),
        );
        assert_eq!(link, Some((n, Some(score))));
    }

    #[test]
    fn a_method_of_a_linked_class_is_linked_by_its_name_as_before() {
        // `Keeper` stays and loses `run`; `Loader`, created, has a `run`.
        let (run_old, run_new) = (run(READ_OLD), run(READ_NEW));
        let close = "def close(self):\n    self.handle.close()\n    self.handle = None\n    self.done = True\n";
        let old_src = class(&[], "Keeper", &[close, OPEN, &run_old]);
        let kept = class(&[], "Keeper", &[close, OPEN]);
        let new_src = class(&[], "Loader", &[&run_new, SEND]);
        let (old, new) = (
            [("a.py", old_src.as_str())],
            [("a.py", kept.as_str()), ("b.py", new_src.as_str())],
        );
        with_state(&old, &new, |st| {
            let link = st.old_link(find(st, true, "Keeper")).expect("kept");
            assert_eq!(link.other, find(st, false, "Keeper"));
        });
        let (score, link, n, _) = methods_pass(
            &old,
            &new,
            ("Keeper.run", "Loader.run"),
            ("Keeper", "Loader"),
            (true, false),
        );
        assert_eq!(link, Some((n, Some(score))));
    }

    #[test]
    fn a_method_moved_into_a_linked_class_is_linked_by_its_name_as_before() {
        // `Loader` is deleted with its `run`; `Keeper` stays and gains a `run`.
        let (run_old, run_new) = (run(READ_OLD), run(READ_NEW));
        let close = "def close(self):\n    self.handle.close()\n    self.handle = None\n    self.done = True\n";
        let kept = class(&[], "Keeper", &[close, OPEN]);
        let old_src = class(&[], "Loader", &[&run_old, SEND]);
        let new_src = class(&[], "Keeper", &[close, OPEN, &run_new]);
        let (old, new) = (
            [("a.py", kept.as_str()), ("b.py", old_src.as_str())],
            [("a.py", new_src.as_str())],
        );
        with_state(&old, &new, |st| {
            let link = st.new_link(find(st, false, "Keeper")).expect("kept");
            assert_eq!(link.other, find(st, true, "Keeper"));
        });
        let (score, link, n, _) = methods_pass(
            &old,
            &new,
            ("Loader.run", "Keeper.run"),
            ("Loader", "Keeper"),
            (false, true),
        );
        assert_eq!(link, Some((n, Some(score))));
    }

    #[test]
    fn a_class_linked_as_a_guess_counts_as_linked() {
        // `Keeper` is renamed `Holder` and loses `run`, and an earlier pass links the
        // two as a guess; `Loader`, created, has a `run`.
        let (run_old, run_new) = (run(READ_OLD), run(READ_NEW));
        let close = "def close(self):\n    self.handle.close()\n    self.handle = None\n    self.done = True\n";
        let old_src = class(&[], "Keeper", &[close, OPEN, &run_old]);
        let renamed = class(&[], "Holder", &[close, OPEN]);
        let new_src = class(&[], "Loader", &[&run_new, SEND]);
        let (old, new) = (
            [("a.py", old_src.as_str())],
            [("a.py", renamed.as_str()), ("b.py", new_src.as_str())],
        );
        with_state(&old, &new, |st| {
            let link = st.old_link(find(st, true, "Keeper")).expect("linked");
            assert_eq!(link.other, find(st, false, "Holder"));
            assert!(link.guess.is_some(), "linked as a guess");
        });
        let (score, link, n, _) = methods_pass(
            &old,
            &new,
            ("Keeper.run", "Loader.run"),
            ("Keeper", "Loader"),
            (true, false),
        );
        assert_eq!(link, Some((n, Some(score))));
    }

    #[test]
    fn a_container_s_ordinal_is_ignored() {
        // Two classes `Reader` in one file: the second is `Reader#2`. Its `run` and
        // that of a created `Reader` elsewhere are linked.
        let (run_old, run_new) = (run(READ_OLD), run(READ_NEW));
        let old_src = format!(
            "{}\n{}",
            class(&[], "Reader", &[OPEN]),
            class(&[], "Reader", &[&run_old])
        );
        let new_src = class(&[], "Reader", &[&run_new, SEND]);
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", new_src.as_str())]);
        let (score, link, n, _) = methods_pass(
            &old,
            &new,
            ("Reader#2.run", "Reader.run"),
            ("Reader#2", "Reader"),
            (false, false),
        );
        assert_eq!(link, Some((n, Some(score))));
    }

    #[test]
    fn the_container_compared_is_the_one_directly_around() {
        // The classes directly around share a name; those around them do not.
        let (run_old, run_new) = (run(READ_OLD), run(READ_NEW));
        let old_src = class(&["Outer"], "Inner", &[&run_old, OPEN]);
        let new_src = class(&["Wrapper"], "Inner", &[&run_new, SEND]);
        let (old, new) = ([("a.py", old_src.as_str())], [("b.py", new_src.as_str())]);
        with_state(&old, &new, |st| {
            let (oo, no) = (find(st, true, "Outer"), find(st, false, "Wrapper"));
            assert!(st.free(oo, no));
        });
        let (score, link, n, _) = methods_pass(
            &old,
            &new,
            ("Outer.Inner.run", "Wrapper.Inner.run"),
            ("Outer.Inner", "Wrapper.Inner"),
            (false, false),
        );
        assert_eq!(link, Some((n, Some(score))));
        // The classes around them share a name; those directly around do not.
        let new_src = class(&["Outer"], "Other", &[&run_new, SEND]);
        let new = [("b.py", new_src.as_str())];
        with_state(&old, &new, |st| {
            let (oo, no) = (find(st, true, "Outer"), find(st, false, "Outer"));
            assert!(st.free(oo, no));
        });
        let (_, link, _, n_linked) = methods_pass(
            &old,
            &new,
            ("Outer.Inner.run", "Outer.Other.run"),
            ("Outer.Inner", "Outer.Other"),
            (false, false),
        );
        assert_eq!(link, None);
        assert!(!n_linked);
    }

    #[test]
    fn a_pair_the_votes_linked_is_left_alone() {
        // `fetch_rows` becomes `load_table` by the vote of `report`. A `_fetch_rows`
        // is also created, alike enough to `fetch_rows` to be linked by its name were
        // `fetch_rows` free.
        // The bodies of `fetch_rows` and `load_table` are those of the vote tests of
        // the whole matcher, which score over the floor.
        let fetch = "def fetch_rows(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    cursor.close()\n    if limit:\n        rows = rows[:limit]\n    return rows\n\n";
        let load = "def load_table(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(table)\n    rows = []\n    for line in cursor:\n        if line:\n            rows.append(line.split(\",\"))\n    if limit:\n        rows = rows[:limit]\n    return rows\n\n";
        let private = "def _fetch_rows(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(\"select id from \" + table)\n    found = list(cursor)\n    conn.commit()\n    return found[:limit]\n\n";
        let old_src = format!("{fetch}def report(c):\n    return len(fetch_rows(c, \"t\", 3))\n");
        let new_src =
            format!("{load}{private}def report(c):\n    return len(load_table(c, \"t\", 3))\n");
        let (old, new) = ([("a.py", old_src.as_str())], [("a.py", new_src.as_str())]);
        with_state(&old, &new, |st| {
            let o = find(st, true, "fetch_rows");
            let (voted, named) = (
                find(st, false, "load_table"),
                find(st, false, "_fetch_rows"),
            );
            assert!(st.free(o, voted) && st.free(o, named));
            let score = st.pair_score(o, named).unwrap().expect("scored");
            assert!(score >= NAME_FLOOR, "{score}");
            st.referenced().unwrap();
            let link = st.old_link(o).expect("linked by the vote");
            assert_eq!(link.other, voted);
            assert_eq!(link.guess, st.pair_score(o, voted).unwrap());
            assert!(st.new_link(named).is_none());
        });
    }

    #[test]
    fn a_linked_definition_does_not_count_against_its_name() {
        // `check_tags` is kept; a deleted `_check_tags` of the same file is still alone
        // of its name among the definitions without a link.
        let kept = "def check_tags(names):\n    return [n for n in names if n]\n\n";
        let old_src = format!(
            "{kept}{}",
            CHECK_TAGS.replace("def check_tags", "def _check_tags")
        );
        let (old, new) = (
            [("a.py", old_src.as_str())],
            [("a.py", kept), ("b.py", ENGINE)],
        );
        with_state(&old, &new, |st| {
            let link = st.old_link(find(st, true, "check_tags")).expect("kept");
            assert_eq!(link.other, find(st, false, "check_tags"));
        });
        let out = last_pass(&old, &new, "_check_tags", "Engine._check_tags");
        assert!(out.score.is_some_and(|s| s >= NAME_FLOOR));
        assert_eq!(out.linked, Some(out.score));
    }

    #[test]
    fn a_pair_too_small_to_score_is_not_linked() {
        let old_src = "def check_tags():\n    return 1\n";
        let new_src = "class Engine:\n    def _check_tags(self):\n        return 2\n";
        let (old, new) = ([("a.py", old_src)], [("b.py", new_src)]);
        let out = last_pass(&old, &new, "check_tags", "Engine._check_tags");
        assert_eq!(out.score, None);
        assert!(!out.o_linked && !out.n_linked);
    }

    #[test]
    fn the_round_runs_when_nothing_voted() {
        // The function is renamed in place and rewritten; nothing uses it.
        let new_src = ENGINE
            .replace("class Engine:\n", "")
            .lines()
            .map(|l| l.strip_prefix("    ").unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n");
        let (old, new) = ([("a.py", CHECK_TAGS)], [("a.py", new_src.as_str())]);
        let e = evidence_of(&old, &new);
        assert!(e.votes.is_empty(), "{:?}", votes(&e));
        let out = last_pass(&old, &new, "check_tags", "_check_tags");
        assert!(out.score.is_some_and(|s| s >= NAME_FLOOR));
        assert_eq!(out.linked, Some(out.score));
    }

    #[test]
    fn a_language_with_no_prefixes_links_equal_names_only() {
        let old_src = "module A where\n\nf :: [Int] -> Int\nf xs = sum (map (* 2) (filter even xs)) + length xs\n";
        let new_body = |name: &str| {
            format!(
                "module B where\n\n{name} :: [Int] -> Int\n{name} ys = sum (map (* 2) (takeWhile odd ys)) * maximum ys\n"
            )
        };
        let (plain, prefixed) = (new_body("f"), new_body("_f"));
        let old = [("A.hs", old_src)];
        let out = last_pass(&old, &[("B.hs", plain.as_str())], "f", "f");
        let score = out.score.expect("scored");
        assert!(
            (NAME_FLOOR..SIMILARITY_THRESHOLD).contains(&score),
            "{score}"
        );
        assert_eq!(out.linked, Some(Some(score)));
        let out = last_pass(&old, &[("B.hs", prefixed.as_str())], "f", "_f");
        assert!(out.score.is_some_and(|s| s >= NAME_FLOOR));
        assert!(!out.o_linked && !out.n_linked);
    }
}
