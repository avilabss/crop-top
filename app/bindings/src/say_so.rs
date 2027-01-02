//! `say-so-files <system> <folder>` puts Say So's own code for a system, like `SaySoApple.swift` for "apple", into a folder
//! `say-so` in there. It comes from where Cargo has the library, so it always belongs to the same revision.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let (Some(system), Some(folder)) = (env::args().nth(1), env::args().nth(2)) else {
        return Err("say-so-files <system> <folder>".into());
    };
    let workspace = cargo_metadata::MetadataCommand::new().exec()?;
    let library = workspace.packages.iter().find(|package| package.name == "say-so");
    let library = library.ok_or("The workspace doesn't use say-so")?;
    let files = fs::read_dir(library.manifest_path.with_file_name(system))?;
    let copies = Path::new(&folder).join("say-so");
    // Another revision may have other files, and the app's build takes all that are there
    if copies.exists() {
        fs::remove_dir_all(&copies)?;
    }
    fs::create_dir_all(&copies)?;
    for file in files {
        let file = file?;
        fs::copy(file.path(), copies.join(file.file_name()))?;
    }
    Ok(())
}
