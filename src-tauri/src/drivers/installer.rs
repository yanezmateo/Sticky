//! Descarga e instalación automática de drivers oficiales (ViGEmBus e HidHide).
//!
//! - Consulta la última release oficial de GitHub (con fallback fijo verificado).
//! - Valida el binario descargado (tamaño mínimo y cabecera PE `MZ`).
//! - Ejecuta los instaladores en un único prompt UAC elevado usando `/exenoui /qn /norestart`,
//!   con reintento interactivo si el modo silencioso devuelve un código inesperado.
//! - Nunca se llama desde el hot loop del Engine.

use std::fs::{self, File};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use super::detector::detect_drivers;
use super::hidhide::{encode_utf16le_base64, ps_single_quote};
use crate::profiles::store::{config_dir, is_dir_writable};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MIN_INSTALLER_BYTES: u64 = 100_000;

pub const VIGEMBUS_API_URL: &str = "https://api.github.com/repos/nefarius/ViGEmBus/releases/latest";
pub const VIGEMBUS_FALLBACK_URL: &str =
    "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe";
pub const HIDHIDE_API_URL: &str = "https://api.github.com/repos/nefarius/HidHide/releases/latest";
pub const HIDHIDE_FALLBACK_URL: &str =
    "https://github.com/nefarius/HidHide/releases/download/v1.5.230.0/HidHide_1.5.230_x64.exe";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverTarget {
    Vigembus,
    HidHide,
    All,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallProgress {
    pub target: String,
    pub stage: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallResult {
    pub installed_vigembus: bool,
    pub installed_hidhide: bool,
    pub reboot_recommended: bool,
    pub message: String,
}

/// Valida que una URL externa pertenezca únicamente a los repositorios oficiales permitidos.
pub fn is_allowed_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("https://github.com/nefarius/vigembus")
        || lower.starts_with("https://github.com/nefarius/hidhide")
}

/// Verifica que el archivo descargado exista, tenga tamaño razonable y comience con cabecera PE `MZ`.
pub fn is_valid_pe_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() < MIN_INSTALLER_BYTES {
        return false;
    }
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).is_ok() && magic == *b"MZ"
}

fn writable_download_dir() -> PathBuf {
    let primary = std::env::temp_dir().join("Sticky-Installers");
    if is_dir_writable(&primary) {
        return primary;
    }
    let fallback = config_dir().join("installers");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

struct DriverSpec {
    key: &'static str,
    display_name: &'static str,
    api_url: &'static str,
    fallback_url: &'static str,
    filename: &'static str,
}

const VIGEM_SPEC: DriverSpec = DriverSpec {
    key: "vigembus",
    display_name: "ViGEmBus",
    api_url: VIGEMBUS_API_URL,
    fallback_url: VIGEMBUS_FALLBACK_URL,
    filename: "ViGEmBus_Setup.exe",
};

const HIDHIDE_SPEC: DriverSpec = DriverSpec {
    key: "hidhide",
    display_name: "HidHide",
    api_url: HIDHIDE_API_URL,
    fallback_url: HIDHIDE_FALLBACK_URL,
    filename: "HidHide_Setup.exe",
};

fn download_installer(spec: &DriverSpec, dest: &Path) -> Result<(), String> {
    let _ = fs::remove_file(dest);
    let api_q = ps_single_quote(spec.api_url);
    let fb_q = ps_single_quote(spec.fallback_url);
    let dest_q = ps_single_quote(&dest.to_string_lossy());

    let script = format!(
        "$ErrorActionPreference = 'Stop'; \
         [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
         $ProgressPreference = 'SilentlyContinue'; \
         $url = $null; \
         try {{ \
           $rel = Invoke-RestMethod -Uri {api_q} -Headers @{{ 'User-Agent' = 'Sticky' }} -TimeoutSec 15; \
           $asset = $rel.assets | Where-Object {{ $_.name -like '*x64*.exe' }} | Select-Object -First 1; \
           if ($null -eq $asset) {{ $asset = $rel.assets | Where-Object {{ $_.name -like '*.exe' }} | Select-Object -First 1 }} \
           if ($null -ne $asset -and $asset.browser_download_url) {{ $url = $asset.browser_download_url }} \
         }} catch {{ }} \
         if ([string]::IsNullOrWhiteSpace($url)) {{ $url = {fb_q} }} \
         $dest = {dest_q}; \
         try {{ \
           Invoke-WebRequest -Uri $url -OutFile $dest -UseBasicParsing -Headers @{{ 'User-Agent' = 'Sticky' }} -TimeoutSec 120; \
         }} catch {{ \
           if ($url -ne {fb_q}) {{ \
             Invoke-WebRequest -Uri {fb_q} -OutFile $dest -UseBasicParsing -Headers @{{ 'User-Agent' = 'Sticky' }} -TimeoutSec 120; \
           }} else {{ \
             throw; \
           }} \
         }}"
    );
    let encoded = encode_utf16le_base64(&script);

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("No se pudo iniciar la descarga de {}: {e}", spec.display_name))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        // Fallback extra con curl.exe de Windows si PowerShell tuvo problemas de proxy/TLS.
        let curl_ok = Command::new("curl.exe")
            .args([
                "-fSL",
                "--retry",
                "2",
                "--connect-timeout",
                "15",
                "-o",
                &dest.to_string_lossy(),
                spec.fallback_url,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !curl_ok {
            return Err(format!(
                "Error descargando {}: {}",
                spec.display_name,
                if detail.is_empty() {
                    format!("código {:?}", out.status.code())
                } else {
                    detail
                }
            ));
        }
    }

    if !is_valid_pe_file(dest) {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "El archivo descargado para {} no es un instalador válido.",
            spec.display_name
        ));
    }

    Ok(())
}

/// Ejecuta todos los instaladores descargados en un único prompt UAC elevado.
/// Devuelve `Ok(reboot_recommended)`.
fn run_installers_elevated(paths: &[(String, PathBuf)]) -> Result<bool, String> {
    if paths.is_empty() {
        return Ok(false);
    }

    let mut inner = String::from(
        "$ErrorActionPreference = 'Continue'; $reboot = $false; $failed = @(); ",
    );
    for (name, path) in paths {
        let name_q = ps_single_quote(name);
        let path_q = ps_single_quote(&path.to_string_lossy());
        inner.push_str(&format!(
            "$exe = {path_q}; \
             $p = Start-Process -FilePath $exe -ArgumentList '/exenoui','/qn','/norestart' -Wait -PassThru; \
             $code = if ($null -eq $p) {{ 1 }} else {{ $p.ExitCode }}; \
             if ($code -eq 3010) {{ $reboot = $true }} \
             elseif ($code -ne 0) {{ \
               $p2 = Start-Process -FilePath $exe -Wait -PassThru; \
               $code2 = if ($null -eq $p2) {{ 1 }} else {{ $p2.ExitCode }}; \
               if ($code2 -eq 3010) {{ $reboot = $true }} \
               elseif ($code2 -ne 0) {{ $failed += ({name_q} + ' (código ' + $code2 + ')') }} \
             }}; "
        ));
    }
    inner.push_str(
        "if ($failed.Count -gt 0) { exit 2 }; \
         if ($reboot) { exit 3010 }; \
         exit 0",
    );

    let encoded_inner = encode_utf16le_base64(&inner);
    let launcher = format!(
        "try {{ \
           $p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand','{encoded_inner}'; \
           if ($null -eq $p) {{ exit 1223 }}; \
           exit $p.ExitCode \
         }} catch {{ \
           exit 1223 \
         }}"
    );
    let encoded_launcher = encode_utf16le_base64(&launcher);

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded_launcher])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("No se pudo lanzar el instalador elevado: {e}"))?;

    match out.status.code() {
        Some(0) => Ok(false),
        Some(3010) => Ok(true),
        Some(1223) => Err(
            "Instalación cancelada: no se concedieron permisos de Administrador (UAC).".to_string(),
        ),
        Some(code) => Err(format!(
            "El instalador devolvió un error (código {code}). Puedes reintentar o usar la web oficial."
        )),
        None => Err("El instalador fue interrumpido antes de finalizar.".to_string()),
    }
}

/// Descarga e instala automáticamente los drivers solicitados que aún falten.
pub fn install_drivers_blocking(
    target: DriverTarget,
    on_progress: impl Fn(DriverInstallProgress),
) -> Result<DriverInstallResult, String> {
    let before = detect_drivers();
    let need_vigem = matches!(target, DriverTarget::Vigembus | DriverTarget::All)
        && (!before.vigembus_installed || !before.vigembus_running);
    let need_hidhide = matches!(target, DriverTarget::HidHide | DriverTarget::All)
        && !before.hidhide_installed;

    let mut specs: Vec<&DriverSpec> = Vec::new();
    if need_vigem {
        specs.push(&VIGEM_SPEC);
    }
    if need_hidhide {
        specs.push(&HIDHIDE_SPEC);
    }

    if specs.is_empty() {
        return Ok(DriverInstallResult {
            installed_vigembus: false,
            installed_hidhide: false,
            reboot_recommended: false,
            message: "Los componentes seleccionados ya están instalados.".to_string(),
        });
    }

    let dl_dir = writable_download_dir();
    let mut downloaded: Vec<(String, PathBuf)> = Vec::new();

    for spec in &specs {
        on_progress(DriverInstallProgress {
            target: spec.key.to_string(),
            stage: "resolving".to_string(),
            message: format!("Buscando la última versión oficial de {}...", spec.display_name),
        });
        let dest = dl_dir.join(spec.filename);
        on_progress(DriverInstallProgress {
            target: spec.key.to_string(),
            stage: "downloading".to_string(),
            message: format!("Descargando {} desde GitHub oficial...", spec.display_name),
        });
        if let Err(err) = download_installer(spec, &dest) {
            for (_, p) in &downloaded {
                let _ = fs::remove_file(p);
            }
            return Err(err);
        }
        downloaded.push((spec.display_name.to_string(), dest));
    }

    let names = downloaded
        .iter()
        .map(|(n, _)| n.as_str())
        .collect::<Vec<_>>()
        .join(" + ");
    on_progress(DriverInstallProgress {
        target: "all".to_string(),
        stage: "installing".to_string(),
        message: format!("Instalando {names}... Acepta el aviso de Administrador (UAC)."),
    });

    let install_res = run_installers_elevated(&downloaded);
    for (_, p) in &downloaded {
        let _ = fs::remove_file(p);
    }
    let mut reboot_recommended = install_res?;

    on_progress(DriverInstallProgress {
        target: "all".to_string(),
        stage: "verifying".to_string(),
        message: "Verificando instalación de los drivers...".to_string(),
    });

    let after = detect_drivers();
    let installed_vigembus = need_vigem && after.vigembus_installed;
    let installed_hidhide = need_hidhide && after.hidhide_installed;

    if installed_hidhide {
        reboot_recommended = true;
    }

    if (need_vigem && !after.vigembus_installed) || (need_hidhide && !after.hidhide_installed) {
        let mut missing = Vec::new();
        if need_vigem && !after.vigembus_installed {
            missing.push("ViGEmBus");
        }
        if need_hidhide && !after.hidhide_installed {
            missing.push("HidHide");
        }
        let msg = format!(
            "No se pudo verificar la instalación de: {}. Reinicia Windows o reintenta.",
            missing.join(", ")
        );
        warn!("{msg}");
        return Err(msg);
    }

    let mut installed_names = Vec::new();
    if installed_vigembus {
        installed_names.push("ViGEmBus");
    }
    if installed_hidhide {
        installed_names.push("HidHide");
    }
    let summary = if installed_names.is_empty() {
        "Instalación finalizada.".to_string()
    } else if reboot_recommended {
        format!(
            "{} instalado correctamente. Se recomienda reiniciar Windows para activar el driver.",
            installed_names.join(" e ")
        )
    } else {
        format!("{} instalado correctamente.", installed_names.join(" e "))
    };
    info!("{summary}");

    on_progress(DriverInstallProgress {
        target: "all".to_string(),
        stage: "done".to_string(),
        message: summary.clone(),
    });

    Ok(DriverInstallResult {
        installed_vigembus,
        installed_hidhide,
        reboot_recommended,
        message: summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn allowed_external_urls_restrict_to_official_repos() {
        assert!(is_allowed_external_url(
            "https://github.com/nefarius/ViGEmBus/releases"
        ));
        assert!(is_allowed_external_url(
            "https://github.com/nefarius/HidHide/releases/latest"
        ));
        assert!(is_allowed_external_url(
            "https://github.com/nefarius/hidhide/releases"
        ));
        assert!(!is_allowed_external_url("http://github.com/nefarius/HidHide/releases"));
        assert!(!is_allowed_external_url("https://evil.example.com/HidHide.exe"));
        assert!(!is_allowed_external_url("javascript:alert(1)"));
        assert!(!is_allowed_external_url("https://github.com/nefarius/HidHide & calc"));
        assert!(!is_allowed_external_url(""));
    }

    #[test]
    fn validates_pe_header_and_min_size() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("sticky_installer_tests");
        let _ = fs::create_dir_all(&dir);

        let small = dir.join("small.exe");
        fs::write(&small, b"MZhello").unwrap();
        assert!(!is_valid_pe_file(&small));

        let bad_magic = dir.join("bad.exe");
        {
            let mut f = File::create(&bad_magic).unwrap();
            let buf = vec![0x41u8; MIN_INSTALLER_BYTES as usize + 16];
            f.write_all(&buf).unwrap();
        }
        assert!(!is_valid_pe_file(&bad_magic));

        let valid = dir.join("valid.exe");
        {
            let mut f = File::create(&valid).unwrap();
            let mut buf = vec![0u8; MIN_INSTALLER_BYTES as usize + 16];
            buf[0] = b'M';
            buf[1] = b'Z';
            f.write_all(&buf).unwrap();
        }
        assert!(is_valid_pe_file(&valid));

        let _ = fs::remove_file(&small);
        let _ = fs::remove_file(&bad_magic);
        let _ = fs::remove_file(&valid);
        let _ = fs::remove_dir(&dir);
    }
}
