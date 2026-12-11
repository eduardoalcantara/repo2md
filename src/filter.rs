use std::path::Path;

use globset::{GlobBuilder, GlobMatcher};
use ignore::gitignore::{Gitignore, GitignoreBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Cfg,
    Git,
    Repo,
}

struct Pattern {
    dir_only: bool,
    kind: PatternKind,
}

enum PatternKind {
    Name(String),
    Path(String),
    Glob(GlobMatcher),
}

pub struct Filter {
    patterns: Vec<Pattern>,
    gitignore: Option<Gitignore>,
}

impl Filter {
    pub fn new(patterns: &[String], root: &Path, gitignore_enabled: bool) -> Self {
        let compiled = patterns.iter().filter_map(|raw| compile(raw)).collect();
        let gitignore = if gitignore_enabled {
            load_gitignore(root)
        } else {
            println!("Uso do .gitignore está desabilitado pela configuração");
            None
        };
        Self {
            patterns: compiled,
            gitignore,
        }
    }

    pub fn hit(&self, path: &Path, name: &str, rel: &str, is_dir: bool) -> Hit {
        let by_cfg = self.matches_cfg(name, rel, is_dir);
        let by_git = self.matches_git(path, is_dir);
        if by_cfg && by_git {
            Hit::Cfg
        } else if by_cfg {
            Hit::Cfg
        } else if by_git {
            Hit::Git
        } else {
            Hit::None
        }
    }

    pub fn matches_cfg(&self, name: &str, rel: &str, is_dir: bool) -> bool {
        let rel = rel.replace('\\', "/");
        let name_l = name.to_lowercase();
        let rel_l = rel.to_lowercase();
        self.patterns.iter().any(|pattern| {
            if pattern.dir_only && !is_dir {
                return false;
            }
            match &pattern.kind {
                PatternKind::Name(expected) => name_l == *expected,
                PatternKind::Path(expected) => rel_l == *expected || rel_l.ends_with(&format!("/{expected}")),
                PatternKind::Glob(glob) => glob.is_match(name) || glob.is_match(&rel),
            }
        })
    }

    fn matches_git(&self, path: &Path, is_dir: bool) -> bool {
        self.gitignore
            .as_ref()
            .is_some_and(|gi| gi.matched(path, is_dir).is_ignore())
    }
}

fn compile(raw: &str) -> Option<Pattern> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let dir_only = trimmed.ends_with('/') || trimmed.ends_with('\\');
    let body = trimmed.trim_end_matches(['/', '\\']).replace('\\', "/");
    if body.is_empty() {
        return None;
    }
    let kind = if body.contains('*') || body.contains('?') {
        match GlobBuilder::new(&body)
            .case_insensitive(true)
            .literal_separator(true)
            .build()
        {
            Ok(glob) => PatternKind::Glob(glob.compile_matcher()),
            Err(_) => PatternKind::Name(body.to_lowercase()),
        }
    } else if body.contains('/') {
        PatternKind::Path(body.to_lowercase())
    } else {
        PatternKind::Name(body.to_lowercase())
    };
    Some(Pattern { dir_only, kind })
}

fn load_gitignore(root: &Path) -> Option<Gitignore> {
    let path = root.join(".gitignore");
    if !path.is_file() {
        return None;
    }
    let mut builder = GitignoreBuilder::new(root);
    if let Some(err) = builder.add(&path) {
        eprintln!("Erro ao carregar {}: {err}", path.display());
        return None;
    }
    match builder.build() {
        Ok(gi) => {
            println!("Arquivo .gitignore carregado: {}", path.display());
            Some(gi)
        }
        Err(err) => {
            eprintln!("Erro ao interpretar {}: {err}", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn filter(patterns: &[&str]) -> Filter {
        let owned: Vec<String> = patterns.iter().map(|s| (*s).to_string()).collect();
        Filter::new(&owned, Path::new("."), false)
    }

    #[test]
    fn name_rule_matches_basename_only() {
        let filter = filter(&[".git", "*.md"]);
        assert_eq!(
            filter.hit(&PathBuf::from(".git"), ".git", ".git", true),
            Hit::Cfg
        );
        assert_eq!(
            filter.hit(Path::new("docs/leiame.md"), "leiame.md", "docs/leiame.md", false),
            Hit::Cfg
        );
        assert_eq!(
            filter.hit(Path::new("src/main.rs"), "main.rs", "src/main.rs", false),
            Hit::None
        );
    }

    #[test]
    fn directory_suffix_does_not_hide_files() {
        let filter = filter(&["node_modules/"]);
        assert!(filter.matches_cfg("node_modules", "pkg/node_modules", true));
        assert!(!filter.matches_cfg("node_modules", "pkg/node_modules", false));
    }
}
