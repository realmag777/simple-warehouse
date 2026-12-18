//! Folder layout. Everything lives next to the executable, so the whole
//! program moves to another computer by copying the folder.
//!
//! ```text
//! almacen.exe
//! settings.json
//! options.json            optional: { "port": … } (wins over settings.json)
//! data\tienda.db          (data-demo\ with --demo)
//! fotos\                   product photos      (data-demo\fotos with --demo)
//! documentos\              PDFs by kind/year   (data-demo\documentos with --demo)
//! copias\                  local backups       (data-demo\copias with --demo)
//! backups\                 daily JSON copy of the database (data-demo\backups with --demo, unused)
//! logs\almacen.log
//! actualizar\              drop a new almacen.exe here to update
//! antes-de-actualizar\     previous exe + database per update
//! ```

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub base: PathBuf,
    pub settings: PathBuf,
    pub data: PathBuf,
    pub db: PathBuf,
    pub photos: PathBuf,
    pub docs: PathBuf,
    pub backups: PathBuf,
    /// Daily JSON copies (`jsondump`).
    pub json_backups: PathBuf,
    pub logs: PathBuf,
}

impl Paths {
    /// Resolve all paths from the location of the running executable,
    /// never from the current working directory.
    pub fn from_exe(demo: bool) -> anyhow::Result<Paths> {
        let exe = std::env::current_exe()?;
        let base = exe
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| anyhow::anyhow!("executable has no parent folder"))?;
        Ok(Paths::from_base(base, demo))
    }

    /// `demo` switches to `data-demo\`, which holds its own database, photos,
    /// documents and backups, so fictional products never mix with real ones.
    pub fn from_base(base: PathBuf, demo: bool) -> Paths {
        let (data, photos, docs, backups) = if demo {
            let data = base.join("data-demo");
            (data.clone(), data.join("fotos"), data.join("documentos"), data.join("copias"))
        } else {
            (base.join("data"), base.join("fotos"), base.join("documentos"), base.join("copias"))
        };
        let json_backups = if demo { data.join("backups") } else { base.join("backups") };
        Paths {
            json_backups,
            settings: base.join("settings.json"),
            db: data.join("tienda.db"),
            data,
            photos,
            docs,
            backups,
            logs: base.join("logs"),
            base,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for dir in [&self.data, &self.photos, &self.docs, &self.backups, &self.logs] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_data_lives_apart_from_real_data() {
        let real = Paths::from_base(PathBuf::from("C:\\Almacen"), false);
        let demo = Paths::from_base(PathBuf::from("C:\\Almacen"), true);
        assert_eq!(real.db, PathBuf::from("C:\\Almacen\\data\\tienda.db"));
        assert_eq!(demo.db, PathBuf::from("C:\\Almacen\\data-demo\\tienda.db"));
        assert_eq!(real.photos, PathBuf::from("C:\\Almacen\\fotos"));
        assert!(demo.photos.starts_with(&demo.data));
        assert!(demo.docs.starts_with(&demo.data));
        assert!(demo.backups.starts_with(&demo.data));
        assert_eq!(real.json_backups, PathBuf::from("C:\\Almacen\\backups"));
        assert!(demo.json_backups.starts_with(&demo.data));
        // Settings and logs are shared.
        assert_eq!(real.settings, demo.settings);
        assert_eq!(real.logs, demo.logs);
    }
}
