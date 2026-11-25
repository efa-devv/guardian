use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ai::{self, Clasificacion, Fallo, MAX_TEXTO};
use crate::auth::Disp;
use crate::db::{ahora, cfg, cfg_i64, consulta};
use crate::util::{fallo, normalizar_dominio, recortar, sha_hex, R};
use crate::App;

const VENTANA_AGRUPAR_SEG: i64 = 600;
const HUECO_MAX_SEG: i64 = 20;

pub fn rutas() -> Router<App> {
    Router::new()
        .route("/vincular", post(crate::instalacion::vincular))
        .route("/sync", post(sync))
        .route("/evaluar", post(evaluar))
        .route("/dominio_bloqueado", post(dominio_bloqueado))
        .route("/alerta/{id}", get(alerta))
        .route("/solicitud", post(solicitud))
        .route("/compartir", post(compartir))
        .route("/favoritos", post(favorito_nuevo))
        .route("/favoritos/{id}", delete(favorito_borrar))
}

#[derive(Deserialize)]
struct SyncReq {
    idle_seg: Option<i64>,
    #[serde(default)]
    bloqueada: bool,
    mitm: bool,
    #[serde(default)]
    aplicadas: Vec<i64>,
}

async fn sync(State(app): State<App>, disp: Disp, Json(q): Json<SyncReq>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let t = ahora();
    c.execute(
        "UPDATE dispositivos SET ultimo_contacto = ?1, mitm = ?2, medicion = ?3 WHERE id = ?4",
        params![t, q.mitm, q.idle_seg.is_some(), disp.id],
    )?;
    for id in &q.aplicadas {
        c.execute(
            "UPDATE ordenes SET estado = 'aplicada', aplicado = ?1
             WHERE id = ?2 AND dispositivo_id = ?3 AND estado = 'pendiente'",
            params![t, id, disp.id],
        )?;
    }
    if let Some(idle) = q.idle_seg {
        registrar_actividad(&c, disp.id, t, idle.max(0), q.bloqueada)?;
    }

    let reglas = consulta(&c, "SELECT dominio, accion FROM reglas_dominio", &[])?;
    let ordenes = consulta(
        &c,
        "SELECT id, tipo, detalle, creado FROM ordenes WHERE dispositivo_id = ?1 AND estado = 'pendiente' ORDER BY id",
        &[&disp.id],
    )?;
    let favoritos = consulta(&c, "SELECT id, titulo, url FROM favoritos WHERE dispositivo_id = ?1", &[&disp.id])?;
    let no_inspeccionar: Vec<String> = cfg(&c, "no_inspeccionar")
        .split(',')
        .filter_map(normalizar_dominio)
        .collect();
    Ok(Json(json!({
        "perfil": disp.perfil,
        "reglas": reglas,
        "ordenes": ordenes,
        "favoritos": favoritos,
        "no_inspeccionar": no_inspeccionar,
    })))
}

pub fn registrar_actividad(c: &Connection, disp: i64, t: i64, idle: i64, bloqueada: bool) -> rusqlite::Result<()> {
    let umbral = cfg_i64(c, "umbral_inactividad_seg", 120).max(5);
    let estado = if bloqueada || idle >= umbral { "inactivo" } else { "activo" };
    let ultimo: Option<(i64, i64, String)> = c
        .query_row(
            "SELECT id, inicio, estado FROM intervalos
             WHERE dispositivo_id = ?1 AND origen = 'medido' AND fin >= ?2 ORDER BY fin DESC LIMIT 1",
            params![disp, t - HUECO_MAX_SEG],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let nuevo = |inicio: i64| {
        c.execute(
            "INSERT INTO intervalos (dispositivo_id, inicio, fin, estado) VALUES (?1, ?2, ?3, ?4)",
            params![disp, inicio, t, estado],
        )
    };
    match ultimo {
        Some((id, _, anterior)) if anterior == estado => {
            c.execute("UPDATE intervalos SET fin = ?1 WHERE id = ?2", params![t, id])?;
        }
        Some((id, inicio, _)) if estado == "inactivo" => {
            // La inactividad empezo cuando ceso la entrada, no cuando se cruzo el umbral.
            // Un bloqueo de sesion corta la actividad en el acto, sin esperar el umbral.
            let corte = if idle >= umbral { (t - idle).max(inicio) } else { t };
            c.execute("UPDATE intervalos SET fin = ?1 WHERE id = ?2", params![corte, id])?;
            nuevo(corte)?;
        }
        Some((id, _, _)) => {
            c.execute("UPDATE intervalos SET fin = ?1 WHERE id = ?2", params![t, id])?;
            nuevo(t)?;
        }
        None => {
            nuevo(t)?;
        }
    }
    Ok(())
}

fn partes_url(url: &str) -> (String, String, bool) {
    let https = url.starts_with("https://");
    let sin_esquema = url.split_once("://").map(|x| x.1).unwrap_or(url);
    let (host, resto) = sin_esquema.split_once('/').unwrap_or((sin_esquema, ""));
    let dominio = normalizar_dominio(host).unwrap_or_else(|| recortar(host, 100));
    // Sin query string: puede llevar datos personales.
    let ruta = format!("/{}", resto.split(['?', '#']).next().unwrap_or(""));
    (dominio, recortar(&ruta, 200), https)
}

pub fn decidir(c: &Connection, perfil: &str, categoria: &str) -> String {
    match (perfil, categoria) {
        ("kids", "apuestas") | ("kids", "sexual_explicito") => {
            let a = cfg(c, &format!("accion_{categoria}"));
            if ["bloquear", "advertir", "permitir"].contains(&a.as_str()) { a } else { "bloquear".into() }
        }
        (_, "posible_engano") => "advertir".into(),
        _ => "permitir".into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn registrar_alerta(
    c: &Connection,
    disp: &Disp,
    dominio: &str,
    ruta: &str,
    https: bool,
    cl: &Clasificacion,
    accion: &str,
    proveedor: &str,
    modelo: &str,
) -> rusqlite::Result<i64> {
    let existente: Option<i64> = c
        .query_row(
            "SELECT id FROM alertas WHERE dispositivo_id = ?1 AND dominio = ?2 AND categoria = ?3
             AND accion = ?4 AND ts > ?5 ORDER BY id DESC LIMIT 1",
            params![disp.id, dominio, cl.categoria, accion, ahora() - VENTANA_AGRUPAR_SEG],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existente {
        c.execute(
            "UPDATE alertas SET repeticiones = repeticiones + 1, ts = ?1 WHERE id = ?2",
            params![ahora(), id],
        )?;
        return Ok(id);
    }
    c.execute(
        "INSERT INTO alertas (dispositivo_id, perfil, ts, dominio, ruta, https, categoria, senales,
                              explicacion, accion, suficiente, proveedor, modelo)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            disp.id,
            disp.perfil,
            ahora(),
            dominio,
            ruta,
            https,
            cl.categoria,
            serde_json::to_string(&cl.senales).unwrap_or_else(|_| "[]".into()),
            cl.explicacion,
            accion,
            cl.informacion_suficiente,
            proveedor,
            modelo
        ],
    )?;
    Ok(c.last_insert_rowid())
}

#[derive(Deserialize)]
struct EvalReq {
    url: String,
    #[serde(default)]
    titulo: String,
    texto: String,
}

async fn evaluar(State(app): State<App>, disp: Disp, Json(q): Json<EvalReq>) -> R<Json<Value>> {
    let (dominio, ruta, https) = partes_url(&q.url);
    if let Some(respuesta) = en_lista_publica(&app, &disp, &q.url, &dominio, &ruta, https)? {
        return Ok(respuesta);
    }
    if q.texto.trim().is_empty() {
        return Ok(Json(json!({ "evaluado": false, "accion": "permitir", "motivo": "sin_contenido" })));
    }
    let truncado = q.texto.chars().count() > MAX_TEXTO;
    let texto = recortar(&q.texto, MAX_TEXTO);

    let (proveedor, cacheado, llamadas_hoy) = {
        let c = app.db.lock().unwrap();
        let elegido = cfg(&c, "proveedor_ia");
        let proveedor = if ai::PROVEEDORES.contains(&elegido.as_str()) { elegido } else { app.ia.defecto.clone() };
        let clave = clave_cache(&disp.perfil, &proveedor, &app.ia.modelo(&proveedor), &dominio, &q.titulo, &texto);
        let cacheado: Option<String> = c
            .query_row("SELECT resultado FROM cache_eval WHERE clave = ?1", params![clave], |r| r.get(0))
            .optional()?;
        let llamadas: i64 = c.query_row(
            "SELECT COUNT(*) FROM uso_ia WHERE ts > ?1 AND proposito = 'clasificacion' AND resultado != 'sin_clave'",
            params![ahora() - 86_400],
            |r| r.get(0),
        )?;
        (proveedor, cacheado, llamadas)
    };
    let modelo = app.ia.modelo(&proveedor);
    let limite: i64 = std::env::var("GUARDIAN_AI_MAX_CALLS_PER_DAY").ok().and_then(|v| v.parse().ok()).unwrap_or(300);

    let desde_cache = cacheado.is_some();
    let resultado: Result<Clasificacion, Fallo> = match cacheado.and_then(|j| serde_json::from_str(&j).ok()) {
        Some(cl) => Ok(cl),
        None if llamadas_hoy >= limite => Err(Fallo::Http("límite diario de consultas alcanzado".into(), false)),
        None => {
            let mensaje = ai::mensaje_clasificador(&disp.perfil, &dominio, &q.titulo, &texto, truncado);
            let esquema = ai::esquema_clasificacion();
            let salida = app
                .ia
                .completar(&proveedor, ai::SISTEMA_CLASIFICADOR, &mensaje, Some(&esquema), 4000)
                .await;
            let (r, uso) = match salida {
                Ok(s) => {
                    let r = ai::validar_clasificacion(&s.texto);
                    let etiqueta = r.as_ref().map(|_| "ok").unwrap_or_else(|e| e.etiqueta());
                    (r, (s.modelo, s.tokens_in, s.tokens_out, s.latencia_ms, etiqueta))
                }
                Err(e) => {
                    let etiqueta = e.etiqueta();
                    (Err(e), (modelo.clone(), 0, 0, 0, etiqueta))
                }
            };
            let c = app.db.lock().unwrap();
            c.execute(
                "INSERT INTO uso_ia (ts, proveedor, modelo, proposito, tokens_in, tokens_out, latencia_ms, resultado)
                 VALUES (?1, ?2, ?3, 'clasificacion', ?4, ?5, ?6, ?7)",
                params![ahora(), proveedor, uso.0, uso.1, uso.2, uso.3, uso.4],
            )?;
            if let Ok(cl) = &r {
                c.execute(
                    "INSERT OR REPLACE INTO cache_eval (clave, resultado, creado) VALUES (?1, ?2, ?3)",
                    params![
                        clave_cache(&disp.perfil, &proveedor, &modelo, &dominio, &q.titulo, &texto),
                        serde_json::to_string(cl)?,
                        ahora()
                    ],
                )?;
            }
            r
        }
    };

    let c = app.db.lock().unwrap();
    match resultado {
        Ok(cl) => {
            let accion = decidir(&c, &disp.perfil, &cl.categoria);
            let alerta_id = if accion == "permitir" {
                None
            } else {
                Some(registrar_alerta(&c, &disp, &dominio, &ruta, https, &cl, &accion, &proveedor, &modelo)?)
            };
            Ok(Json(json!({
                "evaluado": true,
                "accion": accion,
                "categoria": cl.categoria,
                "explicacion": cl.explicacion,
                "senales": cl.senales,
                "suficiente": cl.informacion_suficiente,
                "alerta_id": alerta_id,
                "cache": desde_cache,
            })))
        }
        Err(f) => {
            eprintln!("[servidor] no evaluado ({dominio}): {}", f.detalle());
            let cl = Clasificacion {
                categoria: "no_evaluado".into(),
                senales: vec![],
                explicacion: recortar(&f.detalle(), 200),
                informacion_suficiente: false,
            };
            registrar_alerta(&c, &disp, &dominio, &ruta, https, &cl, "no_evaluado", &proveedor, &modelo)?;
            Ok(Json(json!({ "evaluado": false, "accion": "permitir", "motivo": f.etiqueta() })))
        }
    }
}

fn en_lista_publica(app: &App, disp: &Disp, url: &str, dominio: &str, ruta: &str, https: bool) -> R<Option<Json<Value>>> {
    let c = app.db.lock().unwrap();
    if cfg(&c, "lista_phishing") == "0" || !crate::reputacion::coincide(&c, url)? {
        return Ok(None);
    }
    let explicacion = if disp.perfil == "kids" {
        "Esta página está en una lista pública de páginas que engañan a la gente. Es mejor cerrarla y avisar a un adulto de confianza."
    } else {
        "Esta dirección figura en una lista pública de páginas de phishing. No escriba datos ni pague; entre al sitio oficial escribiendo usted mismo su dirección."
    };
    let cl = Clasificacion {
        categoria: "posible_engano".into(),
        senales: vec![format!("Dirección reportada como phishing en la lista pública {}", crate::reputacion::FUENTE)],
        explicacion: explicacion.into(),
        informacion_suficiente: true,
    };
    let accion = decidir(&c, &disp.perfil, &cl.categoria);
    let alerta_id = registrar_alerta(&c, disp, dominio, ruta, https, &cl, &accion, "lista", crate::reputacion::FUENTE)?;
    Ok(Some(Json(json!({
        "evaluado": true,
        "accion": accion,
        "categoria": cl.categoria,
        "explicacion": cl.explicacion,
        "senales": cl.senales,
        "suficiente": true,
        "alerta_id": alerta_id,
        "cache": false,
    }))))
}

pub fn clave_cache(perfil: &str, proveedor: &str, modelo: &str, dominio: &str, titulo: &str, texto: &str) -> String {
    // Las instrucciones forman parte de la clave: si cambian, lo ya evaluado deja de valer.
    // El veredicto depende del dominio y del titulo: dos paginas con el mismo texto en sitios distintos no comparten resultado.
    let huella = |s: &str| sha_hex(s);
    sha_hex(&format!(
        "{}|{perfil}|{proveedor}|{modelo}|{}|{}|{}",
        huella(ai::SISTEMA_CLASIFICADOR),
        huella(dominio),
        huella(titulo),
        huella(texto)
    ))
}

#[derive(Deserialize)]
struct DominioReq {
    url: String,
}

async fn dominio_bloqueado(State(app): State<App>, disp: Disp, Json(q): Json<DominioReq>) -> R<Json<Value>> {
    let (dominio, ruta, https) = partes_url(&q.url);
    let cl = Clasificacion {
        categoria: "regla_dominio".into(),
        senales: vec![],
        explicacion: "Dominio restringido por una regla del responsable".into(),
        informacion_suficiente: true,
    };
    let c = app.db.lock().unwrap();
    let id = registrar_alerta(&c, &disp, &dominio, &ruta, https, &cl, "bloquear", "", "")?;
    Ok(Json(json!({ "alerta_id": id })))
}

async fn alerta(State(app): State<App>, disp: Disp, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let filas = consulta(
        &c,
        "SELECT a.id, a.dominio, a.ruta, a.https, a.categoria, a.explicacion, a.senales, a.accion, a.compartida,
                (SELECT estado FROM solicitudes s WHERE s.alerta_id = a.id ORDER BY s.id DESC LIMIT 1) AS solicitud
         FROM alertas a WHERE a.id = ?1 AND a.dispositivo_id = ?2",
        &[&id, &disp.id],
    )?;
    filas.into_iter().next().map(Json).ok_or_else(|| fallo(StatusCode::NOT_FOUND, "Alerta no encontrada"))
}

#[derive(Deserialize)]
struct SolicitudReq {
    alerta_id: i64,
    motivo: String,
}

async fn solicitud(State(app): State<App>, disp: Disp, Json(q): Json<SolicitudReq>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let dominio: String = c
        .query_row(
            "SELECT dominio FROM alertas WHERE id = ?1 AND dispositivo_id = ?2",
            params![q.alerta_id, disp.id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| fallo(StatusCode::NOT_FOUND, "Alerta no encontrada"))?;
    let pendiente: Option<i64> = c
        .query_row(
            "SELECT id FROM solicitudes WHERE dispositivo_id = ?1 AND dominio = ?2 AND estado = 'pendiente'",
            params![disp.id, dominio],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = pendiente {
        return Ok(Json(json!({ "id": id, "estado": "pendiente", "repetida": true })));
    }
    c.execute(
        "INSERT INTO solicitudes (alerta_id, dispositivo_id, dominio, motivo, creado) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![q.alerta_id, disp.id, dominio, recortar(q.motivo.trim(), 300), ahora()],
    )?;
    Ok(Json(json!({ "id": c.last_insert_rowid(), "estado": "pendiente" })))
}

#[derive(Deserialize)]
struct CompartirReq {
    alerta_id: i64,
    compartir: bool,
}

async fn compartir(State(app): State<App>, disp: Disp, Json(q): Json<CompartirReq>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let n = c.execute(
        "UPDATE alertas SET compartida = ?1 WHERE id = ?2 AND dispositivo_id = ?3",
        params![q.compartir, q.alerta_id, disp.id],
    )?;
    if n == 0 {
        return Err(fallo(StatusCode::NOT_FOUND, "Alerta no encontrada"));
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct FavoritoReq {
    titulo: String,
    url: String,
}

async fn favorito_nuevo(State(app): State<App>, disp: Disp, Json(q): Json<FavoritoReq>) -> R<Json<Value>> {
    let url = q.url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 300 {
        return Err(fallo(StatusCode::BAD_REQUEST, "La dirección debe empezar por http:// o https://"));
    }
    let titulo = recortar(q.titulo.trim(), 60);
    if titulo.is_empty() {
        return Err(fallo(StatusCode::BAD_REQUEST, "Escribe un nombre para el acceso"));
    }
    let c = app.db.lock().unwrap();
    c.execute(
        "INSERT INTO favoritos (dispositivo_id, titulo, url) VALUES (?1, ?2, ?3)",
        params![disp.id, titulo, url],
    )?;
    Ok(Json(json!({ "id": c.last_insert_rowid() })))
}

async fn favorito_borrar(State(app): State<App>, disp: Disp, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    c.execute("DELETE FROM favoritos WHERE id = ?1 AND dispositivo_id = ?2", params![id, disp.id])?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::clave_cache;

    #[test]
    fn el_resultado_no_se_reutiliza_entre_dominios_ni_titulos() {
        let base = clave_cache("kids", "anthropic", "m", "a.test", "Inicio", "");
        assert_eq!(base, clave_cache("kids", "anthropic", "m", "a.test", "Inicio", ""));
        assert_ne!(base, clave_cache("kids", "anthropic", "m", "b.test", "Inicio", ""));
        assert_ne!(base, clave_cache("kids", "anthropic", "m", "a.test", "Otra marca", ""));
        assert_ne!(base, clave_cache("senior", "anthropic", "m", "a.test", "Inicio", ""));
        assert_ne!(clave_cache("kids", "p", "m", "a|b", "c", ""), clave_cache("kids", "p", "m", "a", "b|c", ""));
    }
}
