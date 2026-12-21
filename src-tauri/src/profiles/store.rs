//! Persistencia JSON de perfiles y ajustes en `%APPDATA%\Sticky\` (Sección 8).
//!
//! - Archivos: `profiles.json` y `settings.json`.
//! - Escritura atómica vía archivo temporal `.tmp` + `rename`.
//! - Garantiza siempre al menos un perfil y exactamente uno marcado como `is_default: true`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{info, warn};

use crate::profiles::schema::{AppSettings, OutputMode, Profile};

const PROFILES_FILE: &str = "profiles.json";
const SETTINGS_FILE: &str = "settings.json";
const PROFILES_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("No se encontró el perfil '{0}'")]
    NotFound(String),
    #[error("No se puede eliminar el último perfil restante")]
    CannotDeleteLastProfile,
    #[error("Error de E/S persistiendo configuración: {0}")]
    Io(#[from] std::io::Error),
    #[error("Error serializando JSON: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProfilesFile {
    #[serde(default = "default_schema_version")]
    version: u32,
    profiles: Vec<Profile>,
}

fn default_schema_version() -> u32 {
    PROFILES_SCHEMA_VERSION
}

static RESOLVED_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Verifica si un directorio se puede crear y permite escritura real.
pub fn is_dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".sticky_write_probe");
    if fs::write(&probe, b"ok").is_err() {
        return false;
    }
    let _ = fs::remove_file(&probe);
    true
}

/// Directorio de configuración estándar `%APPDATA%\Sticky\`, con fallback
/// automático a `<dir_del_exe>\sticky-data` (o `.\.sticky-data`) si
/// Windows / un entorno restringido deniega escritura (`os error 5`).
pub fn config_dir() -> PathBuf {
    RESOLVED_CONFIG_DIR
        .get_or_init(|| {
            let primary = if let Some(base) = directories::BaseDirs::new() {
                Some(base.config_dir().join("Sticky"))
            } else {
                std::env::var("APPDATA")
                    .ok()
                    .map(|appdata| PathBuf::from(appdata).join("Sticky"))
            };

            if let Some(dir) = primary {
                if is_dir_writable(&dir) {
                    return dir;
                }
                warn!(
                    "Sin permiso de escritura en {}; usando directorio local alternativo",
                    dir.display()
                );
            }

            if let Ok(exe) = std::env::current_exe() {
                if let Some(parent) = exe.parent() {
                    let portable = parent.join("sticky-data");
                    if is_dir_writable(&portable) {
                        info!("Usando directorio de datos portable: {}", portable.display());
                        return portable;
                    }
                }
            }

            if let Ok(cwd) = std::env::current_dir() {
                let local = cwd.join(".sticky-data");
                if is_dir_writable(&local) {
                    info!("Usando directorio de datos local: {}", local.display());
                    return local;
                }
            }

            std::env::temp_dir().join("Sticky")
        })
        .clone()
}

/// Normaliza el nombre de un ejecutable a basename en minúsculas (ej. `"C:\...\R5Apex.EXE"` -> `"r5apex.exe"`).
pub fn normalize_exe_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let basename = trimmed.rsplit(['\\', '/']).next()?.trim();
    if basename.is_empty() {
        return None;
    }
    Some(basename.to_ascii_lowercase())
}

/// Perfiles incluidos por defecto en una instalación limpia.
pub fn default_profiles() -> Vec<Profile> {
    let default = Profile::default();

    let mut fps = Profile::default();
    fps.id = "fps-precision".to_string();
    fps.name = "FPS Precisión".to_string();
    fps.is_default = false;
    fps.output_mode = OutputMode::Xbox360;
    fps.right_stick.response_gamma = 1.6;
    fps.l2.min_threshold = 0.05;
    fps.l2.max_threshold = 0.35;
    fps.r2.min_threshold = 0.05;
    fps.r2.max_threshold = 0.35;
    fps.led_rgb = [244, 63, 94];

    let mut ds4 = Profile::default();
    ds4.id = "playstation-ds4".to_string();
    ds4.name = "PlayStation (DS4)".to_string();
    ds4.is_default = false;
    ds4.output_mode = OutputMode::DualShock4;
    ds4.led_rgb = [99, 102, 241];

    vec![default, fps, ds4]
}

fn ensure_default_invariant(profiles: &mut Vec<Profile>) {
    if profiles.is_empty() {
        *profiles = default_profiles();
        return;
    }
    let mut found_default = false;
    for p in profiles.iter_mut() {
        if p.is_default {
            if !found_default {
                found_default = true;
            } else {
                p.is_default = false;
            }
        }
    }
    if !found_default {
        profiles[0].is_default = true;
    }
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(value)?;
    fs::write(&tmp_path, data)?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        // En Windows, si el destino ya existe en ciertos casos se reintenta eliminando primero.
        let _ = fs::remove_file(path);
        fs::rename(&tmp_path, path).map_err(|_| err)?;
    }
    Ok(())
}

fn backup_corrupt_file(path: &Path) {
    let bak = path.with_extension("json.bak");
    if let Err(e) = fs::copy(path, &bak) {
        warn!("No se pudo respaldar archivo corrupto {}: {e}", path.display());
    }
}

/// Almacén en memoria + persistencia JSON atómica de perfiles y ajustes.
pub struct ProfileStore {
    dir: PathBuf,
    profiles: Vec<Profile>,
    settings: AppSettings,
}

impl ProfileStore {
    pub fn load_default() -> Self {
        Self::load_from_dir(config_dir())
    }

    pub fn load_from_dir(dir: PathBuf) -> Self {
        if let Err(e) = fs::create_dir_all(&dir) {
            warn!("No se pudo crear directorio de configuración {}: {e}", dir.display());
        }

        let profiles_path = dir.join(PROFILES_FILE);
        let mut profiles = if profiles_path.exists() {
            match fs::read_to_string(&profiles_path)
                .ok()
                .and_then(|s| serde_json::from_str::<ProfilesFile>(&s).ok())
            {
                Some(file) if !file.profiles.is_empty() => file.profiles,
                _ => {
                    warn!(
                        "profiles.json corrupto o vacío en {}; restaurando defaults",
                        profiles_path.display()
                    );
                    backup_corrupt_file(&profiles_path);
                    default_profiles()
                }
            }
        } else {
            default_profiles()
        };
        ensure_default_invariant(&mut profiles);

        let settings_path = dir.join(SETTINGS_FILE);
        let settings = if settings_path.exists() {
            match fs::read_to_string(&settings_path)
                .ok()
                .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            {
                Some(s) => s,
                None => {
                    warn!(
                        "settings.json corrupto en {}; restaurando defaults",
                        settings_path.display()
                    );
                    backup_corrupt_file(&settings_path);
                    AppSettings::default()
                }
            }
        } else {
            AppSettings::default()
        };

        let store = Self {
            dir,
            profiles,
            settings,
        };
        if !profiles_path.exists() {
            let _ = store.save_profiles();
        }
        if !settings_path.exists() {
            let _ = store.save_settings();
        }
        store
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    pub fn default_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.is_default)
            .unwrap_or(&self.profiles[0])
    }

    pub fn find_by_id(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// Busca el primer perfil vinculado al `.exe` (case-insensitive, basename normalizado).
    pub fn find_by_exe(&self, exe_name: &str) -> Option<&Profile> {
        let needle = normalize_exe_name(exe_name)?;
        self.profiles.iter().find(|p| {
            p.linked_exes
                .iter()
                .any(|entry| normalize_exe_name(entry).as_deref() == Some(needle.as_str()))
        })
    }

    fn save_profiles(&self) -> Result<(), StoreError> {
        let file = ProfilesFile {
            version: PROFILES_SCHEMA_VERSION,
            profiles: self.profiles.clone(),
        };
        atomic_write_json(&self.dir.join(PROFILES_FILE), &file)
    }

    fn save_settings(&self) -> Result<(), StoreError> {
        atomic_write_json(&self.dir.join(SETTINGS_FILE), &self.settings)
    }

    fn generate_unique_id(&self, base: &str) -> String {
        let mut slug = String::new();
        for ch in base.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
            } else if ch == ' ' || ch == '-' || ch == '_' {
                if !slug.ends_with('-') && !slug.is_empty() {
                    slug.push('-');
                }
            }
        }
        let slug = slug.trim_matches('-');
        let stem = if slug.is_empty() { "profile" } else { slug };

        if !self.profiles.iter().any(|p| p.id == stem) {
            return stem.to_string();
        }
        let mut n = 2usize;
        loop {
            let candidate = format!("{stem}-{n}");
            if !self.profiles.iter().any(|p| p.id == candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    /// Inserta o actualiza un perfil y persiste `profiles.json`.
    pub fn upsert_profile(&mut self, mut profile: Profile) -> Result<Profile, StoreError> {
        if profile.id.trim().is_empty() {
            profile.id = self.generate_unique_id(&profile.name);
        }
        // Normalizar linked_exes para mantener consistencia case-insensitive.
        profile.linked_exes = profile
            .linked_exes
            .into_iter()
            .filter_map(|e| normalize_exe_name(&e))
            .collect();

        if profile.is_default {
            for p in &mut self.profiles {
                p.is_default = false;
            }
        }

        if let Some(existing) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile.clone();
        } else {
            self.profiles.push(profile.clone());
        }

        ensure_default_invariant(&mut self.profiles);
        self.save_profiles()?;
        Ok(self.find_by_id(&profile.id).cloned().unwrap_or(profile))
    }

    /// Duplica un perfil existente con un nuevo nombre y un ID único.
    pub fn duplicate_profile(&mut self, id: &str, new_name: &str) -> Result<Profile, StoreError> {
        let mut copy = self
            .find_by_id(id)
            .cloned()
            .ok_or_else(|| StoreError::NotFound(id.to_string()))?;
        let trimmed = new_name.trim();
        let final_name = if trimmed.is_empty() {
            format!("{} (Copia)", copy.name)
        } else {
            trimmed.to_string()
        };
        copy.id = self.generate_unique_id(&final_name);
        copy.name = final_name;
        copy.is_default = false;
        self.profiles.push(copy.clone());
        self.save_profiles()?;
        Ok(copy)
    }

    /// Elimina un perfil. Rechaza borrar el último; promueve otro a default si era default.
    pub fn delete_profile(&mut self, id: &str) -> Result<(), StoreError> {
        if self.profiles.len() <= 1 {
            return Err(StoreError::CannotDeleteLastProfile);
        }
        let pos = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| StoreError::NotFound(id.to_string()))?;
        self.profiles.remove(pos);
        ensure_default_invariant(&mut self.profiles);

        if self.settings.active_profile_id.as_deref() == Some(id) {
            self.settings.active_profile_id = Some(self.default_profile().id.clone());
            let _ = self.save_settings();
        }

        self.save_profiles()
    }

    /// Marca un perfil existente como el perfil por defecto (`is_default = true`).
    pub fn set_default_profile(&mut self, id: &str) -> Result<Profile, StoreError> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Err(StoreError::NotFound(id.to_string()));
        }
        for p in &mut self.profiles {
            p.is_default = p.id == id;
        }
        self.save_profiles()?;
        Ok(self.find_by_id(id).cloned().unwrap())
    }

    /// Actualiza y persiste `settings.json`.
    pub fn update_settings(&mut self, settings: AppSettings) -> Result<AppSettings, StoreError> {
        self.settings = settings;
        self.save_settings()?;
        Ok(self.settings.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::schema::ThemeMode;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn make_temp_dir(label: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("sticky_store_tests")
            .join(format!("{label}_{}_{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn creates_default_files_and_persists_roundtrip() {
        let dir = make_temp_dir("defaults");
        {
            let store = ProfileStore::load_from_dir(dir.clone());
            assert_eq!(store.profiles().len(), 3);
            assert!(dir.join(PROFILES_FILE).exists());
            assert!(dir.join(SETTINGS_FILE).exists());
            assert_eq!(store.default_profile().id, "default");
            assert_eq!(
                store.profiles().iter().filter(|p| p.is_default).count(),
                1
            );
        }

        // Recargar y comprobar que mantiene los datos.
        let reloaded = ProfileStore::load_from_dir(dir.clone());
        assert_eq!(reloaded.profiles().len(), 3);
        assert_eq!(reloaded.settings().language, "es");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn crud_upsert_duplicate_delete_and_default_promotion() {
        let dir = make_temp_dir("crud");
        let mut store = ProfileStore::load_from_dir(dir.clone());

        // Upsert nuevo perfil vinculado a Apex.
        let mut apex = Profile::default();
        apex.id = String::new();
        apex.name = "Apex Legends".to_string();
        apex.is_default = false;
        apex.linked_exes = vec![r"C:\Games\Apex\R5Apex.EXE".to_string()];
        let saved = store.upsert_profile(apex).unwrap();
        assert_eq!(saved.id, "apex-legends");
        assert_eq!(saved.linked_exes, vec!["r5apex.exe".to_string()]);

        // Búsqueda case-insensitive por basename o ruta completa.
        assert_eq!(store.find_by_exe("r5apex.exe").unwrap().id, "apex-legends");
        assert_eq!(
            store.find_by_exe(r"D:\Steam\R5APEX.EXE").unwrap().id,
            "apex-legends"
        );
        assert!(store.find_by_exe("notepad.exe").is_none());

        // Duplicar perfil.
        let dup = store.duplicate_profile("apex-legends", "Apex Legends").unwrap();
        assert_ne!(dup.id, "apex-legends");
        assert!(!dup.is_default);

        // Cambiar default y borrar el default actual -> promueve otro.
        store.set_default_profile("fps-precision").unwrap();
        assert_eq!(store.default_profile().id, "fps-precision");
        store.delete_profile("fps-precision").unwrap();
        assert_eq!(
            store.profiles().iter().filter(|p| p.is_default).count(),
            1
        );

        // Guardar settings.
        let mut s = store.settings().clone();
        s.theme = ThemeMode::Light;
        s.auto_switch_enabled = false;
        store.update_settings(s).unwrap();

        // Verificar persistencia tras recargar.
        let reloaded = ProfileStore::load_from_dir(dir.clone());
        assert_eq!(reloaded.settings().theme, ThemeMode::Light);
        assert!(!reloaded.settings().auto_switch_enabled);
        assert!(reloaded.find_by_id("apex-legends").is_some());

        // Borrar hasta quedar 1 perfil y comprobar que rechaza borrar el último.
        let mut store = reloaded;
        while store.profiles().len() > 1 {
            let id = store.profiles()[0].id.clone();
            store.delete_profile(&id).unwrap();
        }
        let last_id = store.profiles()[0].id.clone();
        assert!(matches!(
            store.delete_profile(&last_id),
            Err(StoreError::CannotDeleteLastProfile)
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recovers_from_corrupt_json_and_creates_backup() {
        let dir = make_temp_dir("corrupt");
        fs::write(dir.join(PROFILES_FILE), "{not valid json").unwrap();
        fs::write(dir.join(SETTINGS_FILE), "<<<broken>>>").unwrap();

        let store = ProfileStore::load_from_dir(dir.clone());
        assert_eq!(store.profiles().len(), 3);
        assert_eq!(store.default_profile().id, "default");
        assert_eq!(store.settings(), &AppSettings::default());
        assert!(dir.join("profiles.json.bak").exists());
        assert!(dir.join("settings.json.bak").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_dir_writable_creates_and_cleans_probe_file() {
        let dir = make_temp_dir("writable_probe");
        assert!(is_dir_writable(&dir));
        assert!(!dir.join(".sticky_write_probe").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
