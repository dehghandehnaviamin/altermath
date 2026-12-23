//! Chooses the migrations to judge, and reads the earlier ones for what they say
//! about the tables.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use altermath_core::DatabaseKind;
use altermath_parser::{is_migration, load_files, load_migration, sql_files, MigrationInput};
use altermath_schema::Schema;
use anyhow::{bail, Context};

use crate::cli::Scope;
use crate::commands::load_path;

pub struct Selection {
    /// What to judge, in order, with the path to show.
    pub inputs: Vec<(PathBuf, MigrationInput)>,
    /// The tables before the first input runs.
    pub known: Schema,
    /// Whether the inputs run one after the other.
    pub in_sequence: bool,
}

pub fn select(
    paths: &[PathBuf],
    scope: &Scope,
    database: DatabaseKind,
) -> anyhow::Result<Selection> {
    let mut known = Schema::default();
    let Some(commit) = &scope.since else {
        let inputs = paths
            .iter()
            .map(|path| Ok((path.clone(), load_path(path, database)?)))
            .collect::<anyhow::Result<Vec<_>>>()?;
        let skipped: usize = inputs.iter().map(|(_, input)| input.rollback_files).sum();
        note_skipped(skipped);
        let judged: HashSet<PathBuf> = paths.iter().map(|path| canonical(path)).collect();
        replay_history(&mut known, scope, database, |path| {
            judged.iter().any(|judged| path.starts_with(judged))
        })?;
        return Ok(Selection {
            inputs,
            known,
            in_sequence: false,
        });
    };

    let changes = changes_since(commit, paths)?;
    let new: HashSet<PathBuf> = changes.added.iter().map(|path| canonical(path)).collect();
    let mut files = Vec::new();
    let mut older = Vec::new();
    let mut skipped = 0;
    for path in paths {
        let (found, rollback) = if path.is_dir() {
            sql_files(path)?
        } else {
            (vec![path.clone()], 0)
        };
        if found.is_empty() && rollback == 0 {
            bail!("no .sql files found in {}", path.display());
        }
        skipped += changes
            .added
            .iter()
            .filter(|added| !is_migration(added))
            .count()
            .min(rollback);
        for file in found {
            let list = if new.contains(&canonical(&file)) {
                &mut files
            } else {
                &mut older
            };
            if !list.contains(&file) {
                list.push(file);
            }
        }
    }
    note_skipped(skipped);
    if changes.modified > 0 {
        eprintln!(
            "note: {} migration(s) from before {commit} were changed, which is not checked",
            changes.modified
        );
    }
    if !files.is_empty() {
        replay_history(&mut known, scope, database, |path| new.contains(path))?;
        replay(&mut known, &older, database)?;
    }
    let inputs = files
        .into_iter()
        .map(|file| {
            let input = load_migration(&file, database)?;
            Ok((file, input))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(Selection {
        inputs,
        known,
        in_sequence: true,
    })
}

fn note_skipped(files: usize) {
    if files > 0 {
        eprintln!("note: {files} file(s) that undo a migration were left out");
    }
}

/// Paths can be written in several ways.
fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn replay_history(
    known: &mut Schema,
    scope: &Scope,
    database: DatabaseKind,
    judged: impl Fn(&Path) -> bool,
) -> anyhow::Result<()> {
    let Some(dir) = &scope.history else {
        return Ok(());
    };
    let (mut files, _) = sql_files(dir)?;
    files.retain(|file| !judged(&canonical(file)));
    replay(known, &files, database)
}

fn replay(known: &mut Schema, files: &[PathBuf], database: DatabaseKind) -> anyhow::Result<()> {
    for input in load_files(files, database)? {
        for statement in &input.statements {
            known.replay(statement);
        }
    }
    Ok(())
}

struct Changes {
    added: Vec<PathBuf>,
    /// Migrations that were there before and are different now.
    modified: usize,
}

/// Files under `paths` that are not in `commit`, committed or not.
fn changes_since(commit: &str, paths: &[PathBuf]) -> anyhow::Result<Changes> {
    if commit.is_empty() || commit.starts_with('-') {
        bail!("`{commit}` is not a commit");
    }
    // Git would find nothing at a path with a typo, and the check would pass.
    for path in paths {
        if !path.exists() {
            bail!("cannot read {}: no such file or directory", path.display());
        }
    }
    let commit_name = format!("{commit}^{{commit}}");
    git(&["rev-parse", "--verify", "--quiet", &commit_name], &[]).with_context(|| {
        format!(
            "git does not know the commit {commit}. A shallow clone needs `git fetch --depth=1 \
             origin {commit}` first"
        )
    })?;
    let to_root = git(&["rev-parse", "--show-cdup"], &[])?;
    let to_root = Path::new(to_root.trim_end_matches(['\r', '\n']));

    let mut changes = Changes {
        added: Vec::new(),
        modified: 0,
    };
    // A file that was only moved is not new.
    let diff = git(
        &[
            "diff",
            "--name-status",
            "-z",
            "-M100%",
            "--diff-filter=AM",
            commit,
        ],
        paths,
    )?;
    let mut fields = diff.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let path = to_root.join(path);
        if status == "A" {
            changes.added.push(path);
        } else if is_migration(&path) {
            changes.modified += 1;
        }
    }
    let untracked = git(
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
        ],
        paths,
    )?;
    let untracked = untracked.split('\0').filter(|path| !path.is_empty());
    changes
        .added
        .extend(untracked.map(|path| to_root.join(path)));
    Ok(changes)
}

fn git(arguments: &[&str], paths: &[PathBuf]) -> anyhow::Result<String> {
    let mut command = Command::new("git");
    command.args(arguments);
    if !paths.is_empty() {
        // Names with special characters are not patterns.
        command
            .env("GIT_LITERAL_PATHSPECS", "1")
            .arg("--")
            .args(paths);
    }
    let output = command.output().context("cannot run git")?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        bail!("git {} failed: {}", arguments[0], message.trim());
    }
    String::from_utf8(output.stdout).context("git printed a file name that is not UTF-8")
}
