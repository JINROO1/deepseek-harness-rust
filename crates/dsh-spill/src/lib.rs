use std::path::PathBuf;
use uuid::Uuid;

pub fn spill_to_disk(dir: &std::path::Path, content: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.spill.txt", Uuid::new_v4()));
    std::fs::write(&path, content)?;
    Ok(path)
}
