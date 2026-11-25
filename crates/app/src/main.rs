use anyhow::Context;
use guardian_comun::{env_o, Enlace};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ESPERA_ARRANQUE: Duration = Duration::from_secs(30);

async fn esperar_puerto(dir: &str) -> anyhow::Result<()> {
    let limite = tokio::time::Instant::now() + ESPERA_ARRANQUE;
    while tokio::net::TcpStream::connect(dir).await.is_err() {
        anyhow::ensure!(tokio::time::Instant::now() < limite, "{dir} no respondió a tiempo");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Ok(())
}

fn navegador() -> Option<PathBuf> {
    let programas = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"];
    let rutas = ["Microsoft\\Edge\\Application\\msedge.exe", "Google\\Chrome\\Application\\chrome.exe"];
    rutas
        .iter()
        .flat_map(|ruta| programas.iter().filter_map(move |p| std::env::var(p).ok().map(|base| Path::new(&base).join(ruta))))
        .find(|p| p.exists())
}

fn abrir_navegador(raiz: &Path, proxy: &str, panel: Option<&str>) -> anyhow::Result<()> {
    let navegador = navegador().ok_or_else(|| anyhow::anyhow!("no se encontró Edge ni Chrome"))?;
    let huella = std::fs::read_to_string(guardian_agent::carpeta_ca(raiz).join("spki.txt"))?;
    // Perfil fuera de la carpeta del programa: las rutas largas rompen el perfil de Chromium.
    let perfil = PathBuf::from(env_o("LOCALAPPDATA", ".")).join("GuardianFamilyAI").join("navegador");
    let mut orden = std::process::Command::new(navegador);
    orden
        .arg(format!("--user-data-dir={}", perfil.display()))
        .arg(format!("--proxy-server=http://{proxy}"))
        // La huella autoriza la CA local solo en este perfil: no se toca el almacen de certificados de Windows.
        .arg(format!("--ignore-certificate-errors-spki-list={}", huella.trim()))
        .args(["--no-first-run", "--no-default-browser-check"])
        .arg("http://guardian.test/");
    if let Some(panel) = panel {
        orden.arg(format!("http://{panel}/"));
    }
    orden.spawn()?;
    Ok(())
}

async fn vincular(raiz: &Path, enlace: &Enlace) -> anyhow::Result<()> {
    println!("Vinculando este equipo con {} ...", enlace.servidor);
    // Sin proxy del sistema: la llamada va directa al equipo del responsable en la red local.
    let cliente = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build()?;
    let resp = cliente
        .post(format!("{}/api/agent/vincular", enlace.servidor))
        .json(&serde_json::json!({ "codigo": enlace.codigo, "nombre": env_o("COMPUTERNAME", "") }))
        .send()
        .await
        .with_context(|| format!("no se pudo contactar con el equipo del responsable en {}", enlace.servidor))?;
    let aceptado = resp.status().is_success();
    let datos: serde_json::Value = resp.json().await.unwrap_or_default();
    anyhow::ensure!(aceptado, "{}", datos["error"].as_str().unwrap_or("el servidor rechazó el enlace"));
    let credencial = datos["credencial"].as_str().context("el servidor no devolvió una credencial")?;
    guardian_comun::guardar_env_equipo(raiz, enlace, credencial)?;
    println!("Equipo vinculado como \"{}\".\n", datos["nombre"].as_str().unwrap_or("equipo"));
    Ok(())
}

/// Cerrar la ventana mata a Guardian sin avisar; sin esto el tunel quedaria abierto apuntando a nada.
fn atar_a_guardian(hijo: &tokio::process::Child) {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    let Some(proceso) = hijo.raw_handle() else { return };
    // SAFETY: llamadas de Win32 con punteros a datos locales validos durante la llamada.
    unsafe {
        let trabajo = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if trabajo.is_null() {
            return;
        }
        let mut limites: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            trabajo,
            JobObjectExtendedLimitInformation,
            (&raw const limites).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        // El trabajo no se cierra a proposito: Windows lo cierra cuando Guardian termina, y con el, el tunel.
        AssignProcessToJobObject(trabajo, proceso.cast());
    }
}

/// Con GUARDIAN_TUNEL definido, Guardian mantiene abierto el tunel que publica la puerta de equipos en el dominio.
fn iniciar_tunel() -> Option<tokio::process::Child> {
    let nombre = env_o("GUARDIAN_TUNEL", "");
    if nombre.is_empty() {
        return None;
    }
    let destino = format!("http://{}", env_o("GUARDIAN_EQUIPOS_ADDR", "127.0.0.1:8790"));
    let orden = tokio::process::Command::new("cloudflared")
        .args(["tunnel", "--no-autoupdate", "run", "--url", &destino, &nombre])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn();
    match orden {
        Ok(hijo) => {
            atar_a_guardian(&hijo);
            println!("Túnel \"{nombre}\" iniciado hacia {destino}.");
            Some(hijo)
        }
        Err(e) => {
            println!("No se pudo iniciar el túnel \"{nombre}\" (¿está instalado cloudflared?): {e}");
            None
        }
    }
}

/// Devuelve la carpeta de datos y si este es el primer arranque del equipo principal.
async fn preparar() -> anyhow::Result<(PathBuf, bool)> {
    let Some(enlace) = guardian_comun::enlace_del_ejecutable() else {
        let raiz = guardian_comun::raiz();
        let primera_vez = guardian_comun::crear_env_si_falta(&raiz)?;
        return Ok((raiz, primera_vez));
    };
    let raiz = guardian_comun::raiz_equipo();
    if !guardian_comun::enlace_ya_canjeado(&raiz, &enlace) {
        match vincular(&raiz, &enlace).await {
            Err(e) if raiz.join(".env").exists() => {
                println!("No se pudo usar el enlace nuevo ({e:#}). Se mantiene la vinculación anterior.\n")
            }
            otro => otro?,
        }
    }
    Ok((raiz, false))
}

async fn ejecutar() -> anyhow::Result<()> {
    println!("Guardian Family AI\n");
    let (raiz, primera_vez) = preparar().await?;
    guardian_comun::cargar_env(&raiz);
    let solo_equipo = env_o("GUARDIAN_MODO", "") == "equipo";
    let sin_navegador = std::env::args().any(|a| a == "--sin-navegador");
    println!("Datos y configuración en: {}\n", raiz.display());

    let proxy = env_o("GUARDIAN_PROXY_ADDR", "127.0.0.1:8899");
    let r_agente = raiz.clone();
    let mut agente = tokio::spawn(async move { guardian_agent::ejecutar(&r_agente).await });

    if solo_equipo {
        tokio::select! {
            r = esperar_puerto(&proxy) => r?,
            r = &mut agente => return r?,
        }
        if !sin_navegador {
            match abrir_navegador(&raiz, &proxy, None) {
                Ok(()) => println!("\nSe abrió el navegador protegido."),
                Err(e) => println!("\nNo se pudo abrir el navegador protegido: {e}"),
            }
        }
        println!("Este equipo envía sus avisos a {}.", env_o("GUARDIAN_SERVER_URL", ""));
        println!("Para detener Guardian, cierra esta ventana o pulsa Ctrl+C.\n");
        return agente.await?;
    }

    let r_servidor = raiz.clone();
    let mut servidor = tokio::spawn(async move { guardian_server::ejecutar(&r_servidor).await });
    let panel = env_o("GUARDIAN_SERVER_ADDR", "127.0.0.1:8787");
    let listo = async {
        esperar_puerto(&panel).await?;
        esperar_puerto(&proxy).await
    };
    tokio::select! {
        r = listo => r?,
        r = &mut servidor => return r?,
        r = &mut agente => return r?,
    }

    if !sin_navegador {
        match abrir_navegador(&raiz, &proxy, Some(&panel)) {
            Ok(()) => println!("\nSe abrió el navegador protegido."),
            Err(e) => println!("\nNo se pudo abrir el navegador protegido: {e}"),
        }
    }
    let _tunel = iniciar_tunel();
    println!("Panel del responsable: http://{panel}/");
    if primera_vez {
        println!("Primer arranque: crea la cuenta del responsable en el panel y añade la clave de IA en \"IA y operación\".");
    }
    println!("Para detener Guardian, cierra esta ventana o pulsa Ctrl+C.\n");

    tokio::select! {
        r = servidor => r?,
        r = agente => r?,
    }
}

#[tokio::main]
async fn main() {
    if let Err(e) = ejecutar().await {
        eprintln!("\nGuardian se detuvo: {e:#}");
        // Abierto con doble clic, la ventana se cerraria antes de poder leer el motivo.
        eprintln!("Pulsa Intro para cerrar.");
        std::io::stdin().read_line(&mut String::new()).ok();
        std::process::exit(1);
    }
}
