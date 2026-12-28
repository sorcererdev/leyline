//! The working folder as the dependency questions read it: its definitions read from the
//! store, the definitions that count as edited, and those that write a name.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{DefId, Settled, config_of};
use sorcerer_leyline_history::{
    CommitId, Error, SemanticDiff, defs_at, inputs_changed, semantic_diff,
};
use sorcerer_leyline_lang::{Budget, address, by_name, parse_file};
use sorcerer_leyline_store::SqliteStore;

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::domain::questions::tables::Tables;
use crate::domain::questions::worktree::{FolderFile, Worktree, whole_word};
use crate::usecases::index_history::index_revs;

impl Worktree {
    /// The folder `folder` on `base`: HEAD's history and the folder's step indexed, and
    /// the semantic diff from `base`, then [`Worktree::of`].
    pub(crate) fn read(env: &Env, base: &CommitId, folder: &CommitId) -> Result<Worktree, Failure> {
        let mut store = env.open_store()?;
        index_revs(&mut env.reading(&mut store), std::slice::from_ref(folder))?;
        let diff = semantic_diff(&env.repo, &mut store, base, folder, &env.options)?;
        Worktree::of(env, &store, folder, &diff)
    }

    /// The folder `folder`, read with `diff`, the semantic diff from its base, in `store`,
    /// where the folder's step is indexed. A definition in a file that does not differ
    /// continues the one at its address.
    pub(crate) fn of(
        env: &Env,
        store: &SqliteStore,
        folder: &CommitId,
        diff: &SemanticDiff,
    ) -> Result<Worktree, Failure> {
        let keys = env
            .folder_keys()
            .ok_or_else(|| Failure::error("the working folder was not read"))?;
        let mut forth = BTreeMap::new();
        let mut back = BTreeMap::new();
        let mut guesses = BTreeMap::new();
        for p in &diff.pairs {
            forth.insert(p.from.clone(), Some(p.to.clone()));
            back.insert(p.to.clone(), Some(p.from.clone()));
            if let Some(g) = p.guess {
                guesses.insert(p.to.clone(), g);
            }
        }
        for removed in &diff.removed {
            forth.insert(removed.clone(), None);
        }
        for added in &diff.added {
            back.insert(added.clone(), None);
        }
        let mut files: BTreeMap<String, FolderFile> = BTreeMap::new();
        let mut defs = BTreeMap::new();
        let mut order = Vec::new();
        for d in defs_at(&env.repo, store, folder, &env.options)? {
            let here = address(&d.path, &d.def.name);
            let Some(language) = by_name(&d.language) else {
                continue;
            };
            let file = files.entry(d.path.clone()).or_insert_with(|| FolderFile {
                language,
                blob: d.blob.clone(),
                defs: Vec::new(),
            });
            defs.insert(here.clone(), (d.path.clone(), file.defs.len()));
            file.defs.push(d.def);
            order.push(here);
        }
        let mut edited: BTreeSet<String> = diff.added.iter().cloned().collect();
        edited.extend(diff.changed.iter().map(|c| c.address.clone()));
        edited.extend(
            defs.iter()
                .filter(|(_, (path, _))| keys.held.contains(path))
                .map(|(here, _)| here.clone()),
        );
        let renamed_only = diff
            .references_updated
            .iter()
            .map(|u| u.address.clone())
            .chain(
                diff.moved
                    .iter()
                    .filter(|m| m.references_updated)
                    .map(|m| m.to.clone()),
            )
            .collect();
        Ok(Worktree {
            inputs_changed: Vec::new(),
            renamed_only,
            keys,
            forth,
            back,
            guesses,
            files,
            defs,
            order,
            edited,
        })
    }

    /// The bytes of the folder's file at `path`: those the folder read for a file held
    /// at HEAD's reading, else those of its blob. No file of the folder is opened here:
    /// each is read once, when the folder is.
    pub(crate) fn bytes(&self, env: &Env, path: &str) -> Result<Vec<u8>, Failure> {
        if self.held(path) {
            return env
                .repo
                .folder()
                .and_then(|f| f.held_bytes(path))
                .map(<[u8]>::to_vec)
                .ok_or_else(|| Failure::error(format!("{path} was not read")));
        }
        Ok(env.repo.read_blob(&self.files[path].blob)?)
    }

    /// The names each definition of the folder's file at `path` writes, as the
    /// dependency half reads them at a commit: the texts of its name leaves, in the
    /// file's order; none for one whose names cannot be had. Those that bind are kept:
    /// an import binds the names a commit's alias pairs are made of, which HEAD's table
    /// cannot have for the folder.
    pub(crate) fn names(&self, env: &Env, path: &str) -> Result<Vec<Option<Vec<String>>>, Failure> {
        let file = &self.files[path];
        let source = env.repo.read_blob(&file.blob)?;
        let seconds = env.options.file_budget_seconds;
        let over = |_| {
            Failure::from(Error::OverBudget {
                path: path.to_string(),
                seconds,
            })
        };
        let parsed = parse_file(file.language, &source, Budget::seconds(seconds)).map_err(over)?;
        (0..file.defs.len())
            .map(|i| {
                let names = parsed.names(i, &[]).map_err(over)?;
                Ok(names.map(|names| {
                    names
                        .iter()
                        .filter_map(|n| source.get(n.range.clone()))
                        .map(|t| String::from_utf8_lossy(t).into_owned())
                        .collect()
                }))
            })
            .collect()
    }

    /// Compares with HEAD's the files the indexers of `languages` would be shown that no
    /// language claims: those that differ are the answer's `inputs_changed`.
    pub(crate) fn compare_inputs(&mut self, env: &Env, languages: &[&str]) -> Result<(), Failure> {
        let exports: Vec<_> = languages
            .iter()
            .filter_map(|l| by_name(l).and_then(config_of))
            .map(|c| c.export_set())
            .collect();
        let shown = |path: &str| exports.iter().any(|e| e.is_match(path));
        let base = env
            .repo
            .folder()
            .map(|f| f.base.clone())
            .ok_or_else(|| Failure::error("the working folder was not read"))?;
        self.inputs_changed = inputs_changed(&env.repo, &base, &env.options, &shown)?;
        Ok(())
    }

    /// Adds to the definitions that count as edited (design, section 6, as ruled):
    ///
    /// - b. those in another file than the definition at HEAD they continue;
    /// - c. those that, at HEAD, use a definition the folder removed (a name whose
    ///   candidates were all turned away uses each of them, here and in d);
    /// - d. those that, at HEAD, use a definition whose address differs in the folder,
    ///   unless it stayed in its file and their names in the folder hold its new own
    ///   name (names that cannot be had hold nothing);
    /// - e. every definition inside one that counts as edited by a, c or d: the text of
    ///   a container (a module, a class) binds names for what it holds.
    pub(crate) fn widen(&mut self, env: &Env, tables: &Tables) -> Result<(), Failure> {
        let mut counts = self.edited.clone();
        let mut moved_files = BTreeSet::new();
        let mut cache: BTreeMap<String, Vec<Option<Vec<String>>>> = BTreeMap::new();
        for places in &tables.tables {
            let head_path = |d: DefId| {
                places.files[places.defs[d as usize].file as usize]
                    .path
                    .as_str()
            };
            // b.
            for (d, def) in places.defs.iter().enumerate() {
                if let Some(here) = self.here(&def.address)
                    && self.path(&here).is_some_and(|p| p != head_path(d as DefId))
                {
                    moved_files.insert(here);
                }
            }
            // c and d.
            for name in &places.names {
                // A name whose candidates were all turned away uses each of them.
                let (Settled::Defs(ids) | Settled::TurnedAway(ids)) = &name.what else {
                    continue;
                };
                let Some(user) = self.here(&places.defs[name.def as usize].address) else {
                    continue;
                };
                if counts.contains(&user) {
                    continue;
                }
                for &id in ids {
                    let used = &places.defs[id as usize].address;
                    let Some(now) = self.here(used) else {
                        counts.insert(user.clone());
                        break;
                    };
                    if &now == used {
                        continue;
                    }
                    let stayed = self.path(&now) == Some(head_path(id));
                    let writes_new = match (stayed, self.def(&user), self.own_name(&now)) {
                        (true, Some((path, _, index)), Some(own)) => {
                            if !cache.contains_key(path) {
                                cache.insert(path.to_string(), self.names(env, path)?);
                            }
                            cache[path][index]
                                .as_ref()
                                .is_some_and(|ids| ids.contains(&own))
                        }
                        _ => false,
                    };
                    if !writes_new {
                        counts.insert(user.clone());
                        break;
                    }
                }
            }
        }
        // e.
        let containers: Vec<String> = counts.iter().cloned().collect();
        for here in containers {
            counts.extend(self.within(&here));
        }
        counts.extend(moved_files);
        self.edited = counts;
        Ok(())
    }

    /// Of the folder's definitions that `among` keeps (by address and path), those whose
    /// text in the folder writes one of the names `names` gives for their file's path:
    /// whose names ([`Worktree::names`]) hold it, or cannot be had; or, in a file held at HEAD's
    /// reading, every definition of the file when its bytes on disk hold one as a whole
    /// word. A file whose bytes hold none of its names as a whole word is not parsed.
    pub(crate) fn writers(
        &self,
        env: &Env,
        names: &dyn Fn(&str) -> Vec<String>,
        among: &dyn Fn(&str, &str) -> bool,
    ) -> Result<BTreeSet<String>, Failure> {
        let mut by_file: BTreeMap<&str, Vec<(&str, usize)>> = BTreeMap::new();
        for here in &self.order {
            if let Some((path, _, index)) = self.def(here)
                && among(here, path)
            {
                by_file.entry(path).or_default().push((here, index));
            }
        }
        let mut out = BTreeSet::new();
        for (path, defs) in by_file {
            let names: Vec<String> = names(path).into_iter().filter(|n| !n.is_empty()).collect();
            let bytes = self.bytes(env, path)?;
            let text = String::from_utf8_lossy(&bytes);
            if !names.iter().any(|n| whole_word(&text, n)) {
                continue;
            }
            if self.held(path) {
                out.extend(defs.iter().map(|(here, _)| here.to_string()));
                continue;
            }
            let written = self.names(env, path)?;
            for (here, index) in defs {
                let writes = match written.get(index) {
                    Some(Some(ids)) => ids.iter().any(|i| names.contains(i)),
                    // Names that cannot be had count as writing the name.
                    _ => true,
                };
                if writes {
                    out.insert(here.to_string());
                }
            }
        }
        Ok(out)
    }
}
