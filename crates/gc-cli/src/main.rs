fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let json = args.iter().any(|argument| argument == "--json");
    let code = gc_cli::run(args).unwrap_or_else(|error| gc_cli::report_error(error, json));
    std::process::ExitCode::from(code as u8)
}
