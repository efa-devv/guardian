pub mod agent_api;
pub mod ai;
pub mod auth;
pub mod bienestar;
pub mod db;
pub mod demo;
pub mod evaluacion;
pub mod instalacion;
pub mod panel_api;
pub mod recursos;
pub mod reputacion;
pub mod util;

use axum::routing::any;
use axum::Router;
use guardian_comun::env_o;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct App {
    pub db: db::Db,
    pub ia: Arc<ai::Motor>,
    pub evaluacion: Arc<evaluacion::Progreso>,
    pub red: Arc<instalacion::Red>,
}

impl App {
    pub fn nueva(db: db::Db, ia: ai::Motor) -> rusqlite::Result<Self> {
        ai::aplicar_configuracion(&ia, &db.lock().unwrap())?;
        Ok(App { db, ia: Arc::new(ia), evaluacion: Arc::default(), red: Arc::default() })
    }
}

fn rutas_de_equipos() -> Router<App> {
    Router::new()
        .nest("/api/agent", agent_api::rutas())
        .merge(instalacion::rutas())
        .route(demo::RUTA, any(demo::pagina))
        .route(&format!("{}/", demo::RUTA), any(demo::pagina))
        .route(&format!("{}/{{*resto}}", demo::RUTA), any(demo::pagina))
}

pub fn rutas(app: App) -> Router {
    rutas_de_equipos().nest("/api", panel_api::rutas()).fallback(recursos::panel).with_state(app)
}

/// Lo que se ofrece a otros equipos de la red: sin panel ni API del responsable.
pub fn rutas_red(app: App) -> Router {
    rutas_de_equipos().with_state(app)
}

pub async fn ejecutar(raiz: &Path) -> anyhow::Result<()> {
    let ruta_db = raiz.join(env_o("GUARDIAN_DB", "data/guardian.db"));
    let app = App::nueva(
        db::abrir(&ruta_db.to_string_lossy(), &db::Semilla::desde_entorno())?,
        ai::Motor::desde_entorno(),
    )?;

    for p in app.ia.proveedores() {
        let estado = if p.configurado { "configurado" } else { "sin clave o modelo" };
        println!("[servidor] IA {}: {estado} {}", p.nombre, p.modelo);
    }

    let db_retencion = app.db.clone();
    tokio::spawn(async move {
        loop {
            if let Err(e) = db::aplicar_retencion(&db_retencion.lock().unwrap()) {
                eprintln!("[servidor] retencion: {e}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });

    tokio::spawn(reputacion::mantener(app.db.clone()));

    let red_local = db::cfg(&app.db.lock().unwrap(), "red_local") == "1";
    if red_local {
        if let Err(e) = instalacion::activar(&app).await {
            eprintln!("[servidor] no se pudo abrir la red local: {e}");
        }
    }

    let app_tunel = app.clone();
    tokio::spawn(async move {
        if let Err(e) = instalacion::servir_tunel(app_tunel).await {
            eprintln!("[servidor] no se pudo abrir la puerta para equipos remotos: {e}");
        }
    });

    let dir = env_o("GUARDIAN_SERVER_ADDR", "127.0.0.1:8787");
    let escucha = tokio::net::TcpListener::bind(&dir).await?;
    println!("[servidor] panel en http://{dir}");
    axum::serve(escucha, rutas(app)).await?;
    Ok(())
}
