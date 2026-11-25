use axum::extract::{Path, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Mutex;
use tokio::sync::oneshot;

use crate::auth::Cuenta;
use crate::db::{ahora, cfg, cfg_i64, cfg_set};
use crate::util::{fallo, recortar, sha_hex, token_nuevo, R};
use crate::App;

const VIGENCIA_SEG: i64 = 24 * 3600;
const EJECUTABLE: &str = "Guardian.exe";

#[derive(Default)]
pub struct Red {
    activa: Mutex<Option<(SocketAddr, oneshot::Sender<()>)>>,
}

impl Red {
    pub fn direccion(&self) -> Option<SocketAddr> {
        self.activa.lock().unwrap().as_ref().map(|(d, _)| *d)
    }
}

pub fn rutas() -> Router<App> {
    Router::new()
        .route("/instalar/{codigo}", get(pagina_instalar))
        .route(&format!("/instalar/{{codigo}}/{EJECUTABLE}"), get(descargar))
}

/// La direccion con la que este equipo sale a la red. No envia nada: solo pregunta al sistema que interfaz usaria.
pub fn ip_local() -> Option<IpAddr> {
    let sonda = UdpSocket::bind("0.0.0.0:0").ok()?;
    sonda.connect("192.0.2.1:9").ok()?;
    sonda.local_addr().ok().map(|d| d.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

fn puerto() -> u16 {
    guardian_comun::env_o("GUARDIAN_SERVER_ADDR", "127.0.0.1:8787")
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787)
}

pub async fn activar(app: &App) -> anyhow::Result<SocketAddr> {
    if let Some(d) = app.red.direccion() {
        return Ok(d);
    }
    let ip = ip_local().ok_or_else(|| anyhow::anyhow!("este equipo no está conectado a una red local"))?;
    activar_en(app, SocketAddr::new(ip, puerto())).await
}

pub async fn activar_en(app: &App, donde: SocketAddr) -> anyhow::Result<SocketAddr> {
    let escucha = tokio::net::TcpListener::bind(donde).await?;
    let direccion = escucha.local_addr()?;
    let (apagar, senal) = oneshot::channel();
    // Hacia la red solo sale lo que necesita otro equipo; el panel sigue siendo local.
    let rutas = crate::rutas_red(app.clone());
    tokio::spawn(async move {
        let servicio = axum::serve(escucha, rutas).with_graceful_shutdown(async {
            senal.await.ok();
        });
        if let Err(e) = servicio.await {
            eprintln!("[servidor] red local: {e}");
        }
    });
    *app.red.activa.lock().unwrap() = Some((direccion, apagar));
    println!("[servidor] acepta equipos de la red local en http://{direccion}");
    Ok(direccion)
}

pub fn desactivar(app: &App) {
    if let Some((_, apagar)) = app.red.activa.lock().unwrap().take() {
        apagar.send(()).ok();
    }
}

/// Puerta local para un tunel: lo que publique el dominio llega aqui, nunca al panel.
pub async fn servir_tunel(app: App) -> anyhow::Result<()> {
    let dir = guardian_comun::env_o("GUARDIAN_EQUIPOS_ADDR", "127.0.0.1:8790");
    let escucha = tokio::net::TcpListener::bind(&dir).await?;
    println!("[servidor] puerta para equipos remotos en http://{dir} (destino del túnel)");
    axum::serve(escucha, crate::rutas_red(app)).await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct RedReq {
    activar: bool,
}

pub async fn red_cambiar(State(app): State<App>, _c: Cuenta, Json(q): Json<RedReq>) -> R<Json<Value>> {
    if q.activar {
        activar(&app)
            .await
            .map_err(|e| fallo(StatusCode::CONFLICT, &format!("No se pudo abrir la red local: {e}")))?;
    } else {
        desactivar(&app);
    }
    cfg_set(&app.db.lock().unwrap(), "red_local", if q.activar { "1" } else { "0" })?;
    Ok(Json(json!({ "direccion": app.red.direccion().map(|d| d.to_string()) })))
}

/// Por internet solo se acepta HTTPS; HTTP queda para direcciones de la propia red.
pub fn direccion_publica_valida(v: &str) -> bool {
    let sin_barra = v.trim_end_matches('/');
    let host_valido = |h: &str| !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    if let Some(h) = sin_barra.strip_prefix("https://") {
        return host_valido(h) && h.contains('.');
    }
    match sin_barra.strip_prefix("http://") {
        Some(h) => h.parse::<SocketAddr>().is_ok() || h.parse::<IpAddr>().is_ok(),
        None => v.is_empty(),
    }
}

pub fn direccion_publica(c: &Connection) -> Option<String> {
    Some(cfg(c, "direccion_publica").trim_end_matches('/').to_string()).filter(|d| !d.is_empty())
}

pub fn limpiar_vencidos(c: &Connection) -> rusqlite::Result<()> {
    c.execute("DELETE FROM enlaces_cuenta WHERE expira <= ?1", params![ahora()])?;
    Ok(())
}

pub fn enlace_activo(c: &Connection) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        "SELECT expira, usos, base FROM enlaces_cuenta WHERE expira > ?1",
        params![ahora()],
        |r| Ok(json!({ "vence": r.get::<_, i64>(0)?, "usos": r.get::<_, i64>(1)?, "base": r.get::<_, String>(2)? })),
    )
    .optional()
}

pub async fn enlace_nuevo(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let Some(base) = direccion_publica(&c).or_else(|| app.red.direccion().map(|d| format!("http://{d}"))) else {
        return Err(fallo(StatusCode::CONFLICT, "Configura una dirección pública o acepta equipos de la red local antes de crear el enlace"));
    };
    let codigo = token_nuevo();
    let vence = ahora() + VIGENCIA_SEG;
    // Un solo enlace vigente por cuenta: crear otro anula el anterior.
    c.execute("DELETE FROM enlaces_cuenta", [])?;
    c.execute(
        "INSERT INTO enlaces_cuenta (codigo_hash, base, expira) VALUES (?1, ?2, ?3)",
        params![sha_hex(&codigo), base, vence],
    )?;
    Ok(Json(json!({ "url": format!("{base}/instalar/{codigo}"), "vence": vence })))
}

pub async fn enlace_anular(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    app.db.lock().unwrap().execute("DELETE FROM enlaces_cuenta", [])?;
    Ok(Json(json!({ "ok": true })))
}

/// Devuelve la direccion por la que el equipo nuevo debe hablar con este servidor.
fn base_del_enlace(c: &Connection, codigo: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT base FROM enlaces_cuenta WHERE codigo_hash = ?1 AND expira > ?2",
        params![sha_hex(codigo), ahora()],
        |r| r.get(0),
    )
    .optional()
}

const ESTILO: &str = "body{margin:0;background:#fff;color:#111827;font:19px/1.55 'Segoe UI',system-ui,sans-serif}\
header{max-width:680px;margin:5vh auto 14px;padding:0 20px;color:#0f766e;font-weight:700;font-size:15px}\
main{max-width:680px;margin:0 auto 6vh;padding:0 16px}.tarjeta{background:#f3f4f6;border-radius:16px;padding:30px}\
h1{font-size:28px;line-height:1.25;margin:0 0 12px}h2{font-size:19px;margin:22px 0 8px}p{max-width:62ch;margin:0 0 14px}\
ol,ul{padding-left:24px;margin:0 0 14px}li{margin-bottom:8px}\
a.boton{display:inline-block;margin:6px 0 18px;padding:12px 20px;border-radius:10px;background:#0f766e;color:#fff;font-weight:600;text-decoration:none}\
a.boton:focus-visible{outline:2px solid #0f766e;outline-offset:2px}";

fn pagina(titulo: &str, cuerpo: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><title>{titulo} · Guardian</title><style>{ESTILO}</style></head>\
         <body><header>Guardian Family AI</header><main><div class=\"tarjeta\"><h1>{titulo}</h1>{cuerpo}</div></main></body></html>"
    ))
}

fn enlace_caducado() -> Response {
    let cuerpo = "<p>Venció o el responsable lo anuló. Pídele uno nuevo.</p>";
    (StatusCode::GONE, pagina("Este enlace ya no sirve", cuerpo)).into_response()
}

async fn pagina_instalar(State(app): State<App>, Path(codigo): Path<String>) -> R<Response> {
    if base_del_enlace(&app.db.lock().unwrap(), &codigo)?.is_none() {
        return Ok(enlace_caducado());
    }
    // Quien recibe el enlace debe saber, antes de instalar, a que cuenta se une y que vera esa cuenta.
    let cuerpo = format!(
        "<p>Este enlace instala la protección de Guardian y vincula este equipo con la cuenta familiar de quien te lo envió.</p>\
         <h2>Antes de instalar</h2>\
         <ul><li>El responsable de esa cuenta verá este equipo en su panel y podrá aplicarle reglas de navegación.</li>\
         <li>El equipo empieza en la modalidad para adultos: los avisos son privados y solo llegan al responsable si tú decides compartirlos. La modalidad para menores la activa el responsable.</li>\
         <li>Guardian analiza las páginas del navegador que él abre. No registra teclas, capturas ni lo que escribes en formularios.</li>\
         <li>Instálalo solo si conoces a quien te envió el enlace.</li></ul>\
         <a class=\"boton\" href=\"/instalar/{codigo}/{EJECUTABLE}\">Descargar Guardian</a>\
         <ol><li>Abre el archivo descargado.</li>\
         <li>Windows avisará de que no reconoce el programa, porque no está firmado. Pulsa <strong>Más información</strong> y luego <strong>Ejecutar de todas formas</strong>.</li>\
         <li>Se abrirá el navegador protegido. A partir de ahí, usa ese navegador en este equipo.</li>\
         <li>Para volver a abrirlo otro día, ejecuta de nuevo el mismo archivo.</li></ol>"
    );
    Ok(pagina("Instalar Guardian en este equipo", &cuerpo).into_response())
}

async fn descargar(State(app): State<App>, Path(codigo): Path<String>) -> R<Response> {
    let Some(base) = base_del_enlace(&app.db.lock().unwrap(), &codigo)? else {
        return Ok(enlace_caducado());
    };
    let propio = std::env::current_exe()?;
    // El servidor suelto no trae el proxy: solo la aplicacion completa sirve como instalador.
    if !propio.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EJECUTABLE)) {
        return Err(fallo(StatusCode::CONFLICT, "La descarga solo está disponible cuando el servidor se inicia con Guardian.exe"));
    }
    let mut binario = tokio::fs::read(propio).await?;
    binario.extend(guardian_comun::sufijo_enlace(&base, &codigo));
    let cabeceras = [
        (CONTENT_TYPE, "application/octet-stream".to_string()),
        (CONTENT_DISPOSITION, format!("attachment; filename=\"{EJECUTABLE}\"")),
    ];
    Ok((cabeceras, binario).into_response())
}

fn nombre_libre(c: &Connection, pedido: &str) -> rusqlite::Result<String> {
    let limpio: String = pedido.chars().filter(|ch| !ch.is_control()).collect();
    let base = match recortar(limpio.trim(), 50) {
        vacio if vacio.is_empty() => "Equipo nuevo".to_string(),
        nombre => nombre,
    };
    let existe = |n: &str| c.query_row("SELECT 1 FROM dispositivos WHERE nombre = ?1", params![n], |_| Ok(())).optional().map(|r| r.is_some());
    let mut nombre = base.clone();
    let mut n = 2;
    while existe(&nombre)? {
        nombre = format!("{base} ({n})");
        n += 1;
    }
    Ok(nombre)
}

#[derive(Deserialize)]
pub struct VincularReq {
    codigo: String,
    #[serde(default)]
    nombre: String,
}

/// Cada equipo que abre el instalador cambia el codigo de la cuenta por una credencial propia.
pub async fn vincular(State(app): State<App>, Json(q): Json<VincularReq>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    if base_del_enlace(&c, &q.codigo)?.is_none() {
        return Err(fallo(StatusCode::GONE, "El enlace venció o fue anulado. Pide uno nuevo al responsable."));
    }
    // El plan es el tope: un enlace compartido de mas no puede sumar equipos sin limite.
    let usados: i64 = c.query_row("SELECT COUNT(*) FROM dispositivos WHERE estado = 'activo'", [], |r| r.get(0))?;
    if usados >= cfg_i64(&c, "licencia_cupos", 3) {
        return Err(fallo(StatusCode::CONFLICT, "La cuenta no tiene cupos libres. Pide al responsable que amplíe el plan o revoque un equipo."));
    }
    let nombre = nombre_libre(&c, &q.nombre)?;
    let credencial = token_nuevo();
    c.execute(
        "INSERT INTO dispositivos (nombre, token_hash, creado) VALUES (?1, ?2, ?3)",
        params![nombre, sha_hex(&credencial), ahora()],
    )?;
    c.execute("UPDATE enlaces_cuenta SET usos = usos + 1 WHERE codigo_hash = ?1", params![sha_hex(&q.codigo)])?;
    Ok(Json(json!({ "credencial": credencial, "nombre": nombre })))
}

#[cfg(test)]
mod tests {
    use super::direccion_publica_valida as valida;

    #[test]
    fn la_direccion_publica_exige_https_fuera_de_la_red_propia() {
        assert!(valida(""));
        assert!(valida("https://guardian.ejemplo.com"));
        assert!(valida("https://guardian.ejemplo.com/"));
        assert!(valida("http://192.168.1.20:8790"));
        assert!(!valida("http://guardian.ejemplo.com"));
        assert!(!valida("https://guardian.ejemplo.com/ruta"));
        assert!(!valida("https://sin-punto"));
        assert!(!valida("ftp://guardian.ejemplo.com"));
        assert!(!valida("guardian.ejemplo.com"));
    }
}
