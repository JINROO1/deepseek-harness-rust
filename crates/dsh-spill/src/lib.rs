use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Vuelca a disco salidas grandes para no saturar la ventana de contexto del LLM.
pub struct SpillManager {
    dir: PathBuf,
    threshold_bytes: usize,
}

impl SpillManager {
    pub fn new(dir: impl Into<PathBuf>, threshold_bytes: usize) -> Self {
        Self {
            dir: dir.into(),
            threshold_bytes,
        }
    }

    /// Si `content` supera el umbral, lo guarda en un fichero y devuelve `(true, ruta_o_contenido)`.
    pub fn maybe_spill(&self, content: &str) -> std::io::Result<(bool, String)> {
        if content.len() <= self.threshold_bytes {
            return Ok((false, content.to_string()));
        }
        std::fs::create_dir_all(&self.dir)?;
        let file = self.dir.join(format!("spill-{}.txt", Uuid::new_v4()));
        std::fs::write(&file, content)?;
        Ok((true, file.to_string_lossy().into_owned()))
    }

    pub fn read_slice(&self, path: &Path, offset: usize, limit: usize) -> std::io::Result<String> {
        let full = std::fs::read_to_string(path)?;
        Ok(full.chars().skip(offset).take(limit).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spill_threshold() {
        let dir = std::env::temp_dir().join("dsh_spill_test");
        let mgr = SpillManager::new(&dir, 10);
        let (spilled, _) = mgr.maybe_spill("corto").unwrap();
        assert!(!spilled);
        let (spilled2, path) = mgr.maybe_spill("texto suficientemente largo").unwrap();
        assert!(spilled2);
        let slice = mgr.read_slice(Path::new(&path), 0, 5).unwrap();
        assert_eq!(slice, "texto");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
