fn main() {
    if let Err(err) = repo2md::run() {
        eprintln!("erro: {err:#}");
        std::process::exit(1);
    }
}
