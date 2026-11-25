mod actividad;
mod ca;
mod estado;
mod local;
mod paginas;
mod proxy;
mod texto;
mod vigia;

use guardian_comun::env_o;
use hudsucker::rustls::crypto::aws_lc_rs;
use hudsucker::Proxy;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Cfg {
    pub proxy: SocketAddr,
    pub servidor: String,
    pub token: String,
    pub mitm: bool,
}

pub fn carpeta_ca(raiz: &Path) -> PathBuf {
    raiz.join("data").join("ca")
}

pub async fn ejecutar(raiz: &Path) -> anyhow::Result<()> {
    let cfg = Cfg {
        proxy: env_o("GUARDIAN_PROXY_ADDR", "127.0.0.1:8899").parse()?,
        servidor: env_o("GUARDIAN_SERVER_URL", "http://127.0.0.1:8787").trim_end_matches('/').to_string(),
        token: env_o("GUARDIAN_DEVICE_TOKEN", ""),
        mitm: env_o("GUARDIAN_MITM", "1") == "1",
    };
    anyhow::ensure!(!cfg.token.is_empty(), "Falta GUARDIAN_DEVICE_TOKEN en .env");

    let autoridad = ca::cargar_o_crear(&carpeta_ca(raiz))?;
    let dir = cfg.proxy;
    let mitm = cfg.mitm;
    let estado = Arc::new(estado::Estado::nuevo(cfg)?);
    tokio::spawn(estado::sincronizar(estado.clone()));

    let proxy = Proxy::builder()
        .with_addr(dir)
        .with_ca(autoridad)
        .with_rustls_connector(aws_lc_rs::default_provider())
        .with_http_handler(proxy::Guardian::nuevo(estado))
        .with_graceful_shutdown(async {
            tokio::signal::ctrl_c().await.ok();
        })
        .build()?;

    println!("[agente] proxy en http://{dir} (HTTPS: {})", if mitm { "inspeccion con CA local" } else { "solo dominio" });
    proxy.start().await?;
    Ok(())
}
