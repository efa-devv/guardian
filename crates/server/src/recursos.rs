use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

// En release los archivos van dentro del ejecutable; en debug se leen del disco para editar sin recompilar.
#[derive(RustEmbed)]
#[folder = "../../panel"]
struct Panel;

#[derive(RustEmbed)]
#[folder = "../../demo-sites"]
struct Sitios;

#[derive(RustEmbed)]
#[folder = "../../eval"]
struct Evaluacion;

fn archivo<E: RustEmbed>(ruta: &str) -> Option<Response> {
    let f = E::get(ruta)?;
    let tipo = mime_guess::from_path(ruta).first_or_octet_stream();
    let mut tipo = tipo.to_string();
    if tipo.starts_with("text/") || tipo.contains("javascript") {
        tipo.push_str("; charset=utf-8");
    }
    Some(([(CONTENT_TYPE, tipo), (CACHE_CONTROL, "no-cache".to_string())], f.data.into_owned()).into_response())
}

pub async fn panel(uri: Uri) -> Response {
    let ruta = uri.path().trim_start_matches('/');
    let ruta = if ruta.is_empty() { "index.html" } else { ruta };
    archivo::<Panel>(ruta).unwrap_or_else(|| (StatusCode::NOT_FOUND, "No encontrado").into_response())
}

pub fn sitio_demo(nombre: &str) -> Option<Response> {
    archivo::<Sitios>(nombre)
}

pub fn casos_json() -> Option<String> {
    Evaluacion::get("casos.json").map(|f| String::from_utf8_lossy(&f.data).into_owned())
}
