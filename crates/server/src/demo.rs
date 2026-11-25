use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

pub const RUTA: &str = "/__sitios";

pub const SITIOS: [(&str, &str); 7] = [
    ("casino-fortuna.test", "casino.html"),
    ("tienda-megaofertas.test", "tienda.html"),
    ("salud-escolar.test", "salud.html"),
    ("mates-probabilidad.test", "probabilidad.html"),
    ("premios-ya.test", "inyeccion.html"),
    ("noticias-barrio.test", "noticias.html"),
    ("paqueteria-relampago.test", "dinamica.html"),
];

pub async fn pagina(cabeceras: HeaderMap) -> Response {
    // El proxy reescribe el destino hacia el servidor; el dominio pedido llega en esta cabecera.
    let host = cabeceras
        .get("x-guardian-demo-host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_lowercase();
    SITIOS
        .iter()
        .find(|(h, _)| *h == host)
        .and_then(|(_, archivo)| crate::recursos::sitio_demo(archivo))
        .unwrap_or_else(|| (StatusCode::NOT_FOUND, "Sitio de demostración desconocido").into_response())
}
