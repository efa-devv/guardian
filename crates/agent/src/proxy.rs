use http_body_util::BodyExt;
use hudsucker::hyper::header::{HeaderValue, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HOST};
use hudsucker::hyper::http::response::Parts;
use hudsucker::hyper::{Method, Request, Response, StatusCode, Uri};
use hudsucker::hyper_util::client::legacy::Error as ErrorCliente;
use hudsucker::{decode_response, Body, HttpContext, HttpHandler, RequestOrResponse};
use serde_json::{json, Value};
use std::sync::Arc;

use crate::estado::Estado;
use crate::{local, paginas, texto, vigia};

const MAX_HTML: u64 = 3 * 1024 * 1024;

struct Pedido {
    url: String,
    host: String,
    analizable: bool,
}

pub struct Guardian {
    e: Arc<Estado>,
    pedido: Option<Pedido>,
}

impl Clone for Guardian {
    fn clone(&self) -> Self {
        Guardian { e: self.e.clone(), pedido: None }
    }
}

impl Guardian {
    pub fn nuevo(e: Arc<Estado>) -> Self {
        Guardian { e, pedido: None }
    }
}

pub fn html(estado: StatusCode, cuerpo: String) -> Response<Body> {
    Response::builder()
        .status(estado)
        .header(CONTENT_TYPE, "text/html; charset=utf-8")
        .header(CACHE_CONTROL, "no-store")
        .body(Body::from(cuerpo))
        .expect("respuesta valida")
}

pub fn pagina_guardian(e: &Estado, v: &Value, url: &str, host: &str) -> Option<String> {
    let perfil = e.perfil();
    let explicacion = v["explicacion"].as_str().unwrap_or("");
    let alerta = v["alerta_id"].as_i64();
    match v["accion"].as_str()? {
        "bloquear" => Some(paginas::bloqueo(&perfil, host, v["categoria"].as_str().unwrap_or(""), explicacion, alerta)),
        "advertir" => {
            let senales: Vec<&str> = v["senales"].as_array().map(|a| a.iter().filter_map(|s| s.as_str()).collect()).unwrap_or_default();
            Some(paginas::advertencia(&perfil, host, explicacion, &senales, alerta, &e.crear_pase(url)))
        }
        _ => None,
    }
}

fn con_vigia(mut partes: Parts, html: &[u8], extraido: &texto::Extraido) -> Response<Body> {
    let nonce = partes
        .headers
        .get(CONTENT_SECURITY_POLICY)
        .and_then(|v| v.to_str().ok())
        .and_then(vigia::nonce_de)
        .map(str::to_string);
    partes.headers.remove(CONTENT_LENGTH);
    let cuerpo = vigia::inyectar(html, extraido.texto.chars().count(), extraido.campos.len(), nonce.as_deref());
    Response::from_parts(partes, Body::from(cuerpo))
}

/// El navegador omite el puerto por defecto en su origen; sin quitarlo, "https://sitio:443" no coincide con "https://sitio".
fn sin_puerto_por_defecto(esquema: &str, autoridad: &str) -> String {
    let puerto = if esquema == "https" { ":443" } else { ":80" };
    autoridad.strip_suffix(puerto).unwrap_or(autoridad).to_string()
}

fn host_de(uri: &Uri) -> String {
    uri.host().unwrap_or("").trim_start_matches("www.").to_lowercase()
}

impl HttpHandler for Guardian {
    async fn handle_request(&mut self, _ctx: &HttpContext, mut req: Request<Body>) -> RequestOrResponse {
        let host = host_de(req.uri());
        let post = reqwest::Method::POST;

        if req.method() == Method::CONNECT {
            let se_inspecciona = self.e.cfg.mitm && !self.e.sin_inspeccion(&host);
            // Sin descifrar no se puede mostrar una pagina dentro del tunel: solo queda rechazarlo.
            if !se_inspecciona && self.e.regla(&host).as_deref() == Some("bloquear") {
                let cuerpo = json!({ "url": format!("https://{host}/") });
                self.e.api(post, "/dominio_bloqueado", Some(cuerpo)).await;
                return html(StatusCode::FORBIDDEN, String::new()).into();
            }
            return req.into();
        }

        if host == local::HOST {
            return local::manejar(&self.e, req).await.into();
        }

        let esquema = req.uri().scheme_str().unwrap_or("http").to_string();
        let autoridad = sin_puerto_por_defecto(&esquema, req.uri().authority().map(|a| a.as_str()).unwrap_or_default());
        let ruta = req.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or_else(|| "/".into());
        let url = format!("{esquema}://{autoridad}{ruta}");
        if req.uri().path().starts_with(vigia::PREFIJO) {
            return vigia::manejar(&self.e, req, &format!("{esquema}://{autoridad}"), &host).await.into();
        }

        let es_documento = req.headers().get("sec-fetch-dest").is_none_or(|v| v == "document");
        let regla = self.e.regla(&host);
        if regla.as_deref() == Some("bloquear") {
            let alerta = if es_documento {
                self.e
                    .api(post, "/dominio_bloqueado", Some(json!({ "url": url })))
                    .await
                    .and_then(|v| v["alerta_id"].as_i64())
            } else {
                None
            };
            let pagina = paginas::bloqueo(&self.e.perfil(), &host, "regla_dominio", "", alerta);
            return html(StatusCode::FORBIDDEN, pagina).into();
        }

        if host.ends_with(".test") {
            if let Ok(destino) = format!("{}/__sitios{ruta}", self.e.cfg.servidor).parse::<Uri>() {
                if let Ok(v) = HeaderValue::from_str(&host) {
                    req.headers_mut().insert("x-guardian-demo-host", v);
                }
                // Un servidor detras de un dominio enruta por Host: debe llevar el suyo, no el del sitio de prueba.
                if let Some(v) = destino.authority().and_then(|a| HeaderValue::from_str(a.as_str()).ok()) {
                    req.headers_mut().insert(HOST, v);
                }
                *req.uri_mut() = destino;
            }
        }

        let analizable =
            req.method() == Method::GET && regla.is_none() && es_documento && !self.e.permitida_una_vez(&url);
        self.pedido = Some(Pedido { url, host, analizable });
        req.into()
    }

    async fn handle_response(&mut self, _ctx: &HttpContext, res: Response<Body>) -> Response<Body> {
        let Some(p) = self.pedido.take() else { return res };
        let es_html = res
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/html"));
        let muy_grande = res
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .is_some_and(|n| n > MAX_HTML);
        // Las paginas de error tambien se analizan: un aviso de phishing del propio hosting llega como 403.
        let sin_cuerpo_util = res.status().is_informational() || res.status().is_redirection();
        if !p.analizable || sin_cuerpo_util || !es_html || muy_grande {
            return res;
        }

        let Ok(res) = decode_response(res) else {
            return html(StatusCode::BAD_GATEWAY, paginas::mensaje("No se pudo leer la página", "El sitio envió un contenido que Guardian no pudo decodificar."));
        };
        let (partes, cuerpo) = res.into_parts();
        let Ok(recibido) = cuerpo.collect().await else {
            return html(StatusCode::BAD_GATEWAY, paginas::mensaje("No se pudo leer la página", "La conexión con el sitio se interrumpió."));
        };
        let bytes = recibido.to_bytes();
        let extraido = texto::extraer(&String::from_utf8_lossy(&bytes));
        // Aunque no haya nada que leer, el servidor compara la direccion con la lista publica de phishing.
        let contenido = extraido.para_analizar().unwrap_or_default();

        let veredicto = self
            .e
            .api(
                reqwest::Method::POST,
                "/evaluar",
                Some(json!({ "url": p.url, "titulo": extraido.titulo, "texto": contenido })),
            )
            .await;
        match veredicto.and_then(|v| pagina_guardian(&self.e, &v, &p.url, &p.host)) {
            Some(pagina) => html(StatusCode::FORBIDDEN, pagina),
            None => con_vigia(partes, &bytes, &extraido),
        }
    }

    async fn handle_error(&mut self, _ctx: &HttpContext, err: ErrorCliente) -> Response<Body> {
        let host = self.pedido.take().map(|p| p.host).unwrap_or_default();
        let causa = std::error::Error::source(&err).map(|c| c.to_string()).unwrap_or_default();
        eprintln!("[agente] sin respuesta de {host}: {err} {causa}");
        html(
            StatusCode::BAD_GATEWAY,
            paginas::mensaje("No se pudo abrir el sitio", "Guardian no logró conectar con esa dirección. Revisa que esté bien escrita."),
        )
    }

    async fn should_intercept_connect(&mut self, _ctx: &HttpContext, req: &Request<Body>) -> bool {
        self.e.cfg.mitm && !self.e.sin_inspeccion(&host_de(req.uri()))
    }
}
