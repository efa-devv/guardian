use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rand::RngCore;
use serde_json::json;
use sha2::{Digest, Sha256};

pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl<E: std::fmt::Display> From<E> for ApiError {
    fn from(e: E) -> Self {
        eprintln!("[servidor] error interno: {e}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Error interno del servidor".into())
    }
}

pub type R<T> = Result<T, ApiError>;

pub fn fallo(codigo: StatusCode, msg: &str) -> ApiError {
    ApiError(codigo, msg.to_string())
}

pub fn sha_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn token_nuevo() -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

pub fn normalizar_dominio(entrada: &str) -> Option<String> {
    let mut d = entrada.trim().to_lowercase();
    for p in ["https://", "http://"] {
        if let Some(r) = d.strip_prefix(p) {
            d = r.to_string();
        }
    }
    let d = d.split(['/', '?', '#']).next().unwrap_or("").to_string();
    let d = d.split(':').next().unwrap_or("").trim_start_matches("www.").to_string();
    let valido = !d.is_empty()
        && d.len() <= 253
        && d.contains('.')
        && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    valido.then_some(d)
}

pub fn recortar(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza_dominios_escritos_a_mano() {
        assert_eq!(normalizar_dominio(" https://www.Ejemplo.com/ruta?x=1 ").as_deref(), Some("ejemplo.com"));
        assert_eq!(normalizar_dominio("sub.ejemplo.com:8443").as_deref(), Some("sub.ejemplo.com"));
        assert_eq!(normalizar_dominio("sin-punto"), None);
        assert_eq!(normalizar_dominio("ejemplo.com; DROP TABLE"), None);
        assert_eq!(normalizar_dominio(""), None);
    }
}
