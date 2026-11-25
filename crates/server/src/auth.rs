use argon2::password_hash::{PasswordHash, PasswordVerifier};
use argon2::Argon2;
use axum::extract::{FromRequestParts, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use crate::db::ahora;
use crate::util::{fallo, sha_hex, token_nuevo, ApiError, R};
use crate::App;

const COOKIE_SESION: &str = "gsesion";
const DURACION_SESION: i64 = 12 * 3600;

pub struct Cuenta {
    pub id: i64,
    pub usuario: String,
}

pub struct Disp {
    pub id: i64,
    pub perfil: String,
}

fn cookie(parts: &Parts, nombre: &str) -> Option<String> {
    let cabecera = parts.headers.get(COOKIE)?.to_str().ok()?;
    cabecera.split(';').find_map(|par| {
        let (k, v) = par.trim().split_once('=')?;
        (k == nombre).then(|| v.to_string())
    })
}

impl FromRequestParts<App> for Cuenta {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, ApiError> {
        let no_auth = || fallo(StatusCode::UNAUTHORIZED, "Inicia sesión para continuar");
        let token = cookie(parts, COOKIE_SESION).ok_or_else(no_auth)?;
        let c = app.db.lock().unwrap();
        c.query_row(
            "SELECT c.id, c.usuario FROM sesiones s JOIN cuentas c ON c.id = s.cuenta_id
             WHERE s.token_hash = ?1 AND s.expira > ?2",
            params![sha_hex(&token), ahora()],
            |r| Ok(Cuenta { id: r.get(0)?, usuario: r.get(1)? }),
        )
        .optional()?
        .ok_or_else(no_auth)
    }
}

impl FromRequestParts<App> for Disp {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, ApiError> {
        let no_auth = || fallo(StatusCode::UNAUTHORIZED, "Credencial de dispositivo inválida o revocada");
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(no_auth)?;
        let c = app.db.lock().unwrap();
        c.query_row(
            "SELECT id, perfil FROM dispositivos WHERE token_hash = ?1 AND estado = 'activo'",
            params![sha_hex(token)],
            |r| Ok(Disp { id: r.get(0)?, perfil: r.get(1)? }),
        )
        .optional()?
        .ok_or_else(no_auth)
    }
}

#[derive(Deserialize)]
pub struct Credenciales {
    usuario: String,
    clave: String,
}

fn clave_correcta(hash: &str, clave: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(clave.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

fn abrir_sesion(app: &App, cuenta_id: i64) -> R<Response> {
    let token = token_nuevo();
    app.db.lock().unwrap().execute(
        "INSERT INTO sesiones (token_hash, cuenta_id, expira) VALUES (?1, ?2, ?3)",
        params![sha_hex(&token), cuenta_id, ahora() + DURACION_SESION],
    )?;
    let cookie = format!("{COOKIE_SESION}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={DURACION_SESION}");
    Ok(([(SET_COOKIE, cookie)], Json(json!({ "ok": true }))).into_response())
}

pub async fn login(State(app): State<App>, Json(q): Json<Credenciales>) -> R<Response> {
    let fila: Option<(i64, String)> = {
        let c = app.db.lock().unwrap();
        c.query_row(
            "SELECT id, hash FROM cuentas WHERE usuario = ?1",
            params![q.usuario.trim()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
    };
    match fila {
        Some((id, hash)) if clave_correcta(&hash, &q.clave) => abrir_sesion(&app, id),
        _ => {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            Err(fallo(StatusCode::UNAUTHORIZED, "Usuario o contraseña incorrectos"))
        }
    }
}

fn sin_cuentas(app: &App) -> R<bool> {
    let n: i64 = app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM cuentas", [], |r| r.get(0))?;
    Ok(n == 0)
}

pub async fn inicio(State(app): State<App>) -> R<Json<serde_json::Value>> {
    Ok(Json(json!({ "requiere_cuenta": sin_cuentas(&app)? })))
}

fn clave_valida(clave: &str) -> R<()> {
    if clave.chars().count() < crate::db::CLAVE_MINIMA {
        return Err(fallo(StatusCode::BAD_REQUEST, "La contraseña debe tener al menos 8 caracteres"));
    }
    Ok(())
}

pub async fn crear_cuenta(State(app): State<App>, Json(q): Json<Credenciales>) -> R<Response> {
    // Solo el primer acceso puede crear la cuenta; despues hace falta iniciar sesion.
    if !sin_cuentas(&app)? {
        return Err(fallo(StatusCode::FORBIDDEN, "La cuenta del responsable ya existe"));
    }
    let usuario = q.usuario.trim();
    if usuario.is_empty() || usuario.chars().count() > 40 {
        return Err(fallo(StatusCode::BAD_REQUEST, "Escribe un nombre de usuario de hasta 40 caracteres"));
    }
    clave_valida(&q.clave)?;
    let id = crate::db::crear_cuenta(&app.db.lock().unwrap(), usuario, &q.clave)?;
    abrir_sesion(&app, id)
}

#[derive(Deserialize)]
pub struct CambioClave {
    actual: String,
    nueva: String,
}

pub async fn cambiar_clave(State(app): State<App>, cuenta: Cuenta, Json(q): Json<CambioClave>) -> R<Json<serde_json::Value>> {
    clave_valida(&q.nueva)?;
    let c = app.db.lock().unwrap();
    let hash: String = c.query_row("SELECT hash FROM cuentas WHERE id = ?1", params![cuenta.id], |r| r.get(0))?;
    if !clave_correcta(&hash, &q.actual) {
        return Err(fallo(StatusCode::FORBIDDEN, "La contraseña actual no coincide"));
    }
    c.execute(
        "UPDATE cuentas SET hash = ?1 WHERE id = ?2",
        params![crate::db::hash_clave(&q.nueva)?, cuenta.id],
    )?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn logout(State(app): State<App>, parts: Parts) -> R<Response> {
    if let Some(token) = cookie(&parts, COOKIE_SESION) {
        let c = app.db.lock().unwrap();
        c.execute("DELETE FROM sesiones WHERE token_hash = ?1", params![sha_hex(&token)])?;
    }
    let cookie = format!("{COOKIE_SESION}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    Ok(([(SET_COOKIE, cookie)], Json(json!({ "ok": true }))).into_response())
}

pub async fn yo(cuenta: Cuenta) -> Json<serde_json::Value> {
    Json(json!({ "id": cuenta.id, "usuario": cuenta.usuario }))
}
