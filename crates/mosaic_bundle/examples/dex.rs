//! Compiles the Java part of the shell for Android. `tools/dex.sh` calls it with fixed versions of the tools.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("give a name for the file")?;
    let data = mosaic_bundle::classes_dex()?;
    std::fs::write(&path, &data)?;
    println!("{path}: {} bytes", data.len());
    Ok(())
}
