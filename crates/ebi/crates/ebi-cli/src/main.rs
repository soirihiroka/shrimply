fn main() -> std::process::ExitCode {
    std::process::ExitCode::from(ebi_cli::run(std::env::args_os().skip(1).collect()))
}
