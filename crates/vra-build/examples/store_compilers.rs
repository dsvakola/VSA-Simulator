//! Puts the compilers into the Microsoft Store package that msix.bat is making.
//! Run it with the folder of the archives and the folder of the package:
//! `cargo run --release -p vra-build --example store_compilers -- <archives> <package>`

use std::path::Path;
use std::process::ExitCode;
use vra_build::store::{lay_out, PACKS};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [archives, package] = args.as_slice() else {
        eprintln!("Give the folder of the archives and the folder of the package.");
        return ExitCode::FAILURE;
    };
    match lay_out(Path::new(archives), Path::new(package)) {
        Ok(()) => {
            println!("{} compilers are in the package.", PACKS.len());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("The compilers could not be put into the package: {e}");
            ExitCode::FAILURE
        }
    }
}
