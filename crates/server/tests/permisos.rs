use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use guardian_server::{ai, db, instalacion, rutas, App};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const TOKEN: &str = "credencial-de-prueba-0123456789";
const CLAVE: &str = "clave-de-prueba";

fn app_con(clave_inicial: &str) -> App {
    let semilla = db::Semilla {
        usuario: "responsable".into(),
        clave: clave_inicial.into(),
        token_dispositivo: TOKEN.into(),
    };
    let motor = ai::Motor::desde_entorno();
    for p in ai::PROVEEDORES {
        motor.configurar(p, |c| c.clave.clear());
    }
    App::nueva(db::abrir(":memory:", &semilla).unwrap(), motor).unwrap()
}

fn app() -> App {
    app_con(CLAVE)
}

enum Como<'a> {
    Anonimo,
    Panel(&'a str),
    Agente(&'a str),
}

struct Respuesta {
    estado: StatusCode,
    json: Value,
    texto: String,
    cookie: Option<String>,
}

async fn pedir(app: &App, metodo: &str, ruta: &str, cuerpo: Option<Value>, como: Como<'_>) -> Respuesta {
    pedir_a(rutas(app.clone()), metodo, ruta, cuerpo, como).await
}

async fn pedir_a(rutas: axum::Router, metodo: &str, ruta: &str, cuerpo: Option<Value>, como: Como<'_>) -> Respuesta {
    let mut req = Request::builder().method(metodo).uri(ruta).header("x-guardian-demo-host", "casino-fortuna.test");
    match como {
        Como::Panel(cookie) => req = req.header(header::COOKIE, cookie),
        Como::Agente(token) => req = req.header(header::AUTHORIZATION, format!("Bearer {token}")),
        Como::Anonimo => {}
    }
    let cuerpo = match cuerpo {
        Some(v) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = rutas.oneshot(req.body(cuerpo).unwrap()).await.unwrap();
    let estado = resp.status();
    let cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").to_string());
    let texto = String::from_utf8_lossy(&resp.into_body().collect().await.unwrap().to_bytes()).into_owned();
    Respuesta { estado, json: serde_json::from_str(&texto).unwrap_or(Value::Null), texto, cookie }
}

async fn sesion(app: &App) -> String {
    let r = pedir(app, "POST", "/api/login", Some(json!({ "usuario": "responsable", "clave": CLAVE })), Como::Anonimo).await;
    assert_eq!(r.estado, StatusCode::OK);
    r.cookie.expect("cookie de sesion")
}

async fn alerta_por_regla(app: &App, url: &str) -> i64 {
    let r = pedir(app, "POST", "/api/agent/dominio_bloqueado", Some(json!({ "url": url })), Como::Agente(TOKEN)).await;
    r.json["alerta_id"].as_i64().expect("alerta_id")
}

#[tokio::test]
async fn el_panel_exige_sesion() {
    let app = app();
    for ruta in ["/api/alertas", "/api/estado", "/api/config", "/api/solicitudes", "/api/uso_ia", "/api/evaluacion"] {
        assert_eq!(pedir(&app, "GET", ruta, None, Como::Anonimo).await.estado, StatusCode::UNAUTHORIZED, "{ruta}");
        assert_eq!(pedir(&app, "GET", ruta, None, Como::Panel("gsesion=inventada")).await.estado, StatusCode::UNAUTHORIZED, "{ruta}");
    }
    let mala = pedir(&app, "POST", "/api/login", Some(json!({ "usuario": "responsable", "clave": "otra-clave" })), Como::Anonimo).await;
    assert_eq!(mala.estado, StatusCode::UNAUTHORIZED);

    let cookie = sesion(&app).await;
    assert_eq!(pedir(&app, "GET", "/api/alertas", None, Como::Panel(&cookie)).await.estado, StatusCode::OK);
    pedir(&app, "POST", "/api/logout", None, Como::Panel(&cookie)).await;
    assert_eq!(pedir(&app, "GET", "/api/alertas", None, Como::Panel(&cookie)).await.estado, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn la_credencial_del_dispositivo_no_abre_el_panel_ni_al_reves() {
    let app = app();
    let cookie = sesion(&app).await;
    assert_eq!(pedir(&app, "GET", "/api/alertas", None, Como::Agente(TOKEN)).await.estado, StatusCode::UNAUTHORIZED);
    let sync = json!({ "idle_seg": 0, "mitm": true });
    assert_eq!(pedir(&app, "POST", "/api/agent/sync", Some(sync), Como::Panel(&cookie)).await.estado, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn una_credencial_revocada_deja_de_funcionar() {
    let app = app();
    let cookie = sesion(&app).await;
    let sync = || Some(json!({ "idle_seg": 0, "mitm": true }));
    assert_eq!(pedir(&app, "POST", "/api/agent/sync", sync(), Como::Anonimo).await.estado, StatusCode::UNAUTHORIZED);
    assert_eq!(pedir(&app, "POST", "/api/agent/sync", sync(), Como::Agente("otra-credencial")).await.estado, StatusCode::UNAUTHORIZED);
    assert_eq!(pedir(&app, "POST", "/api/agent/sync", sync(), Como::Agente(TOKEN)).await.estado, StatusCode::OK);

    pedir(&app, "POST", "/api/dispositivos/1/revocar", None, Como::Panel(&cookie)).await;
    assert_eq!(pedir(&app, "POST", "/api/agent/sync", sync(), Como::Agente(TOKEN)).await.estado, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn kids_solo_se_activa_con_un_menor_aprobado() {
    let app = app();
    let cookie = sesion(&app).await;
    let panel = || Como::Panel(&cookie);
    let a_kids = || Some(json!({ "perfil": "kids" }));

    let adulto = pedir(&app, "POST", "/api/dispositivos/1/kids", Some(json!({ "alias": "Adulto", "nacimiento": "1990-05-01" })), panel()).await;
    assert_eq!(adulto.json["kids_estado"], "rechazado");
    assert_eq!(pedir(&app, "POST", "/api/dispositivos/1/perfil", a_kids(), panel()).await.estado, StatusCode::FORBIDDEN);
    assert_eq!(pedir(&app, "POST", "/api/dispositivos/1/kids/revisar", Some(json!({ "aprobar": true })), panel()).await.estado, StatusCode::CONFLICT);

    let menor = pedir(&app, "POST", "/api/dispositivos/1/kids", Some(json!({ "alias": "Menor", "nacimiento": "2016-02-20" })), panel()).await;
    assert_eq!(menor.json["kids_estado"], "pendiente");
    assert_eq!(pedir(&app, "POST", "/api/dispositivos/1/perfil", a_kids(), panel()).await.estado, StatusCode::FORBIDDEN);

    pedir(&app, "POST", "/api/dispositivos/1/kids/revisar", Some(json!({ "aprobar": true })), panel()).await;
    assert_eq!(pedir(&app, "POST", "/api/dispositivos/1/perfil", a_kids(), panel()).await.estado, StatusCode::OK);

    let futuro = pedir(&app, "POST", "/api/dispositivos/1/kids", Some(json!({ "alias": "X", "nacimiento": "2999-01-01" })), panel()).await;
    assert_eq!(futuro.estado, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn la_cuenta_inicial_solo_se_crea_una_vez() {
    let app = app_con("");
    assert_eq!(pedir(&app, "GET", "/api/inicio", None, Como::Anonimo).await.json["requiere_cuenta"], true);

    let corta = pedir(&app, "POST", "/api/cuenta", Some(json!({ "usuario": "ana", "clave": "corta" })), Como::Anonimo).await;
    assert_eq!(corta.estado, StatusCode::BAD_REQUEST);

    let alta = pedir(&app, "POST", "/api/cuenta", Some(json!({ "usuario": "ana", "clave": "una-clave-larga" })), Como::Anonimo).await;
    assert_eq!(alta.estado, StatusCode::OK);
    let cookie = alta.cookie.expect("cookie de sesion");
    assert_eq!(pedir(&app, "GET", "/api/yo", None, Como::Panel(&cookie)).await.json["usuario"], "ana");

    let segunda = pedir(&app, "POST", "/api/cuenta", Some(json!({ "usuario": "intruso", "clave": "otra-clave-larga" })), Como::Anonimo).await;
    assert_eq!(segunda.estado, StatusCode::FORBIDDEN);
    assert_eq!(pedir(&app, "GET", "/api/inicio", None, Como::Anonimo).await.json["requiere_cuenta"], false);

    let cambio = json!({ "actual": "no-es-la-clave", "nueva": "nueva-clave-larga" });
    assert_eq!(pedir(&app, "POST", "/api/cuenta/clave", Some(cambio), Como::Panel(&cookie)).await.estado, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn la_alerta_senior_es_privada_hasta_que_se_comparte() {
    let app = app();
    let cookie = sesion(&app).await;
    pedir(&app, "POST", "/api/dispositivos/1/perfil", Some(json!({ "perfil": "senior" })), Como::Panel(&cookie)).await;
    pedir(&app, "POST", "/api/reglas", Some(json!({ "dominio": "tienda-rara.test", "accion": "bloquear" })), Como::Panel(&cookie)).await;
    let alerta = alerta_por_regla(&app, "http://tienda-rara.test/oferta?correo=persona@ejemplo.test").await;

    let antes = pedir(&app, "GET", "/api/alertas", None, Como::Panel(&cookie)).await;
    assert_eq!(antes.json["alertas"].as_array().unwrap().len(), 0);
    assert_eq!(antes.json["senior_no_compartidas"], 1);
    assert!(!antes.texto.contains("tienda-rara.test"));

    pedir(&app, "POST", "/api/agent/compartir", Some(json!({ "alerta_id": alerta, "compartir": true })), Como::Agente(TOKEN)).await;
    let despues = pedir(&app, "GET", "/api/alertas", None, Como::Panel(&cookie)).await;
    assert_eq!(despues.json["alertas"][0]["dominio"], "tienda-rara.test");
    assert!(!despues.texto.contains("persona@ejemplo.test"), "la query string no se guarda");

    pedir(&app, "POST", "/api/agent/compartir", Some(json!({ "alerta_id": alerta, "compartir": false })), Como::Agente(TOKEN)).await;
    assert_eq!(pedir(&app, "GET", "/api/alertas", None, Como::Panel(&cookie)).await.json["alertas"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn una_orden_queda_pendiente_hasta_que_el_agente_confirma() {
    let app = app();
    let cookie = sesion(&app).await;
    pedir(&app, "POST", "/api/reglas", Some(json!({ "dominio": "https://www.Juegos-Raros.test/inicio", "accion": "bloquear" })), Como::Panel(&cookie)).await;

    let ordenes = pedir(&app, "GET", "/api/ordenes", None, Como::Panel(&cookie)).await;
    assert_eq!(ordenes.json[0]["estado"], "pendiente");
    assert_eq!(ordenes.json[0]["detalle"], "juegos-raros.test");

    let sync = pedir(&app, "POST", "/api/agent/sync", Some(json!({ "idle_seg": 0, "mitm": true })), Como::Agente(TOKEN)).await;
    let id = sync.json["ordenes"][0]["id"].as_i64().unwrap();
    assert_eq!(sync.json["reglas"][0]["dominio"], "juegos-raros.test");
    assert_eq!(pedir(&app, "GET", "/api/ordenes", None, Como::Panel(&cookie)).await.json[0]["estado"], "pendiente");

    pedir(&app, "POST", "/api/agent/sync", Some(json!({ "idle_seg": 0, "mitm": true, "aplicadas": [id] })), Como::Agente(TOKEN)).await;
    assert_eq!(pedir(&app, "GET", "/api/ordenes", None, Como::Panel(&cookie)).await.json[0]["estado"], "aplicada");
}

#[tokio::test]
async fn aprobar_una_solicitud_crea_la_regla_de_permiso() {
    let app = app();
    let cookie = sesion(&app).await;
    let alerta = alerta_por_regla(&app, "http://enciclopedia.test/").await;
    let pedido = || Some(json!({ "alerta_id": alerta, "motivo": "Es para una tarea" }));

    let primera = pedir(&app, "POST", "/api/agent/solicitud", pedido(), Como::Agente(TOKEN)).await;
    assert_eq!(primera.json["estado"], "pendiente");
    let repetida = pedir(&app, "POST", "/api/agent/solicitud", pedido(), Como::Agente(TOKEN)).await;
    assert_eq!(repetida.json["id"], primera.json["id"]);

    let ajena = pedir(&app, "POST", "/api/agent/solicitud", Some(json!({ "alerta_id": 9999, "motivo": "x" })), Como::Agente(TOKEN)).await;
    assert_eq!(ajena.estado, StatusCode::NOT_FOUND);
    assert_eq!(pedir(&app, "GET", "/api/reglas", None, Como::Panel(&cookie)).await.json.as_array().unwrap().len(), 0);

    let id = primera.json["id"].as_i64().unwrap();
    pedir(&app, "POST", &format!("/api/solicitudes/{id}/resolver"), Some(json!({ "aprobar": true })), Como::Panel(&cookie)).await;
    let reglas = pedir(&app, "GET", "/api/reglas", None, Como::Panel(&cookie)).await;
    assert_eq!(reglas.json[0]["dominio"], "enciclopedia.test");
    assert_eq!(reglas.json[0]["accion"], "permitir");
}

#[tokio::test]
async fn sin_ia_disponible_la_pagina_queda_no_evaluada() {
    let app = app();
    let pagina = json!({ "url": "http://pagina-nueva.test/", "titulo": "Hola", "texto": "Texto de una página cualquiera." });
    let r = pedir(&app, "POST", "/api/agent/evaluar", Some(pagina), Como::Agente(TOKEN)).await;
    assert_eq!(r.json["evaluado"], false);
    assert_eq!(r.json["accion"], "permitir");
    assert_eq!(r.json["motivo"], "sin_clave");
}

#[tokio::test]
async fn las_claves_de_ia_no_salen_por_la_api() {
    let app = app();
    let cookie = sesion(&app).await;
    let secreto = "sk-clave-secreta-de-prueba";
    let guardado = pedir(&app, "POST", "/api/proveedores/openai", Some(json!({ "clave": secreto, "modelo": "modelo-de-prueba" })), Como::Panel(&cookie)).await;
    assert_eq!(guardado.estado, StatusCode::OK);

    let estado = pedir(&app, "GET", "/api/estado", None, Como::Panel(&cookie)).await;
    let openai = estado.json["proveedores"].as_array().unwrap().iter().find(|p| p["nombre"] == "openai").unwrap().clone();
    assert_eq!(openai["configurado"], true);
    assert_eq!(openai["modelo"], "modelo-de-prueba");
    for ruta in ["/api/estado", "/api/config", "/api/uso_ia", "/api/evaluacion"] {
        assert!(!pedir(&app, "GET", ruta, None, Como::Panel(&cookie)).await.texto.contains(secreto), "{ruta}");
    }
    let anonimo = pedir(&app, "POST", "/api/proveedores/openai", Some(json!({ "clave": "otra" })), Como::Anonimo).await;
    assert_eq!(anonimo.estado, StatusCode::UNAUTHORIZED);
}

async fn enlace(app: &App, cookie: &str) -> Respuesta {
    pedir(app, "POST", "/api/enlace", None, Como::Panel(cookie)).await
}

fn codigo_de(r: &Respuesta) -> String {
    r.json["url"].as_str().expect("url").rsplit('/').next().unwrap().to_string()
}

async fn vincular(app: &App, codigo: &str, nombre: &str) -> Respuesta {
    pedir(app, "POST", "/api/agent/vincular", Some(json!({ "codigo": codigo, "nombre": nombre })), Como::Anonimo).await
}

async fn abrir_red(app: &App) {
    instalacion::activar_en(app, "127.0.0.1:0".parse().unwrap()).await.unwrap();
}

#[tokio::test]
async fn un_enlace_de_la_cuenta_vincula_varios_equipos_hasta_el_tope_del_plan() {
    let app = app();
    let cookie = sesion(&app).await;
    assert_eq!(pedir(&app, "POST", "/api/enlace", None, Como::Anonimo).await.estado, StatusCode::UNAUTHORIZED);
    assert_eq!(enlace(&app, &cookie).await.estado, StatusCode::CONFLICT, "sin direccion alcanzable no hay enlaces");

    abrir_red(&app).await;
    let creado = enlace(&app, &cookie).await;
    assert_eq!(creado.estado, StatusCode::OK);
    assert!(creado.json["url"].as_str().unwrap().starts_with("http://127.0.0.1:"));
    let codigo = codigo_de(&creado);

    let pagina = pedir(&app, "GET", &format!("/instalar/{codigo}"), None, Como::Anonimo).await;
    assert_eq!(pagina.estado, StatusCode::OK);
    assert!(pagina.texto.contains("Descargar Guardian") && pagina.texto.contains("verá este equipo en su panel"));
    let estado = pedir(&app, "GET", "/api/estado", None, Como::Panel(&cookie)).await;
    assert_eq!(estado.json["enlace"]["usos"], 0);
    assert!(!estado.texto.contains(&codigo), "el codigo no vuelve a salir por la API");

    let primero = vincular(&app, &codigo, "PORTATIL-ANA").await;
    assert_eq!(primero.estado, StatusCode::OK);
    assert_eq!(primero.json["nombre"], "PORTATIL-ANA");
    let credencial = primero.json["credencial"].as_str().unwrap().to_string();
    let sync = Some(json!({ "idle_seg": 0, "mitm": true }));
    assert_eq!(pedir(&app, "POST", "/api/agent/sync", sync, Como::Agente(&credencial)).await.estado, StatusCode::OK);

    let segundo = vincular(&app, &codigo, "PORTATIL-ANA").await;
    assert_eq!(segundo.json["nombre"], "PORTATIL-ANA (2)");
    assert_ne!(segundo.json["credencial"], primero.json["credencial"]);

    let estado = pedir(&app, "GET", "/api/estado", None, Como::Panel(&cookie)).await;
    assert_eq!(estado.json["enlace"]["usos"], 2);
    assert_eq!(estado.json["licencia"]["usados"], 3);
    assert_eq!(estado.json["dispositivos"][1]["perfil"], "senior", "un equipo nuevo no empieza supervisado como menor");
    assert_eq!(vincular(&app, &codigo, "TERCERO").await.estado, StatusCode::CONFLICT, "el plan tiene 3 cupos");
    assert_eq!(vincular(&app, &"0".repeat(64), "INTRUSO").await.estado, StatusCode::GONE);
}

#[tokio::test]
async fn un_enlace_vencido_reemplazado_o_anulado_no_vincula() {
    let app = app();
    let cookie = sesion(&app).await;
    abrir_red(&app).await;

    let vencido = codigo_de(&enlace(&app, &cookie).await);
    app.db.lock().unwrap().execute("UPDATE enlaces_cuenta SET expira = 1", []).unwrap();
    assert_eq!(vincular(&app, &vencido, "TARDE").await.estado, StatusCode::GONE);
    assert_eq!(pedir(&app, "GET", &format!("/instalar/{vencido}"), None, Como::Anonimo).await.estado, StatusCode::GONE);
    assert!(pedir(&app, "GET", "/api/estado", None, Como::Panel(&cookie)).await.json["enlace"].is_null());

    let anterior = codigo_de(&enlace(&app, &cookie).await);
    let actual = codigo_de(&enlace(&app, &cookie).await);
    assert_eq!(vincular(&app, &anterior, "VIEJO").await.estado, StatusCode::GONE, "crear otro enlace anula el anterior");

    assert_eq!(pedir(&app, "DELETE", "/api/enlace", None, Como::Anonimo).await.estado, StatusCode::UNAUTHORIZED);
    assert_eq!(pedir(&app, "DELETE", "/api/enlace", None, Como::Panel(&cookie)).await.estado, StatusCode::OK);
    assert_eq!(vincular(&app, &actual, "ANULADO").await.estado, StatusCode::GONE);
    assert_eq!(pedir(&app, "GET", "/api/estado", None, Como::Panel(&cookie)).await.json["licencia"]["usados"], 1);
}

#[tokio::test]
async fn con_direccion_publica_el_enlace_sale_por_el_dominio() {
    let app = app();
    let cookie = sesion(&app).await;
    let guardar = |v: &str| pedir(&app, "POST", "/api/config", Some(json!({ "direccion_publica": v })), Como::Panel(&cookie));
    assert_eq!(guardar("http://guardian.ejemplo.com").await.estado, StatusCode::BAD_REQUEST, "por internet solo HTTPS");
    assert_eq!(guardar("https://guardian.ejemplo.com/").await.estado, StatusCode::OK);

    let creado = enlace(&app, &cookie).await;
    assert_eq!(creado.estado, StatusCode::OK);
    assert!(creado.json["url"].as_str().unwrap().starts_with("https://guardian.ejemplo.com/instalar/"));
    assert_eq!(pedir(&app, "GET", "/api/estado", None, Como::Panel(&cookie)).await.json["red"]["publica"], "https://guardian.ejemplo.com");
}

#[tokio::test]
async fn hacia_la_red_local_no_sale_el_panel() {
    let app = app();
    let cookie = sesion(&app).await;
    let red = || guardian_server::rutas_red(app.clone());
    for ruta in ["/", "/app.js", "/api/estado", "/api/alertas", "/api/config"] {
        assert_eq!(pedir_a(red(), "GET", ruta, None, Como::Panel(&cookie)).await.estado, StatusCode::NOT_FOUND, "{ruta}");
    }
    let login = Some(json!({ "usuario": "responsable", "clave": CLAVE }));
    assert_eq!(pedir_a(red(), "POST", "/api/login", login, Como::Anonimo).await.estado, StatusCode::NOT_FOUND);
    assert_eq!(pedir_a(red(), "POST", "/api/enlace", None, Como::Panel(&cookie)).await.estado, StatusCode::NOT_FOUND);

    let sync = Some(json!({ "idle_seg": 0, "mitm": true }));
    assert_eq!(pedir_a(red(), "POST", "/api/agent/sync", sync, Como::Agente(TOKEN)).await.estado, StatusCode::OK);
    for ruta in ["/__sitios", "/__sitios/", "/__sitios/juego?x=1"] {
        assert_eq!(pedir_a(red(), "GET", ruta, None, Como::Anonimo).await.estado, StatusCode::OK, "{ruta}");
    }
}

#[tokio::test]
async fn el_bloqueo_de_sesion_corta_la_actividad_sin_esperar_el_umbral() {
    let app = app();
    let c = app.db.lock().unwrap();
    let t0 = 1_800_000_000;
    let registrar = |t: i64, idle: i64, bloqueada: bool| guardian_server::agent_api::registrar_actividad(&c, 1, t, idle, bloqueada).unwrap();
    for paso in 0..=20 {
        registrar(t0 + paso * 3, 0, false);
    }
    registrar(t0 + 63, 1, true);
    registrar(t0 + 66, 4, true);
    registrar(t0 + 69, 0, false);

    let tramos = db::consulta(&c, "SELECT inicio - ?1 AS desde, fin - ?1 AS hasta, estado FROM intervalos ORDER BY inicio", &[&t0]).unwrap();
    let resumen: Vec<String> = tramos.iter().map(|x| format!("{}-{} {}", x["desde"], x["hasta"], x["estado"].as_str().unwrap())).collect();
    assert_eq!(resumen, ["0-63 activo", "63-69 inactivo", "69-69 activo"]);
}

#[tokio::test]
async fn la_inactividad_empieza_cuando_cesa_la_entrada() {
    let app = app();
    let c = app.db.lock().unwrap();
    let t0 = 1_800_000_000;
    let registrar = |t: i64, idle: i64| guardian_server::agent_api::registrar_actividad(&c, 1, t, idle, false).unwrap();
    for paso in 0..=10 {
        registrar(t0 + paso * 3, 0);
    }
    for paso in 11..=50 {
        registrar(t0 + paso * 3, (paso - 10) * 3);
    }
    let tramos = db::consulta(&c, "SELECT inicio - ?1 AS desde, fin - ?1 AS hasta, estado FROM intervalos ORDER BY inicio", &[&t0]).unwrap();
    assert_eq!(tramos[0]["estado"], "activo");
    assert_eq!(tramos[0]["hasta"], 30, "la actividad termina en el ultimo evento de entrada");
    assert_eq!(tramos[1]["estado"], "inactivo");
    assert_eq!(tramos[1]["desde"], 30);
}
