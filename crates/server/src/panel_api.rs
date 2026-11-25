use axum::extract::{Path, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{Datelike, Local, NaiveDate};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ai;
use crate::auth::{self, Cuenta};
use crate::bienestar;
use crate::evaluacion;
use crate::instalacion;
use crate::db::{ahora, cfg, cfg_i64, cfg_set, consulta, crear_orden, crear_orden_todos, guardar_regla};
use crate::util::{fallo, normalizar_dominio, recortar, R};
use crate::App;

const CONEXION_VIGENTE_SEG: i64 = 15;

pub fn rutas() -> Router<App> {
    Router::new()
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .route("/yo", get(auth::yo))
        .route("/inicio", get(auth::inicio))
        .route("/cuenta", post(auth::crear_cuenta))
        .route("/cuenta/clave", post(auth::cambiar_clave))
        .route("/proveedores/{nombre}", post(proveedor_guardar))
        .route("/solicitudes/{id}", delete(solicitud_borrar))
        .route("/evaluacion", get(evaluacion_ver).post(evaluacion_iniciar))
        .route("/evaluacion/{corrida}", get(evaluacion_detalle).delete(evaluacion_borrar))
        .route("/evaluacion/{corrida}/csv", get(evaluacion_csv))
        .route("/estado", get(estado))
        .route("/alertas", get(alertas).delete(alertas_borrar))
        .route("/alertas/{id}", delete(alerta_borrar))
        .route("/alertas/{id}/revision", post(alerta_revision))
        .route("/alertas/{id}/bloquear_dominio", post(alerta_bloquear_dominio))
        .route("/solicitudes", get(solicitudes))
        .route("/solicitudes/{id}/resolver", post(solicitud_resolver))
        .route("/reglas", get(reglas).post(regla_nueva))
        .route("/reglas/{id}", delete(regla_borrar))
        .route("/ordenes", get(ordenes))
        .route("/avisos", post(aviso))
        .route("/config", get(config).post(config_guardar))
        .route("/red", post(instalacion::red_cambiar))
        .route("/enlace", post(instalacion::enlace_nuevo).delete(instalacion::enlace_anular))
        .route("/dispositivos/{id}/revocar", post(dispositivo_revocar))
        .route("/dispositivos/{id}/perfil", post(dispositivo_perfil))
        .route("/dispositivos/{id}/kids", post(kids_solicitar))
        .route("/dispositivos/{id}/kids/revisar", post(kids_revisar))
        .route("/bienestar/{id}", get(bienestar_ver))
        .route("/bienestar/{id}/resumen", post(bienestar_resumen))
        .route("/bienestar/{id}/demo", post(demo_sembrar).delete(demo_borrar))
        .route("/uso_ia", get(uso_ia))
}

fn ok() -> R<Json<Value>> {
    Ok(Json(json!({ "ok": true })))
}

async fn estado(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let t = ahora();
    instalacion::limpiar_vencidos(&c)?;
    let mut dispositivos = consulta(
        &c,
        "SELECT id, nombre, perfil, estado, kids_estado, kids_alias, kids_nacimiento, ultimo_contacto, mitm, medicion
         FROM dispositivos ORDER BY id",
        &[],
    )?;
    for d in &mut dispositivos {
        let conexion = match d["ultimo_contacto"].as_i64() {
            None => "nunca",
            Some(u) if t - u <= CONEXION_VIGENTE_SEG => "conectado",
            Some(_) => "desconocido",
        };
        d["conexion"] = json!(conexion);
    }
    let cuenta = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0));
    let usados = cuenta("SELECT COUNT(*) FROM dispositivos WHERE estado = 'activo'")?;
    let precio = cfg_i64(&c, "precio_dispositivo_usd", 5);
    let elegido = cfg(&c, "proveedor_ia");
    let ultima_alerta = consulta(
        &c,
        &format!(
            "SELECT a.id, a.dominio, a.categoria, a.accion, a.repeticiones FROM alertas a
             WHERE {ALERTA_VISIBLE} AND a.accion != 'no_evaluado' ORDER BY a.ts DESC, a.id DESC LIMIT 1"
        ),
        &[],
    )?
    .into_iter()
    .next();
    Ok(Json(json!({
        "ahora": t,
        "ultima_alerta": ultima_alerta,
        "dispositivos": dispositivos,
        "proveedores": app.ia.proveedores(),
        "proveedor_activo": if ai::PROVEEDORES.contains(&elegido.as_str()) { elegido } else { app.ia.defecto.clone() },
        "pendientes": {
            "solicitudes": cuenta("SELECT COUNT(*) FROM solicitudes WHERE estado = 'pendiente'")?,
            "ordenes": cuenta("SELECT COUNT(*) FROM ordenes WHERE estado = 'pendiente'")?,
        },
        "licencia": {
            "cupos": cfg_i64(&c, "licencia_cupos", 3),
            "usados": usados,
            "precio_usd": precio,
            "total_mensual_usd": usados * precio,
        },
        "red": { "direccion": app.red.direccion().map(|d| d.to_string()), "publica": instalacion::direccion_publica(&c) },
        "enlace": instalacion::enlace_activo(&c)?,
    })))
}

// Las alertas de Senior son privadas: el contacto solo ve las que el adulto decidio compartir.
const ALERTA_VISIBLE: &str = "(a.perfil = 'kids' OR a.compartida = 1)";

async fn alertas(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let lista = consulta(
        &c,
        &format!(
            "SELECT a.*, d.nombre AS dispositivo,
                    (SELECT estado FROM solicitudes s WHERE s.alerta_id = a.id ORDER BY s.id DESC LIMIT 1) AS solicitud
             FROM alertas a JOIN dispositivos d ON d.id = a.dispositivo_id
             WHERE {ALERTA_VISIBLE} ORDER BY a.ts DESC LIMIT 200"
        ),
        &[],
    )?;
    let privadas: i64 = c.query_row(
        "SELECT COUNT(*) FROM alertas a WHERE a.perfil = 'senior' AND a.compartida = 0 AND a.accion != 'no_evaluado'",
        [],
        |r| r.get(0),
    )?;
    Ok(Json(json!({ "alertas": lista, "senior_no_compartidas": privadas })))
}

async fn alertas_borrar(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    c.execute(&format!("DELETE FROM alertas AS a WHERE {ALERTA_VISIBLE}"), [])?;
    ok()
}

async fn alerta_borrar(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    c.execute(&format!("DELETE FROM alertas AS a WHERE a.id = ?1 AND {ALERTA_VISIBLE}"), params![id])?;
    ok()
}

#[derive(Deserialize)]
struct RevisionReq {
    valor: String,
}

async fn alerta_revision(
    State(app): State<App>,
    _c: Cuenta,
    Path(id): Path<i64>,
    Json(q): Json<RevisionReq>,
) -> R<Json<Value>> {
    if !["", "correcta", "falsa_alarma"].contains(&q.valor.as_str()) {
        return Err(fallo(StatusCode::BAD_REQUEST, "Valor de revisión no válido"));
    }
    let c = app.db.lock().unwrap();
    c.execute(
        &format!("UPDATE alertas AS a SET revision = ?1 WHERE a.id = ?2 AND {ALERTA_VISIBLE}"),
        params![q.valor, id],
    )?;
    ok()
}

async fn alerta_bloquear_dominio(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let dominio: String = c
        .query_row(
            &format!("SELECT a.dominio FROM alertas a WHERE a.id = ?1 AND {ALERTA_VISIBLE}"),
            params![id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| fallo(StatusCode::NOT_FOUND, "Alerta no encontrada"))?;
    guardar_regla(&c, &dominio, "bloquear", "responsable")?;
    ok()
}

async fn solicitudes(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    Ok(Json(json!(consulta(
        &c,
        "SELECT s.*, d.nombre AS dispositivo, a.categoria, a.explicacion
         FROM solicitudes s JOIN dispositivos d ON d.id = s.dispositivo_id
         LEFT JOIN alertas a ON a.id = s.alerta_id
         ORDER BY (s.estado = 'pendiente') DESC, s.creado DESC LIMIT 100",
        &[],
    )?)))
}

#[derive(Deserialize)]
struct ResolverReq {
    aprobar: bool,
}

async fn solicitud_resolver(
    State(app): State<App>,
    _c: Cuenta,
    Path(id): Path<i64>,
    Json(q): Json<ResolverReq>,
) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let dominio: String = c
        .query_row(
            "SELECT dominio FROM solicitudes WHERE id = ?1 AND estado = 'pendiente'",
            params![id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| fallo(StatusCode::NOT_FOUND, "La solicitud no existe o ya fue resuelta"))?;
    let estado = if q.aprobar { "aprobada" } else { "rechazada" };
    c.execute(
        "UPDATE solicitudes SET estado = ?1, resuelto = ?2 WHERE id = ?3",
        params![estado, ahora(), id],
    )?;
    if q.aprobar {
        guardar_regla(&c, &dominio, "permitir", "solicitud")?;
    }
    ok()
}

async fn reglas(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    Ok(Json(json!(consulta(&c, "SELECT * FROM reglas_dominio ORDER BY creado DESC", &[])?)))
}

#[derive(Deserialize)]
struct ReglaReq {
    dominio: String,
    accion: String,
}

async fn regla_nueva(State(app): State<App>, _c: Cuenta, Json(q): Json<ReglaReq>) -> R<Json<Value>> {
    let dominio = normalizar_dominio(&q.dominio)
        .ok_or_else(|| fallo(StatusCode::BAD_REQUEST, "Escribe un dominio válido, por ejemplo: ejemplo.com"))?;
    if !["bloquear", "permitir"].contains(&q.accion.as_str()) {
        return Err(fallo(StatusCode::BAD_REQUEST, "Acción no válida"));
    }
    let c = app.db.lock().unwrap();
    guardar_regla(&c, &dominio, &q.accion, "responsable")?;
    ok()
}

async fn regla_borrar(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let dominio: Option<String> = c
        .query_row("SELECT dominio FROM reglas_dominio WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?;
    if let Some(dominio) = dominio {
        c.execute("DELETE FROM reglas_dominio WHERE id = ?1", params![id])?;
        crear_orden_todos(&c, "quitar_regla", &dominio)?;
    }
    ok()
}

async fn ordenes(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    Ok(Json(json!(consulta(
        &c,
        "SELECT o.*, d.nombre AS dispositivo FROM ordenes o JOIN dispositivos d ON d.id = o.dispositivo_id
         ORDER BY o.id DESC LIMIT 30",
        &[],
    )?)))
}

#[derive(Deserialize)]
struct AvisoReq {
    dispositivo_id: i64,
    texto: String,
}

async fn aviso(State(app): State<App>, _c: Cuenta, Json(q): Json<AvisoReq>) -> R<Json<Value>> {
    let texto = recortar(q.texto.trim(), 200);
    if texto.is_empty() {
        return Err(fallo(StatusCode::BAD_REQUEST, "Escribe el texto del aviso"));
    }
    let c = app.db.lock().unwrap();
    crear_orden(&c, q.dispositivo_id, "aviso", &texto)?;
    ok()
}

const ACCIONES: [&str; 3] = ["bloquear", "advertir", "permitir"];

async fn config(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let mut m = Map::new();
    // Las claves de los proveedores nunca salen del servidor.
    for fila in consulta(&c, "SELECT clave, valor FROM config WHERE substr(clave, 1, 3) != 'ia_'", &[])? {
        m.insert(fila["clave"].as_str().unwrap_or("").to_string(), fila["valor"].clone());
    }
    Ok(Json(Value::Object(m)))
}

async fn config_guardar(State(app): State<App>, _c: Cuenta, Json(q): Json<Map<String, Value>>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    for (clave, valor) in q {
        let v = match &valor {
            Value::String(s) => s.trim().to_string(),
            otro => otro.to_string(),
        };
        let en_rango = |min: i64, max: i64| v.parse::<i64>().is_ok_and(|n| (min..=max).contains(&n));
        let valido = match clave.as_str() {
            "accion_apuestas" | "accion_sexual_explicito" => ACCIONES.contains(&v.as_str()),
            "umbral_inactividad_seg" => en_rango(5, 3600),
            "intervalo_pausa_min" => en_rango(1, 480),
            "limite_diario_min" => en_rango(1, 1440),
            "licencia_cupos" => en_rango(1, 50),
            "retencion_dias" => en_rango(1, 30),
            "lista_phishing" => en_rango(0, 1),
            "proveedor_ia" => ai::PROVEEDORES.contains(&v.as_str()),
            "no_inspeccionar" => v.len() <= 2000,
            "direccion_publica" => instalacion::direccion_publica_valida(&v),
            _ => false,
        };
        if !valido {
            return Err(fallo(StatusCode::BAD_REQUEST, &format!("Valor no válido para {clave}")));
        }
        cfg_set(&c, &clave, &v)?;
    }
    ok()
}

async fn dispositivo_revocar(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    c.execute("UPDATE dispositivos SET estado = 'revocado' WHERE id = ?1", params![id])?;
    ok()
}

#[derive(Deserialize)]
struct PerfilReq {
    perfil: String,
}

async fn dispositivo_perfil(
    State(app): State<App>,
    _c: Cuenta,
    Path(id): Path<i64>,
    Json(q): Json<PerfilReq>,
) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    match q.perfil.as_str() {
        "senior" => {}
        "kids" => {
            let kids: Option<String> = c
                .query_row("SELECT kids_estado FROM dispositivos WHERE id = ?1", params![id], |r| r.get(0))
                .optional()?;
            if kids.as_deref() != Some("aprobado") {
                return Err(fallo(
                    StatusCode::FORBIDDEN,
                    "Guardian Kids requiere un perfil de menor revisado y aprobado",
                ));
            }
        }
        _ => return Err(fallo(StatusCode::BAD_REQUEST, "Perfil no válido")),
    }
    c.execute("UPDATE dispositivos SET perfil = ?1 WHERE id = ?2", params![q.perfil, id])?;
    ok()
}

#[derive(Deserialize)]
struct KidsReq {
    alias: String,
    nacimiento: String,
}

fn edad(nacimiento: NaiveDate, hoy: NaiveDate) -> i32 {
    let cumplio = (hoy.month(), hoy.day()) >= (nacimiento.month(), nacimiento.day());
    hoy.year() - nacimiento.year() - if cumplio { 0 } else { 1 }
}

async fn kids_solicitar(
    State(app): State<App>,
    _c: Cuenta,
    Path(id): Path<i64>,
    Json(q): Json<KidsReq>,
) -> R<Json<Value>> {
    let nacimiento = NaiveDate::parse_from_str(q.nacimiento.trim(), "%Y-%m-%d")
        .map_err(|_| fallo(StatusCode::BAD_REQUEST, "Fecha de nacimiento no válida"))?;
    let hoy = Local::now().date_naive();
    if nacimiento > hoy {
        return Err(fallo(StatusCode::BAD_REQUEST, "La fecha de nacimiento no puede ser futura"));
    }
    let alias = recortar(q.alias.trim(), 60);
    if alias.is_empty() {
        return Err(fallo(StatusCode::BAD_REQUEST, "Escribe un alias para el perfil"));
    }
    // Una fecha declarada no basta para activar Kids: los menores quedan pendientes de revision humana.
    let estado = if edad(nacimiento, hoy) >= 18 { "rechazado" } else { "pendiente" };
    let c = app.db.lock().unwrap();
    c.execute(
        "UPDATE dispositivos SET kids_estado = ?1, kids_alias = ?2, kids_nacimiento = ?3, perfil = 'senior' WHERE id = ?4",
        params![estado, alias, nacimiento.to_string(), id],
    )?;
    Ok(Json(json!({ "kids_estado": estado })))
}

async fn kids_revisar(
    State(app): State<App>,
    _c: Cuenta,
    Path(id): Path<i64>,
    Json(q): Json<ResolverReq>,
) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let estado = if q.aprobar { "aprobado" } else { "rechazado" };
    let n = c.execute(
        "UPDATE dispositivos SET kids_estado = ?1 WHERE id = ?2 AND kids_estado = 'pendiente'",
        params![estado, id],
    )?;
    if n == 0 {
        return Err(fallo(StatusCode::CONFLICT, "No hay un perfil pendiente de revisión"));
    }
    ok()
}

async fn bienestar_ver(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    Ok(Json(bienestar::resumen(&c, id)?))
}

async fn bienestar_resumen(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let (datos, proveedor) = {
        let c = app.db.lock().unwrap();
        let elegido = cfg(&c, "proveedor_ia");
        let proveedor = if ai::PROVEEDORES.contains(&elegido.as_str()) { elegido } else { app.ia.defecto.clone() };
        (bienestar::resumen(&c, id)?, proveedor)
    };
    let min = |v: &Value| (v.as_i64().unwrap_or(0) + 30) / 60;
    let mediciones = json!({
        "hoy_activo_min": min(&datos["hoy"]["activo_seg"]),
        "hoy_sesiones": datos["hoy"]["sesiones"].as_array().map(|a| a.len()).unwrap_or(0),
        "hoy_pausas": datos["hoy"]["pausas"].as_array().map(|a| a.len()).unwrap_or(0),
        "sesion_actual_min": min(&datos["hoy"]["sesion_actual_seg"]),
        "semana_activo_min_por_dia": datos["semana"].as_array().map(|d| {
            d.iter().map(|x| json!({ "dia": x["dia"], "min": min(&x["activo_seg"]), "origen": x["origen"] })).collect::<Vec<_>>()
        }),
        "intervalo_pausa_min": datos["intervalo_pausa_min"],
        "limite_diario_min": datos["limite_diario_min"],
    });
    let salida = app
        .ia
        .completar(&proveedor, ai::SISTEMA_BIENESTAR, &mediciones.to_string(), None, 2000)
        .await;
    let c = app.db.lock().unwrap();
    let registrar = |modelo: &str, tin: i64, tout: i64, ms: i64, resultado: &str| {
        c.execute(
            "INSERT INTO uso_ia (ts, proveedor, modelo, proposito, tokens_in, tokens_out, latencia_ms, resultado)
             VALUES (?1, ?2, ?3, 'bienestar', ?4, ?5, ?6, ?7)",
            params![ahora(), proveedor, modelo, tin, tout, ms, resultado],
        )
    };
    match salida {
        Ok(s) if !s.texto.trim().is_empty() => {
            registrar(&s.modelo, s.tokens_in, s.tokens_out, s.latencia_ms, "ok")?;
            Ok(Json(json!({
                "origen": "ia",
                "proveedor": proveedor,
                "modelo": s.modelo,
                "texto": recortar(s.texto.trim(), 900),
            })))
        }
        otro => {
            let motivo = match otro {
                Err(f) => f.etiqueta(),
                Ok(_) => "respuesta_invalida",
            };
            registrar(&app.ia.modelo(&proveedor), 0, 0, 0, motivo)?;
            Ok(Json(json!({ "origen": "regla", "motivo": motivo, "texto": datos["regla"]["texto"] })))
        }
    }
}

async fn demo_sembrar(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    bienestar::sembrar_demo(&c, id)?;
    ok()
}

async fn demo_borrar(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    bienestar::borrar_demo(&c, id)?;
    ok()
}

async fn uso_ia(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    let mut por_modelo = consulta(
        &c,
        "SELECT proveedor, modelo, COUNT(*) AS llamadas, SUM(resultado = 'ok') AS correctas,
                SUM(tokens_in) AS tokens_in, SUM(tokens_out) AS tokens_out,
                CAST(AVG(CASE WHEN resultado = 'ok' THEN latencia_ms END) AS INTEGER) AS latencia_media_ms
         FROM uso_ia GROUP BY proveedor, modelo ORDER BY llamadas DESC",
        &[],
    )?;
    let fallos = consulta(
        &c,
        "SELECT resultado, COUNT(*) AS veces FROM uso_ia WHERE resultado != 'ok' GROUP BY resultado",
        &[],
    )?;
    con_costo(&app, &mut por_modelo);
    let hoy: i64 = c.query_row(
        "SELECT COUNT(*) FROM uso_ia WHERE ts > ?1 AND proposito = 'clasificacion' AND resultado != 'sin_clave'",
        params![ahora() - 86_400],
        |r| r.get(0),
    )?;
    let cache: i64 = c.query_row("SELECT COUNT(*) FROM cache_eval", [], |r| r.get(0))?;
    Ok(Json(json!({
        "por_modelo": por_modelo,
        "fallos": fallos,
        "ultimas_24h": hoy,
        "limite_diario": std::env::var("GUARDIAN_AI_MAX_CALLS_PER_DAY").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(300),
        "resultados_en_cache": cache,
        "phishing_conocidos": c.query_row("SELECT COUNT(*) FROM phishing", [], |r| r.get::<_, i64>(0))?,
        "lista_phishing": cfg(&c, "lista_phishing") != "0",
    })))
}

#[derive(Deserialize)]
struct ProveedorReq {
    clave: Option<String>,
    modelo: Option<String>,
    precio_in: Option<f64>,
    precio_out: Option<f64>,
}

async fn proveedor_guardar(
    State(app): State<App>,
    _c: Cuenta,
    Path(nombre): Path<String>,
    Json(q): Json<ProveedorReq>,
) -> R<Json<Value>> {
    if !ai::PROVEEDORES.contains(&nombre.as_str()) {
        return Err(fallo(StatusCode::NOT_FOUND, "Proveedor desconocido"));
    }
    let precio_valido = |p: Option<f64>| p.is_none_or(|v| (0.0..=1000.0).contains(&v));
    let texto_valido = |t: &Option<String>| t.as_ref().is_none_or(|v| v.len() <= 300 && !v.chars().any(char::is_whitespace));
    if !precio_valido(q.precio_in) || !precio_valido(q.precio_out) || !texto_valido(&q.clave) || !texto_valido(&q.modelo) {
        return Err(fallo(StatusCode::BAD_REQUEST, "Revisa la clave, el modelo y los precios"));
    }
    let c = app.db.lock().unwrap();
    let guardar = |campo: &str, valor: Option<String>| -> rusqlite::Result<()> {
        match valor {
            Some(v) => cfg_set(&c, &format!("ia_{nombre}_{campo}"), &v),
            None => Ok(()),
        }
    };
    guardar("clave", q.clave.filter(|v| !v.is_empty()))?;
    guardar("modelo", q.modelo.filter(|v| !v.is_empty()))?;
    ai::aplicar_configuracion(&app.ia, &c)?;
    // Los precios van despues del modelo: cambiar de modelo carga su tarifa publicada.
    let actual = app.ia.credencial(&nombre);
    guardar("precio_in", Some(q.precio_in.unwrap_or(actual.precio_in).to_string()))?;
    guardar("precio_out", Some(q.precio_out.unwrap_or(actual.precio_out).to_string()))?;
    ai::aplicar_configuracion(&app.ia, &c)?;
    ok()
}

async fn solicitud_borrar(State(app): State<App>, _c: Cuenta, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    c.execute("DELETE FROM solicitudes WHERE id = ?1 AND estado != 'pendiente'", params![id])?;
    ok()
}

const RESUMEN_CORRIDAS: &str = "
    SELECT corrida, MIN(ts) AS ts, proveedor, modelo, conjunto, COUNT(*) AS total,
           SUM(resultado = 'acierto') AS aciertos, SUM(resultado = 'falsa_alarma') AS falsas_alarmas,
           SUM(resultado = 'riesgo_omitido') AS riesgos_omitidos, SUM(resultado = 'categoria_distinta') AS categoria_distinta,
           SUM(resultado = 'no_evaluado') AS no_evaluados,
           CAST(AVG(CASE WHEN resultado != 'no_evaluado' THEN latencia_ms END) AS INTEGER) AS latencia_media_ms,
           SUM(tokens_in) AS tokens_in, SUM(tokens_out) AS tokens_out
    FROM evaluaciones GROUP BY corrida ORDER BY ts DESC";

fn con_costo(app: &App, filas: &mut [Value]) {
    for f in filas {
        let costo = app.ia.costo_usd(
            f["proveedor"].as_str().unwrap_or(""),
            f["tokens_in"].as_i64().unwrap_or(0),
            f["tokens_out"].as_i64().unwrap_or(0),
        );
        f["costo_usd"] = json!(costo);
    }
}

async fn evaluacion_ver(State(app): State<App>, _c: Cuenta) -> R<Json<Value>> {
    let casos = evaluacion::casos();
    let c = app.db.lock().unwrap();
    let mut corridas = consulta(&c, RESUMEN_CORRIDAS, &[])?;
    con_costo(&app, &mut corridas);
    let cuenta = |conjunto: &str| casos.iter().filter(|x| x.conjunto == conjunto).count();
    Ok(Json(json!({
        "casos": { "ajuste": cuenta("ajuste"), "reservado": cuenta("reservado") },
        "avance": app.evaluacion.ver(),
        "corridas": corridas,
    })))
}

#[derive(Deserialize)]
struct EvaluacionReq {
    proveedor: String,
    conjunto: String,
}

async fn evaluacion_iniciar(State(app): State<App>, _c: Cuenta, Json(q): Json<EvaluacionReq>) -> R<Json<Value>> {
    if !ai::PROVEEDORES.contains(&q.proveedor.as_str()) || !evaluacion::CONJUNTOS.contains(&q.conjunto.as_str()) {
        return Err(fallo(StatusCode::BAD_REQUEST, "Proveedor o conjunto no válido"));
    }
    if !app.ia.proveedores().iter().any(|p| p.nombre == q.proveedor && p.configurado) {
        return Err(fallo(StatusCode::CONFLICT, "Ese proveedor no tiene clave o modelo configurado"));
    }
    let seleccion: Vec<_> = evaluacion::casos().into_iter().filter(|x| x.conjunto == q.conjunto).collect();
    if seleccion.is_empty() {
        return Err(fallo(StatusCode::CONFLICT, "No hay casos de evaluación cargados"));
    }
    let corrida = format!("{}-{}-{}", Local::now().format("%Y%m%d-%H%M%S"), q.proveedor, q.conjunto);
    if !app.evaluacion.iniciar(&corrida, &q.proveedor, &q.conjunto, seleccion.len()) {
        return Err(fallo(StatusCode::CONFLICT, "Ya hay una evaluación en curso"));
    }
    tokio::spawn(evaluacion::ejecutar(app.clone(), corrida.clone(), q.proveedor, seleccion));
    Ok(Json(json!({ "corrida": corrida })))
}

fn filas_corrida(app: &App, corrida: &str) -> R<Vec<Value>> {
    let casos = evaluacion::casos();
    let c = app.db.lock().unwrap();
    let mut filas = consulta(&c, "SELECT * FROM evaluaciones WHERE corrida = ?1 ORDER BY caso", &[&corrida])?;
    for f in &mut filas {
        if let Some(caso) = casos.iter().find(|x| x.id == f["caso"].as_str().unwrap_or("")) {
            f["titulo"] = json!(caso.titulo);
            f["nota"] = json!(caso.nota);
        }
    }
    Ok(filas)
}

async fn evaluacion_detalle(State(app): State<App>, _c: Cuenta, Path(corrida): Path<String>) -> R<Json<Value>> {
    Ok(Json(json!(filas_corrida(&app, &corrida)?)))
}

async fn evaluacion_borrar(State(app): State<App>, _c: Cuenta, Path(corrida): Path<String>) -> R<Json<Value>> {
    let c = app.db.lock().unwrap();
    c.execute("DELETE FROM evaluaciones WHERE corrida = ?1", params![corrida])?;
    ok()
}

async fn evaluacion_csv(State(app): State<App>, _c: Cuenta, Path(corrida): Path<String>) -> R<Response> {
    let columnas = [
        "caso", "conjunto", "perfil", "tipo", "esperado", "obtenido", "resultado", "suficiente", "proveedor", "modelo",
        "latencia_ms", "tokens_in", "tokens_out", "titulo",
    ];
    let celda = |v: &Value| match v {
        Value::String(s) => format!("\"{}\"", s.replace('"', "\"\"")),
        otro => otro.to_string(),
    };
    let mut csv = columnas.join(",");
    for f in filas_corrida(&app, &corrida)? {
        csv.push('\n');
        csv.push_str(&columnas.iter().map(|k| celda(&f[*k])).collect::<Vec<_>>().join(","));
    }
    let nombre: String = corrida.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    Ok((
        [
            (CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (CONTENT_DISPOSITION, format!("attachment; filename=\"evaluacion-{nombre}.csv\"")),
        ],
        // BOM: Excel abre el CSV en UTF-8 sin romper los acentos.
        format!("\u{feff}{csv}"),
    )
        .into_response())
}
