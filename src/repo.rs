use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoKind {
    Git,
    Svn,
    Hg,
}

impl RepoKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Git => "Git",
            Self::Svn => "Subversion",
            Self::Hg => "Mercurial",
        }
    }

    pub fn metadata(self) -> &'static str {
        match self {
            Self::Git => ".git",
            Self::Svn => ".svn",
            Self::Hg => ".hg",
        }
    }
}

/// A pasta em si é um banco Git (repositório bare ou a pasta `.git`).
pub fn is_git_database(dir: &Path) -> bool {
    dir.join("HEAD").is_file() && dir.join("objects").is_dir()
}

/// Se `dir` é a raiz de um repositório de trabalho, devolve o tipo.
pub fn detect_work_tree(dir: &Path) -> Option<RepoKind> {
    for name in [".git", ".svn", ".hg"] {
        let path = dir.join(name);
        if metadata_kind(&path, name).is_some() {
            return metadata_kind(&path, name);
        }
    }
    None
}

/// `path` é metadado de repositório (e não uma pasta qualquer com o mesmo nome).
pub fn metadata_kind(path: &Path, name: &str) -> Option<RepoKind> {
    match name.to_ascii_lowercase().as_str() {
        ".git" if is_git_metadata(path) => Some(RepoKind::Git),
        ".svn" if is_svn_metadata(path) => Some(RepoKind::Svn),
        ".hg" if is_hg_metadata(path) => Some(RepoKind::Hg),
        _ => None,
    }
}

fn is_git_metadata(path: &Path) -> bool {
    if path.is_dir() {
        return path.join("HEAD").is_file() || (path.join("config").is_file() && path.join("objects").is_dir());
    }
    if path.is_file() {
        return file_starts_with(path, b"gitdir:");
    }
    false
}

fn is_svn_metadata(path: &Path) -> bool {
    path.is_dir()
        && (path.join("wc.db").is_file() || path.join("format").is_file() || path.join("entries").is_file())
}

fn is_hg_metadata(path: &Path) -> bool {
    path.is_dir()
        && (path.join("dirstate").is_file()
            || path.join("requires").is_file()
            || path.join("store").is_dir())
}

fn file_starts_with(path: &Path, prefix: &[u8]) -> bool {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(_) => return false,
    };
    let mut buf = [0u8; 64];
    let read = file.read(&mut buf).unwrap_or(0);
    let head = &buf[..read];
    let head = trim_ascii_start(head);
    head.len() >= prefix.len() && head[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn trim_ascii_start(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    &bytes[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_real_git_dir_from_a_folder_with_the_same_name() {
        let root = std::env::temp_dir().join(format!("repo2md-repo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("real/.git")).unwrap();
        fs::write(root.join("real/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir_all(root.join("falso/.git")).unwrap();
        fs::write(root.join("falso/.git/nota.txt"), "nao sou git\n").unwrap();
        fs::create_dir_all(root.join("modulo")).unwrap();
        fs::write(root.join("modulo/.git"), "gitdir: ../.git/modules/modulo\n").unwrap();

        assert_eq!(detect_work_tree(&root.join("real")), Some(RepoKind::Git));
        assert_eq!(detect_work_tree(&root.join("falso")), None);
        assert_eq!(
            metadata_kind(&root.join("modulo/.git"), ".git"),
            Some(RepoKind::Git)
        );
        let _ = fs::remove_dir_all(&root);
    }
}
