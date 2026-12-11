use std::path::{Path, PathBuf};

const CFG_NAMES: &[&str] = &["repo2md.cfg", "dir2md.cfg"];

const DEFAULT_RULES: &[&str] = &[".idea", ".vs", "node_modules", "target", "dist", "build"];

#[derive(Debug, Clone)]
pub struct Rules {
    pub patterns: Vec<String>,
    pub gitignore_enabled: bool,
}

pub fn load_rules(source_dir: &Path) -> Rules {
    let global_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    load_rules_from(source_dir, &global_dir)
}

pub fn load_rules_from(source_dir: &Path, global_dir: &Path) -> Rules {
    let mut gitignore_enabled = true;
    let mut patterns = Vec::new();
    let mut found_cfg = false;
    let mut global_cfg = None;

    if let Some(global) = find_cfg_in_dir(global_dir) {
        if let Some((flag, rules)) = read_rules(&global) {
            if let Some(enabled) = flag {
                gitignore_enabled = enabled;
                println!(
                    "Configuração global gitignore: {}",
                    if enabled { "on" } else { "off" }
                );
            }
            println!(
                "Arquivo de exclusão global carregado: {} ({} regras)",
                global.display(),
                rules.len()
            );
            patterns.extend(rules);
            global_cfg = Some(global);
            found_cfg = true;
        }
    }

    if let Some(local) = find_local_cfg(source_dir) {
        let same_as_global = global_cfg.as_ref().is_some_and(|global| same_file(global, &local));
        if !same_as_global {
            if let Some((flag, rules)) = read_rules(&local) {
                if let Some(enabled) = flag {
                    gitignore_enabled = enabled;
                    println!(
                        "Configuração local gitignore: {} (prevalece sobre a global)",
                        if enabled { "on" } else { "off" }
                    );
                }
                println!(
                    "Arquivo de exclusão local carregado: {} ({} regras)",
                    local.display(),
                    rules.len()
                );
                let mut merged = rules;
                merged.append(&mut patterns);
                patterns = merged;
                found_cfg = true;
            }
        }
    }

    if !found_cfg {
        patterns.extend(DEFAULT_RULES.iter().map(|s| (*s).to_string()));
        println!(
            "Nenhum repo2md.cfg/dir2md.cfg encontrado. Usando exclusões padrão: {}",
            DEFAULT_RULES.join(", ")
        );
    }

    Rules {
        patterns,
        gitignore_enabled,
    }
}

fn read_rules(path: &Path) -> Option<(Option<bool>, Vec<String>)> {
    match read_cfg(path) {
        Ok(text) => Some(parse_cfg(&text)),
        Err(err) => {
            eprintln!("Erro ao ler {}: {err}", path.display());
            None
        }
    }
}

pub fn parse_cfg(text: &str) -> (Option<bool>, Vec<String>) {
    let mut flag = None;
    let mut rules = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("@gitignore=") {
            if flag.is_none() {
                flag = Some(value.trim() != "off");
            }
            continue;
        }
        rules.push(line.to_string());
    }
    (flag, rules)
}

fn find_local_cfg(source_dir: &Path) -> Option<PathBuf> {
    let mut current = std::fs::canonicalize(source_dir).unwrap_or_else(|_| source_dir.to_path_buf());
    loop {
        if let Some(found) = find_cfg_in_dir(&current) {
            return Some(found);
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => return None,
        }
    }
}

fn find_cfg_in_dir(dir: &Path) -> Option<PathBuf> {
    for name in CFG_NAMES {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn read_cfg(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(decode_bytes(&bytes))
}

pub fn decode_bytes(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    text.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn cfg_parses_flag_and_skips_comments() {
        let (flag, rules) = parse_cfg("# c\n@gitignore=off\n.git\n\n*.log\n");
        assert_eq!(flag, Some(false));
        assert_eq!(rules, vec![".git".to_string(), "*.log".to_string()]);
    }

    #[test]
    fn local_rules_are_added_to_global_rules() {
        let root = std::env::temp_dir().join(format!("repo2md-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let global = root.join("global");
        let local = root.join("proj");
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&global).unwrap();
        fs::write(global.join("repo2md.cfg"), "@gitignore=off\n.git\n").unwrap();
        fs::write(local.join("repo2md.cfg"), "@gitignore=on\nsecret.txt\n").unwrap();

        let rules = load_rules_from(&local, &global);
        assert!(rules.gitignore_enabled);
        assert_eq!(rules.patterns, vec!["secret.txt".to_string(), ".git".to_string()]);
        let _ = fs::remove_dir_all(&root);
    }
}
