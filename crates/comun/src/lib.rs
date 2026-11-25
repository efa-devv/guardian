use rand::RngCore;
use std::path::{Path, PathBuf};

const ENV_EJEMPLO: &str = include_str!("../../../.env.example");

pub fn raiz() -> PathBuf {
    if let Ok(r) = std::env::var("GUARDIAN_HOME") {
        return PathBuf::from(r);
    }
    // En desarrollo los datos viven junto al codigo; el ejecutable distribuido usa su propia carpeta.
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn env_o(clave: &str, defecto: &str) -> String {
    std::env::var(clave).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| defecto.to_string())
}

pub fn cargar_env(raiz: &Path) {
    dotenvy::from_path(raiz.join(".env")).ok();
}

pub fn secreto(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Devuelve true cuando acaba de crear el archivo (primer arranque).
pub fn crear_env_si_falta(raiz: &Path) -> std::io::Result<bool> {
    let ruta = raiz.join(".env");
    if ruta.exists() {
        return Ok(false);
    }
    // Sin contrasena sembrada: el panel pide crear la cuenta del responsable en el primer acceso.
    let texto = ENV_EJEMPLO
        .replace("GUARDIAN_ADMIN_PASSWORD=CAMBIAR", "GUARDIAN_ADMIN_PASSWORD=")
        .replace("GUARDIAN_DEVICE_TOKEN=CAMBIAR", &format!("GUARDIAN_DEVICE_TOKEN={}", secreto(24)));
    std::fs::create_dir_all(raiz)?;
    std::fs::write(ruta, texto)?;
    Ok(true)
}

const MARCA_ENLACE: &str = "#GUARDIAN-ENLACE ";
const COLA_MAX: u64 = 600;

/// Datos que el servidor añade al final del ejecutable que descarga otro equipo.
pub struct Enlace {
    pub servidor: String,
    pub codigo: String,
}

pub fn sufijo_enlace(servidor: &str, codigo: &str) -> Vec<u8> {
    format!("\n{MARCA_ENLACE}{servidor} {codigo}\n").into_bytes()
}

pub fn leer_enlace(cola: &[u8]) -> Option<Enlace> {
    let texto = String::from_utf8_lossy(cola);
    let datos = &texto[texto.rfind(MARCA_ENLACE)? + MARCA_ENLACE.len()..];
    let mut partes = datos.lines().next()?.split_whitespace();
    let (servidor, codigo) = (partes.next()?, partes.next()?);
    let valido = (servidor.starts_with("http://") || servidor.starts_with("https://")) && codigo.len() >= 32 && codigo.chars().all(|c| c.is_ascii_hexdigit());
    valido.then(|| Enlace { servidor: servidor.to_string(), codigo: codigo.to_string() })
}

pub fn enlace_del_ejecutable() -> Option<Enlace> {
    use std::io::{Read, Seek, SeekFrom};
    let mut archivo = std::fs::File::open(std::env::current_exe().ok()?).ok()?;
    let largo = archivo.metadata().ok()?.len();
    archivo.seek(SeekFrom::Start(largo.saturating_sub(COLA_MAX))).ok()?;
    let mut cola = Vec::new();
    archivo.read_to_end(&mut cola).ok()?;
    leer_enlace(&cola)
}

/// Un equipo instalado por enlace guarda sus datos fuera de la carpeta de descargas.
pub fn raiz_equipo() -> PathBuf {
    match std::env::var("GUARDIAN_HOME") {
        Ok(r) => PathBuf::from(r),
        Err(_) => PathBuf::from(env_o("LOCALAPPDATA", ".")).join("GuardianFamilyAI").join("equipo"),
    }
}

fn huella(codigo: &str) -> &str {
    &codigo[..codigo.len().min(16)]
}

pub fn guardar_env_equipo(raiz: &Path, enlace: &Enlace, credencial: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(raiz)?;
    std::fs::write(
        raiz.join(".env"),
        format!(
            "GUARDIAN_MODO=equipo\nGUARDIAN_SERVER_URL={}\nGUARDIAN_DEVICE_TOKEN={credencial}\nGUARDIAN_MITM=1\nGUARDIAN_ENLACE={}\n",
            enlace.servidor,
            huella(&enlace.codigo)
        ),
    )
}

/// Reabrir el mismo ejecutable no debe intentar canjear otra vez un enlace de un solo uso.
pub fn enlace_ya_canjeado(raiz: &Path, enlace: &Enlace) -> bool {
    std::fs::read_to_string(raiz.join(".env"))
        .is_ok_and(|t| t.lines().any(|l| l.strip_prefix("GUARDIAN_ENLACE=") == Some(huella(&enlace.codigo))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_el_enlace_al_final_del_ejecutable() {
        let codigo = "ab".repeat(32);
        let mut binario = vec![0u8, 159, 146, 150, 10];
        binario.extend(sufijo_enlace("http://192.168.1.20:8787", &codigo));
        let e = leer_enlace(&binario).unwrap();
        assert_eq!(e.servidor, "http://192.168.1.20:8787");
        assert_eq!(e.codigo, codigo);
        let por_dominio = leer_enlace(&sufijo_enlace("https://guardian.ejemplo.com", &codigo)).unwrap();
        assert_eq!(por_dominio.servidor, "https://guardian.ejemplo.com");
    }

    #[test]
    fn un_ejecutable_sin_enlace_o_con_datos_raros_no_se_vincula() {
        assert!(leer_enlace(b"MZ\x90\x00 binario normal").is_none());
        assert!(leer_enlace(b"\n#GUARDIAN-ENLACE ftp://otro abc\n").is_none());
        assert!(leer_enlace(b"\n#GUARDIAN-ENLACE http://ok codigo-no-hex-pero-largo-0123456789012345\n").is_none());
    }
}
