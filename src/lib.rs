mod config;
mod filter;
mod markdown;
mod repo;
mod textmeta;

use std::path::Path;

pub use markdown::{export_markdown, restore_directory, Stats};

pub fn run() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "/?" | "help") {
        print_usage();
        return Ok(());
    }
    if args.len() < 3 {
        print_usage();
        anyhow::bail!("informe o modo e os dois caminhos");
    }
    let mode = args.remove(0);
    let mode = mode.trim_start_matches(['/', '-']).to_ascii_lowercase();
    let first = Path::new(&args[0]);
    let second = Path::new(&args[1]);
    match mode.as_str() {
        "md" => {
            export_markdown(first, second)?;
        }
        "dir" => {
            restore_directory(first, second)?;
        }
        _ => anyhow::bail!("modo inválido: {mode}. Use md ou dir"),
    }
    Ok(())
}

fn print_usage() {
    println!("repo2md — pasta para Markdown e de volta");
    println!("Versão em Rust do dir2md");
    println!();
    println!("Uso:");
    println!("  repo2md md  <pasta_origem> <arquivo.md>");
    println!("  repo2md dir <arquivo.md> <pasta_destino>");
    println!();
    println!("Os modos /md e /dir também são aceitos.");
    println!();
    println!("Exclusão (as fontes se somam; uma não anula a outra):");
    println!("  1. Metadado de repositório reconhecido (.git, .svn, .hg) — sempre");
    println!("  2. repo2md.cfg global, na pasta do executável");
    println!("     (se não existir, usa dir2md.cfg no mesmo lugar)");
    println!("  3. repo2md.cfg ou dir2md.cfg na pasta alvo ou numa pasta ancestral");
    println!("  4. .gitignore da pasta alvo, se @gitignore=on (padrão)");
    println!();
    println!("Pastas excluídas aparecem na árvore e o conteúdo delas não entra.");
    println!("Arquivos binários entram na árvore e ficam de fora do conteúdo.");
}
