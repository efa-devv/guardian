use http_body_util::{BodyExt, Limited};
use hudsucker::hyper::header::{CACHE_CONTROL, CONTENT_TYPE, ORIGIN};
use hudsucker::hyper::{Method, Request, Response, StatusCode};
use hudsucker::Body;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use crate::estado::Estado;
use crate::proxy::{html, pagina_guardian};
use crate::{paginas, texto};

pub const PREFIJO: &str = "/__guardian/";
const SCRIPT: &str = include_str!("vigia.js");
const CUERPO_MAX: usize = 64 * 1024;

/// Inserta el vigia al principio del documento para que corra antes que los scripts de la pagina.
pub fn inyectar(html: &[u8], visto: usize, campos: usize, nonce: Option<&str>) -> Vec<u8> {
    let nonce = nonce.map(|n| format!(" nonce=\"{}\"", paginas::esc(n))).unwrap_or_default();
    let etiqueta = format!("<script src=\"{PREFIJO}vigia.js\" data-visto=\"{visto}\" data-campos=\"{campos}\"{nonce}></script>");
    let minusculas = html.to_ascii_lowercase();
    let tras_etiqueta = |nombre: &[u8]| {
        let inicio = minusculas.windows(nombre.len()).position(|v| v == nombre)?;
        let cierre = minusculas[inicio..].iter().position(|b| *b == b'>')?;
        Some(inicio + cierre + 1)
    };
    let donde = tras_etiqueta(b"<head").or_else(|| tras_etiqueta(b"<html")).unwrap_or(0);
    [&html[..donde], etiqueta.as_bytes(), &html[donde..]].concat()
}

/// El nonce de la politica de seguridad de la pagina, para que el navegador acepte el vigia.
pub fn nonce_de(politica: &str) -> Option<&str> {
    let inicio = politica.find("'nonce-")? + "'nonce-".len();
    let fin = politica[inicio..].find('\'')?;
    Some(&politica[inicio..inicio + fin])
}

#[derive(Deserialize)]
struct Renderizado {
    url: String,
    #[serde(default)]
    titulo: String,
    #[serde(default)]
    texto: String,
    #[serde(default)]
    campos: Vec<String>,
}

fn json_ok(valor: serde_json::Value) -> Response<Body> {
    Response::builder()
        .header(CONTENT_TYPE, "application/json")
        .header(CACHE_CONTROL, "no-store")
        .body(Body::from(valor.to_string()))
        .expect("respuesta valida")
}

pub async fn manejar(e: &Arc<Estado>, req: Request<Body>, origen: &str, host: &str) -> Response<Body> {
    let ruta = req.uri().path().to_string();
    let consulta = req.uri().query().unwrap_or("").to_string();
    match (req.method(), ruta.trim_start_matches(PREFIJO)) {
        (&Method::GET, "vigia.js") => Response::builder()
            .header(CONTENT_TYPE, "text/javascript; charset=utf-8")
            .header(CACHE_CONTROL, "no-store")
            .body(Body::from(SCRIPT))
            .expect("respuesta valida"),
        (&Method::GET, "aviso") => {
            let token = consulta.strip_prefix("t=").unwrap_or("");
            match e.pagina_guardada(token) {
                Some(pagina) => html(StatusCode::FORBIDDEN, pagina),
                None => html(StatusCode::GONE, paginas::mensaje("El aviso caducó", "Vuelve a abrir la página para verlo otra vez.")),
            }
        }
        (&Method::POST, "analizar") => {
            // Solo la propia pagina puede pedir su analisis: otra web no debe generar alertas ajenas.
            if req.headers().get(ORIGIN).is_none_or(|o| o != origen) {
                return html(StatusCode::FORBIDDEN, String::new());
            }
            let Ok(cuerpo) = Limited::new(req.into_body(), CUERPO_MAX).collect().await else {
                return html(StatusCode::PAYLOAD_TOO_LARGE, String::new());
            };
            let Ok(r) = serde_json::from_slice::<Renderizado>(&cuerpo.to_bytes()) else {
                return html(StatusCode::BAD_REQUEST, String::new());
            };
            let url = r.url.split('#').next().unwrap_or_default();
            let misma_pagina = url.starts_with(&format!("{origen}/"));
            if !misma_pagina || e.permitida_una_vez(url) {
                return json_ok(json!({}));
            }
            let Some(contenido) = texto::componer(&r.titulo, &r.texto, &[], &r.campos) else {
                return json_ok(json!({}));
            };
            let veredicto = e
                .api(reqwest::Method::POST, "/evaluar", Some(json!({ "url": url, "titulo": r.titulo, "texto": contenido })))
                .await;
            match veredicto.and_then(|v| pagina_guardian(e, &v, url, host)) {
                Some(pagina) => json_ok(json!({ "destino": format!("{PREFIJO}aviso?t={}", e.guardar_pagina(pagina)) })),
                None => json_ok(json!({})),
            }
        }
        _ => html(StatusCode::NOT_FOUND, String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_vigia_va_al_principio_del_head() {
        let salida = String::from_utf8(inyectar(b"<!doctype html><HTML><Head lang=x><script>a()</script></head></html>", 12, 3, None)).unwrap();
        assert!(salida.contains(r#"<Head lang=x><script src="/__guardian/vigia.js" data-visto="12" data-campos="3"></script><script>a()"#));
    }

    #[test]
    fn sin_head_el_vigia_va_tras_html_o_al_inicio() {
        assert!(String::from_utf8(inyectar(b"<html><body>x</body></html>", 0, 0, None)).unwrap().starts_with("<html><script src="));
        assert!(String::from_utf8(inyectar(b"<p>x</p>", 0, 0, Some("abc"))).unwrap().starts_with(r#"<script src="/__guardian/vigia.js" data-visto="0" data-campos="0" nonce="abc">"#));
    }

    #[test]
    fn extrae_el_nonce_de_la_politica_de_seguridad() {
        assert_eq!(nonce_de("default-src 'self'; script-src 'nonce-R4nd0m' 'strict-dynamic'"), Some("R4nd0m"));
        assert_eq!(nonce_de("script-src 'self'"), None);
    }
}
