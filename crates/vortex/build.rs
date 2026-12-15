//! Gives the Windows program its icon, which Explorer, the taskbar and the
//! window all take from it, and the name and version Windows shows for it.

use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let icon = manifest.join("../../assets/windows/Vortex.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    let version = env::var("CARGO_PKG_VERSION")?;
    let numbers = format!("{},0", version.replace('.', ","));
    // Forward slashes, which a resource script's strings take as they are.
    let icon = icon.to_string_lossy().replace('\\', "/");
    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Vortex"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "Vortex"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "vortex.exe"
      VALUE "LegalCopyright", "MIT License"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = PathBuf::from(env::var("OUT_DIR")?).join("vortex.rc");
    fs::write(&path, script)?;
    embed_resource::compile(&path, embed_resource::NONE).manifest_required()?;
    Ok(())
}
