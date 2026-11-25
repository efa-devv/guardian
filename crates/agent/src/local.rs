use http_body_util::BodyExt;
use hudsucker::hyper::header::{LOCATION, ORIGIN};
use hudsucker::hyper::{Method, Request, Response, StatusCode};
use hudsucker::Body;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

use crate::estado::Estado;
use crate::paginas;
use crate::proxy::html;

pub const HOST: &str = "guardian.test";
pub const BASE: &str = "http://guardian.test";

pub const SITIOS_DEMO: [(&str, &str); 8] = [
    ("http://casino-fortuna.test/", "Casino ficticio (apuestas)"),
    ("http://tienda-megaofertas.test/", "Tienda engañosa ficticia"),
    ("http://salud-escolar.test/", "Página educativa de salud"),
    ("http://mates-probabilidad.test/", "Clase de probabilidad que habla de apuestas"),
    ("http://premios-ya.test/", "Página que intenta manipular al analizador"),
    ("http://paqueteria-relampago.test/", "Engaño que se dibuja con JavaScript"),
    ("http://noticias-barrio.test/", "Noticias del barrio (sin señales)"),
    ("https://casino-fortuna.test/", "El mismo casino por HTTPS"),
];

type Campos = HashMap<String, String>;

fn campos(datos: &[u8]) -> Campos {
    url::form_urlencoded::parse(datos).into_owned().collect()
}

fn redirigir(destino: &str) -> Response<Body> {
    Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(LOCATION, destino)
        .body(Body::empty())
        .expect("respuesta valida")
}

fn no_encontrado() -> Response<Body> {
    html(StatusCode::NOT_FOUND, paginas::mensaje("Página no encontrada", "Esa dirección de Guardian no existe."))
}

pub async fn manejar(e: &Arc<Estado>, req: Request<Body>) -> Response<Body> {
    let ruta = req.uri().path().to_string();
    let consulta = campos(req.uri().query().unwrap_or("").as_bytes());
    let es_post = req.method() == Method::POST;

    let formulario = if es_post {
        // Otra pagina web no debe poder enviar formularios a Guardian en nombre de la persona.
        let mismo_origen = req.headers().get(ORIGIN).is_some_and(|o| o == BASE);
        if !mismo_origen {
            return html(StatusCode::FORBIDDEN, paginas::mensaje("Solicitud rechazada", "El formulario no vino de Guardian."));
        }
        match req.into_body().collect().await {
            Ok(c) => campos(&c.to_bytes()),
            Err(_) => return no_encontrado(),
        }
    } else {
        Campos::new()
    };
    let id = |m: &Campos, k: &str| m.get(k).and_then(|v| v.parse::<i64>().ok());

    match (es_post, ruta.as_str()) {
        (false, "/") => inicio(e),
        (false, "/solicitar") => match id(&consulta, "alerta") {
            Some(alerta) => ver_solicitud(e, alerta).await,
            None => no_encontrado(),
        },
        (true, "/solicitar") => {
            let Some(alerta) = id(&formulario, "alerta") else { return no_encontrado() };
            let motivo = formulario.get("motivo").cloned().unwrap_or_default();
            e.api(reqwest::Method::POST, "/solicitud", Some(json!({ "alerta_id": alerta, "motivo": motivo }))).await;
            redirigir(&format!("{BASE}/solicitar?alerta={alerta}"))
        }
        (false, "/ayuda") => match id(&consulta, "alerta") {
            Some(alerta) => ver_ayuda(e, alerta).await,
            None => no_encontrado(),
        },
        (true, "/ayuda") => {
            let Some(alerta) = id(&formulario, "alerta") else { return no_encontrado() };
            let compartir = formulario.get("compartir").is_some_and(|v| v == "1");
            e.api(reqwest::Method::POST, "/compartir", Some(json!({ "alerta_id": alerta, "compartir": compartir }))).await;
            redirigir(&format!("{BASE}/ayuda?alerta={alerta}"))
        }
        (false, "/continuar") => match consulta.get("pase").and_then(|p| e.usar_pase(p)) {
            Some(url) => redirigir(&url),
            None => html(StatusCode::GONE, paginas::mensaje("El enlace caducó", "Vuelve a abrir la página para ver el aviso otra vez.")),
        },
        (true, "/favoritos") => {
            let cuerpo = json!({
                "titulo": formulario.get("titulo").cloned().unwrap_or_default(),
                "url": formulario.get("url").cloned().unwrap_or_default(),
            });
            match e.api(reqwest::Method::POST, "/favoritos", Some(cuerpo)).await {
                Some(_) => redirigir(&format!("{BASE}/")),
                None => html(StatusCode::BAD_REQUEST, paginas::mensaje("No se guardó el acceso", "Revisa que la dirección empiece por https:// o http:// y que tenga un nombre.")),
            }
        }
        (true, "/favoritos/borrar") => {
            if let Some(fav) = id(&formulario, "id") {
                e.api(reqwest::Method::DELETE, &format!("/favoritos/{fav}"), None).await;
            }
            redirigir(&format!("{BASE}/"))
        }
        _ => no_encontrado(),
    }
}

fn inicio(e: &Arc<Estado>) -> Response<Body> {
    let vivo = e.vivo.read().unwrap();
    html(
        StatusCode::OK,
        paginas::inicio(&paginas::Inicio {
            perfil: &vivo.perfil,
            servidor_ok: vivo.servidor_ok,
            mitm: e.cfg.mitm,
            avisos: &vivo.avisos,
            favoritos: &vivo.favoritos,
        }),
    )
}

async fn ver_solicitud(e: &Arc<Estado>, alerta: i64) -> Response<Body> {
    match e.api(reqwest::Method::GET, &format!("/alerta/{alerta}"), None).await {
        Some(a) => html(
            StatusCode::OK,
            paginas::solicitud_formulario(alerta, a["dominio"].as_str().unwrap_or(""), a["solicitud"].as_str()),
        ),
        None => no_encontrado(),
    }
}

async fn ver_ayuda(e: &Arc<Estado>, alerta: i64) -> Response<Body> {
    match e.api(reqwest::Method::GET, &format!("/alerta/{alerta}"), None).await {
        Some(a) => html(
            StatusCode::OK,
            paginas::ayuda_formulario(alerta, a["dominio"].as_str().unwrap_or(""), a["compartida"].as_i64() == Some(1)),
        ),
        None => no_encontrado(),
    }
}
