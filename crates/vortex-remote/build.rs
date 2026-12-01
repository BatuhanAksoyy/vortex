//! Lists the relay's files, which `web/` holds, so Vortex carries them and
//! can deploy them without a copy of the repository. Listing the folders
//! here means a new file cannot be left out.

use std::{
    env,
    error::Error,
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
};

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let web = manifest.join("../../web").canonicalize()?;
    let mut files = vec![web.join("wrangler.jsonc")];
    let mut stdout = std::io::stdout();
    for folder in ["src", "public"] {
        let folder = web.join(folder);
        writeln!(stdout, "cargo:rerun-if-changed={}", folder.display())?;
        collect(&folder, &mut files, &mut stdout)?;
    }
    files.sort();
    let mut list = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for file in &files {
        let name = file
            .strip_prefix(&web)?
            .to_string_lossy()
            .replace('\\', "/");
        writeln!(
            list,
            "    ({name:?}, include_bytes!({:?})),",
            file.display().to_string()
        )?;
        writeln!(stdout, "cargo:rerun-if-changed={}", file.display())?;
    }
    list.push_str("];\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR")?).join("relay_files.rs"),
        list,
    )?;
    Ok(())
}

fn collect(
    folder: &Path,
    files: &mut Vec<PathBuf>,
    stdout: &mut impl std::io::Write,
) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            writeln!(stdout, "cargo:rerun-if-changed={}", path.display())?;
            collect(&path, files, stdout)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}
