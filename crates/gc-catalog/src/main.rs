use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "gc-catalog-gen",
    about = "Derive the Kit catalog from rustdoc JSON; extra crates resolve foreign definitions"
)]
struct Args {
    #[arg(long, value_name = "out.json")]
    out: PathBuf,
    #[arg(required = true, value_name = "rustdoc.json")]
    inputs: Vec<PathBuf>,
}

fn main() -> std::process::ExitCode {
    let args = Args::parse();
    match gc_catalog::generate(&args.inputs, &args.out) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::from(error.code.exit_code() as u8)
        }
    }
}
