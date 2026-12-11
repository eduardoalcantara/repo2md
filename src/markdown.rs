use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config;
use crate::filter::{Filter, Hit};
use crate::repo;
use crate::textmeta::{self, Captured};

pub const MARKER: &str = "<!-- repo2md v1 -->";
const TREE_TITLE: &str = "# Árvore de Diretórios";
const CONTENT_TITLE: &str = "# Conteúdos";
const MAX_TEXT_BYTES: u64 = 8 * 1024 * 1024;

const BINARY_EXTENSIONS: &[&str] = &[
    "exe", "dll", "so", "dylib", "bin", "run", "com", "scr", "msi", "msm", "app", "deb", "rpm",
    "pkg", "dmg", "iso", "o", "obj", "lib", "a", "pyc", "pyo", "class", "jar", "war", "ear", "apk",
    "ipa", "whl", "egg", "jpg", "jpeg", "png", "gif", "bmp", "tiff", "tif", "ico", "svg", "webp",
    "psd", "ai", "eps", "raw", "cr2", "nef", "orf", "sr2", "mp4", "avi", "mkv", "mov", "wmv", "flv",
    "webm", "m4v", "mpg", "mpeg", "3gp", "3g2", "asf", "rm", "rmvb", "vob", "ogv", "mts", "m2ts",
    "mp3", "wav", "flac", "aac", "ogg", "wma", "m4a", "opus", "ape", "tta", "au", "ra", "amr", "ac3",
    "dts", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pps", "ppsx", "odt", "ods", "odp", "rtf",
    "xps", "pdf", "zip", "rar", "7z", "tar", "gz", "bz2", "xz", "z", "cab", "ace", "lzh", "sit",
    "sitx", "db", "sqlite", "sqlite3", "mdb", "accdb", "fdb", "gdb", "nsf", "bak", "backup", "old",
    "tmp", "temp", "swp", "swo", "cache", "ttf", "otf", "woff", "woff2", "eot", "fon", "dat", "idx",
    "pack", "lock", "hprof", "trc",
];

#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub files_found: usize,
    pub files_included: usize,
    pub files_ignored: usize,
    pub dirs_found: usize,
    pub dirs_explored: usize,
    pub dirs_ignored: usize,
}

struct Report {
    cfg_dirs: Vec<String>,
    cfg_files: Vec<String>,
    git_dirs: Vec<String>,
    git_files: Vec<String>,
    repo_dirs: Vec<String>,
    repo_files: Vec<String>,
}

pub fn export_markdown(source: &Path, output: &Path) -> anyhow::Result<Stats> {
    if !source.is_dir() {
        anyhow::bail!("pasta de origem não encontrada: {}", source.display());
    }
    let source = fs::canonicalize(source)?;
    println!("Processando diretório: {}", source.display());

    if repo::is_git_database(&source) {
        println!("A pasta é um banco Git (bare ou .git). O conteúdo não será embutido.");
        return write_skipped_database(output);
    }
    if let Some(kind) = repo::detect_work_tree(&source) {
        println!(
            "Repositório {} detectado. {} será ignorado mesmo sem cfg.",
            kind.name(),
            kind.metadata()
        );
    }

    let rules = config::load_rules(&source);
    let filter = Filter::new(&rules.patterns, &source, rules.gitignore_enabled);
    let output_abs = output.canonicalize().ok();

    let mut tree = String::new();
    let mut contents = String::new();
    let mut stats = Stats::default();
    let mut report = Report {
        cfg_dirs: Vec::new(),
        cfg_files: Vec::new(),
        git_dirs: Vec::new(),
        git_files: Vec::new(),
        repo_dirs: Vec::new(),
        repo_files: Vec::new(),
    };

    walk(
        &source,
        &source,
        "",
        &filter,
        output_abs.as_deref(),
        &mut tree,
        &mut contents,
        &mut stats,
        &mut report,
    )?;

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut file = fs::File::create(output)?;
    write!(
        file,
        "{MARKER}\n\n{TREE_TITLE}\n\n{tree}\n{CONTENT_TITLE}\n\n{contents}"
    )?;
    println!("Salvando arquivo Markdown: {}", output.display());
    print_stats(&stats, &report);
    Ok(stats)
}

fn walk(
    root: &Path,
    dir: &Path,
    indent: &str,
    filter: &Filter,
    output: Option<&Path>,
    tree: &mut String,
    contents: &mut String,
    stats: &mut Stats,
    report: &mut Report,
) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by(|a, b| {
        a.file_name()
            .to_string_lossy()
            .to_lowercase()
            .cmp(&b.file_name().to_string_lossy().to_lowercase())
    });

    let last = entries.len().saturating_sub(1);
    for (index, entry) in entries.iter().enumerate() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let path = entry.path();
        if output.is_some_and(|out| same_path(&path, out)) {
            continue;
        }
        let file_type = entry.file_type()?;
        let branch = if index == last { "└── " } else { "├── " };
        let rel = relative_slash(root, &path);
        let is_link = file_type.is_symlink();
        let is_dir = !is_link && path.is_dir();
        let hit = if repo::metadata_kind(&path, &name).is_some() {
            Hit::Repo
        } else {
            filter.hit(&path, &name, &rel, is_dir)
        };

        if is_dir {
            stats.dirs_found += 1;
            tree.push_str(&format!("{indent}{branch}{name}/\n"));
            if hit != Hit::None {
                stats.dirs_ignored += 1;
                remember(report, hit, true, &rel);
                continue;
            }
            stats.dirs_explored += 1;
            let next_indent = if index == last {
                format!("{indent}    ")
            } else {
                format!("{indent}│   ")
            };
            walk(
                root,
                &path,
                &next_indent,
                filter,
                output,
                tree,
                contents,
                stats,
                report,
            )?;
        } else {
            stats.files_found += 1;
            tree.push_str(&format!("{indent}{branch}{name}\n"));
            if hit != Hit::None {
                stats.files_ignored += 1;
                remember(report, hit, false, &rel);
                continue;
            }
            match read_included_text(&path) {
                Ok(Some(captured)) => {
                    append_file(contents, &rel, &captured);
                    stats.files_included += 1;
                }
                Ok(None) => stats.files_ignored += 1,
                Err(err) => {
                    eprintln!("Erro ao processar {}: {err}", path.display());
                    stats.files_ignored += 1;
                }
            }
        }
    }
    Ok(())
}

fn remember(report: &mut Report, hit: Hit, is_dir: bool, rel: &str) {
    let list = match (hit, is_dir) {
        (Hit::Cfg, true) => &mut report.cfg_dirs,
        (Hit::Cfg, false) => &mut report.cfg_files,
        (Hit::Git, true) => &mut report.git_dirs,
        (Hit::Git, false) => &mut report.git_files,
        (Hit::Repo, true) => &mut report.repo_dirs,
        (Hit::Repo, false) => &mut report.repo_files,
        (Hit::None, _) => return,
    };
    if !list.iter().any(|item| item == rel) {
        list.push(rel.to_string());
    }
}

fn append_file(contents: &mut String, rel: &str, captured: &Captured) {
    let fence = fence_for(&captured.stored);
    contents.push_str(&format!("```{rel}```\n{}\n", textmeta::opening_fence(&fence, &captured.meta)));
    contents.push_str(&captured.stored);
    // Quebra estrutural, sempre separada da quebra final do próprio arquivo.
    contents.push('\n');
    contents.push_str(&format!("{fence}\n\n"));
}

fn fence_for(text: &str) -> String {
    let mut width = 10;
    loop {
        let fence = "`".repeat(width);
        if !text.contains(&fence) {
            return fence;
        }
        width += 1;
    }
}

fn read_included_text(path: &Path) -> io::Result<Option<Captured>> {
    if is_binary_extension(path) {
        return Ok(None);
    }
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_TEXT_BYTES {
        eprintln!(
            "Arquivo grande demais, ignorado ({} bytes): {}",
            meta.len(),
            path.display()
        );
        return Ok(None);
    }
    let mtime = meta.modified().ok().and_then(unix_seconds);
    let bytes = fs::read(path)?;
    Ok(textmeta::capture(&bytes, mtime))
}

fn unix_seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH).ok().map(|duration| duration.as_secs())
}

fn is_binary_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    BINARY_EXTENSIONS.iter().any(|known| *known == ext)
}

fn relative_slash(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn print_stats(stats: &Stats, report: &Report) {
    println!();
    println!("Estatísticas do processamento:");
    println!("Arquivos encontrados: {}", stats.files_found);
    println!("Arquivos incluídos: {}", stats.files_included);
    println!("Arquivos ignorados: {}", stats.files_ignored);
    println!("Pastas encontradas: {}", stats.dirs_found);
    println!("Pastas exploradas: {}", stats.dirs_explored);
    println!("Pastas ignoradas: {}", stats.dirs_ignored);
    println!();
    print_list("Pastas ignoradas pelo cfg", &report.cfg_dirs);
    print_list("Arquivos ignorados pelo cfg", &report.cfg_files);
    print_list("Pastas ignoradas pelo .gitignore", &report.git_dirs);
    print_list("Arquivos ignorados pelo .gitignore", &report.git_files);
    print_list("Metadados de repositório ignorados (pastas)", &report.repo_dirs);
    print_list("Metadados de repositório ignorados (arquivos)", &report.repo_files);
}

fn print_list(title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    println!("{title} ({}):", items.len());
    for item in items.iter().take(40) {
        println!("  {item}");
    }
    if items.len() > 40 {
        println!("  ... e mais {}", items.len() - 40);
    }
    println!();
}

fn write_skipped_database(output: &Path) -> anyhow::Result<Stats> {
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut file = fs::File::create(output)?;
    writeln!(file, "{MARKER}")?;
    writeln!(file)?;
    writeln!(file, "{TREE_TITLE}")?;
    writeln!(file)?;
    writeln!(file, "(banco Git omitido)")?;
    writeln!(file)?;
    writeln!(file, "{CONTENT_TITLE}")?;
    writeln!(file)?;
    println!("Salvando arquivo Markdown: {}", output.display());
    let mut stats = Stats::default();
    stats.dirs_ignored = 1;
    Ok(stats)
}

pub fn restore_directory(markdown: &Path, target: &Path) -> anyhow::Result<usize> {
    if !markdown.is_file() {
        anyhow::bail!("arquivo Markdown não encontrado: {}", markdown.display());
    }
    println!("Recriando diretório a partir do Markdown...");
    println!("Arquivo: {}", markdown.display());
    println!("Destino: {}", target.display());

    let text = config::decode_bytes(&fs::read(markdown)?);
    let mut written = 0usize;
    let mut lines = text.split('\n');
    let mut saw_marker = false;
    let mut in_contents = false;

    while let Some(raw) = lines.next() {
        let line = raw.trim_end_matches('\r');
        if !saw_marker {
            if line.starts_with("<!-- repo2md") || line.starts_with("<!-- Dir2Md") {
                saw_marker = true;
            }
            continue;
        }
        if !in_contents {
            if line == CONTENT_TITLE {
                in_contents = true;
            }
            continue;
        }
        if let Some(rel) = file_header(line) {
            let Some(safe) = safe_relative(&rel) else {
                anyhow::bail!("caminho recusado no Markdown: {rel}");
            };
            let fence_line = lines
                .next()
                .ok_or_else(|| anyhow::anyhow!("delimitador ausente para {rel}"))?;
            let fence_line = fence_line.trim_end_matches('\r');
            let Some((fence, info)) = textmeta::split_opening_fence(fence_line) else {
                anyhow::bail!("delimitador inválido para {rel}");
            };
            let legacy = info.is_empty();
            let meta = textmeta::FileMeta::parse(&info);
            let mut body = String::new();
            let mut closed = false;
            for content_line in lines.by_ref() {
                let structural = content_line.trim_end_matches('\r');
                if structural == fence {
                    closed = true;
                    break;
                }
                if legacy {
                    body.push_str(structural);
                } else {
                    body.push_str(content_line);
                }
                body.push('\n');
            }
            if !closed {
                anyhow::bail!("delimitador não fechado para {rel}");
            }
            // A última quebra separa o conteúdo do delimitador; não faz parte do arquivo.
            if body.ends_with('\n') {
                body.pop();
            }
            let destination = target.join(safe);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&destination, meta.to_bytes(&body))?;
            if let Some(mtime) = meta.mtime {
                if let Err(err) = set_mtime(&destination, mtime) {
                    eprintln!("Não foi possível restaurar a data de {}: {err}", destination.display());
                }
            }
            written += 1;
        }
    }

    if !saw_marker {
        anyhow::bail!("o arquivo não tem o marcador repo2md nem Dir2Md");
    }
    println!("Diretório recriado: {written} arquivo(s) em {}", target.display());
    Ok(written)
}

fn set_mtime(path: &Path, seconds: u64) -> io::Result<()> {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
}

fn file_header(line: &str) -> Option<String> {
    if line.len() >= 7 && line.starts_with("```") && line.ends_with("```") {
        Some(line[3..line.len() - 3].to_string())
    } else {
        None
    }
}

fn safe_relative(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().replace('\\', "/");
    if raw.is_empty() || raw.starts_with('/') || raw.contains(':') {
        return None;
    }
    let path = PathBuf::from(&raw);
    if path.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return None;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_skips_git_and_keeps_text() {
        let root = std::env::temp_dir().join(format!("repo2md-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("proj");
        fs::create_dir_all(source.join(".git")).unwrap();
        fs::create_dir_all(source.join("src")).unwrap();
        fs::write(source.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(source.join("src/nota.txt"), "olá\ncasa").unwrap();
        fs::write(source.join(".gitignore"), "*.log\n").unwrap();
        fs::write(source.join("debug.log"), "nao entra\n").unwrap();
        fs::write(source.join("leiame.md"), "doc\n").unwrap();

        let markdown = root.join("proj.md");
        let stats = export_markdown(&source, &markdown).unwrap();
        let generated = fs::read_to_string(&markdown).unwrap();
        assert!(generated.contains("```src/nota.txt```"));
        assert!(generated.contains("olá\ncasa"));
        assert!(generated.contains(".git/"));
        assert!(!generated.contains("refs/heads/main"));
        assert!(!generated.contains("nao entra"));
        assert!(generated.contains("```leiame.md```"));
        assert!(generated.contains("```.gitignore```"));
        assert!(stats.dirs_ignored >= 1);
        assert_eq!(stats.files_included, 3);

        let restored = root.join("restaurado");
        let count = restore_directory(&markdown, &restored).unwrap();
        assert_eq!(count, 3);
        assert_eq!(
            fs::read_to_string(restored.join("src/nota.txt")).unwrap(),
            "olá\ncasa"
        );
        assert_eq!(fs::read_to_string(restored.join("leiame.md")).unwrap(), "doc\n");
        assert!(!restored.join(".git").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn real_git_metadata_is_skipped_even_when_cfg_omits_it() {
        let root = std::env::temp_dir().join(format!("repo2md-force-git-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("proj");
        fs::create_dir_all(source.join(".git")).unwrap();
        fs::create_dir_all(source.join("falso/.git")).unwrap();
        fs::write(source.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(source.join(".git/config"), "[core]\n").unwrap();
        fs::write(source.join("falso/.git/nota.txt"), "pasta comum\n").unwrap();
        fs::write(source.join("repo2md.cfg"), "so-este-nome.txt\n").unwrap();
        fs::write(source.join("visível.txt"), "fica\n").unwrap();

        let markdown = root.join("proj.md");
        export_markdown(&source, &markdown).unwrap();
        let generated = fs::read_to_string(&markdown).unwrap();
        assert!(generated.contains(".git/"));
        assert!(!generated.contains("refs/heads/main"));
        assert!(!generated.contains("[core]"));
        assert!(generated.contains("pasta comum"));
        assert!(generated.contains("```visível.txt```"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dynamic_fence_roundtrips_backticks_and_trailing_newline() {
        let root = std::env::temp_dir().join(format!("repo2md-fence-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("proj");
        fs::create_dir_all(&source).unwrap();
        let ticks = "`".repeat(10);
        let sample = format!("antes\n{ticks}\ndepois\n");
        fs::write(source.join("bloco.md"), &sample).unwrap();

        let markdown = root.join("out.md");
        export_markdown(&source, &markdown).unwrap();
        let generated = fs::read_to_string(&markdown).unwrap();
        assert!(generated.contains(&"`".repeat(11)));
        assert!(!generated.contains(&"`".repeat(12)));

        let restored = root.join("restaurado");
        restore_directory(&markdown, &restored).unwrap();
        assert_eq!(fs::read_to_string(restored.join("bloco.md")).unwrap(), sample);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restores_encoding_newlines_and_mtime_from_the_fence() {
        let root = std::env::temp_dir().join(format!("repo2md-meta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("proj");
        fs::create_dir_all(&source).unwrap();
        let ansi = b"caf\xe9\r\n".to_vec();
        let bom = b"\xEF\xBB\xBFoi\r\n".to_vec();
        fs::write(source.join("ansi.txt"), &ansi).unwrap();
        fs::write(source.join("bom.txt"), &bom).unwrap();
        let when = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        fs::OpenOptions::new()
            .write(true)
            .open(source.join("ansi.txt"))
            .unwrap()
            .set_modified(when)
            .unwrap();

        let markdown = root.join("out.md");
        export_markdown(&source, &markdown).unwrap();
        let generated = fs::read_to_string(&markdown).unwrap();
        assert!(generated.contains("`````````` eol=crlf encoding=ansi mtime=1700000000"));
        assert!(generated.contains("`````````` eol=crlf encoding=utf-8-bom"));

        let restored = root.join("restaurado");
        restore_directory(&markdown, &restored).unwrap();
        assert_eq!(fs::read(restored.join("ansi.txt")).unwrap(), ansi);
        assert_eq!(fs::read(restored.join("bom.txt")).unwrap(), bom);
        let restored_time = fs::metadata(restored.join("ansi.txt")).unwrap().modified().unwrap();
        assert_eq!(unix_seconds(restored_time), Some(1_700_000_000));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_parent_segments_on_restore() {
        let root = std::env::temp_dir().join(format!("repo2md-safe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let markdown = root.join("mau.md");
        fs::write(
            &markdown,
            "<!-- repo2md v1 -->\n\n# Conteúdos\n\n```../fora.txt```\n``````````\nx\n``````````\n",
        )
        .unwrap();
        let err = restore_directory(&markdown, &root.join("out")).unwrap_err();
        assert!(err.to_string().contains("recusado"));
        let _ = fs::remove_dir_all(&root);
    }
}
