fn main() -> std::process::ExitCode {
    match ebi_lsp::run(std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(status) => std::process::ExitCode::from(status),
        Err(error) => {
            eprintln!("ebi-lsp: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
