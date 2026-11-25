use rusqlite::{params, Connection};
use std::time::Duration;

use crate::db::{ahora, Db};

pub const FUENTE: &str = "OpenPhish";
const URL_LISTA: &str = "https://openphish.com/feed.txt";
const CADA: Duration = Duration::from_secs(3600);
const VIGENCIA_SEG: i64 = 7 * 86_400;
const LISTA_MAX: usize = 20_000;

/// "https://Sitio.com/ruta/?x=1" -> ("sitio.com", "sitio.com/ruta")
fn normalizar(url: &str) -> Option<(String, String)> {
    let sin_esquema = url.trim().split_once("://").map(|x| x.1)?;
    let sin_parametros = sin_esquema.split(['?', '#']).next()?;
    let (host, ruta) = sin_parametros.split_once('/').unwrap_or((sin_parametros, ""));
    let host = host.split(':').next()?.to_lowercase();
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    let prefijo = format!("{host}/{}", ruta.trim_end_matches('/'));
    Some((host, prefijo.trim_end_matches('/').to_string()))
}

pub fn guardar(c: &Connection, lista: &str) -> rusqlite::Result<usize> {
    let t = ahora();
    let mut guardadas = 0;
    for (host, prefijo) in lista.lines().take(LISTA_MAX).filter_map(normalizar) {
        guardadas += c.execute(
            "INSERT INTO phishing (prefijo, host, visto) VALUES (?1, ?2, ?3)
             ON CONFLICT(prefijo) DO UPDATE SET visto = ?3",
            params![prefijo, host, t],
        )?;
    }
    c.execute("DELETE FROM phishing WHERE visto < ?1", params![t - VIGENCIA_SEG])?;
    Ok(guardadas)
}

/// La lista trae direcciones completas: se compara por dominio y por ruta, porque muchas
/// viven en servicios compartidos legitimos y bloquear el dominio entero seria un error.
pub fn coincide(c: &Connection, url: &str) -> rusqlite::Result<bool> {
    let Some((host, direccion)) = normalizar(url) else { return Ok(false) };
    let mut st = c.prepare("SELECT prefijo FROM phishing WHERE host = ?1")?;
    let prefijos = st.query_map(params![host], |r| r.get::<_, String>(0))?;
    for prefijo in prefijos {
        let prefijo = prefijo?;
        if direccion == prefijo || direccion.starts_with(&format!("{prefijo}/")) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub async fn mantener(db: Db) {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build().expect("cliente HTTP");
    loop {
        let activa = crate::db::cfg(&db.lock().unwrap(), "lista_phishing") != "0";
        if activa {
            match http.get(URL_LISTA).send().await.and_then(|r| r.error_for_status()) {
                Ok(r) => match r.text().await {
                    Ok(lista) => match guardar(&db.lock().unwrap(), &lista) {
                        Ok(n) => println!("[servidor] lista de phishing {FUENTE}: {n} direcciones"),
                        Err(e) => eprintln!("[servidor] lista de phishing: {e}"),
                    },
                    Err(e) => eprintln!("[servidor] lista de phishing: {e}"),
                },
                Err(e) => eprintln!("[servidor] no se pudo descargar la lista de phishing: {e}"),
            }
        }
        tokio::time::sleep(CADA).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_por_dominio_y_ruta() {
        let db = crate::db::abrir(
            ":memory:",
            &crate::db::Semilla { token_dispositivo: "credencial-de-prueba-0123".into(), ..Default::default() },
        )
        .unwrap();
        let c = db.lock().unwrap();
        guardar(&c, "https://Banco-Falso.example/login/\nhttps://formularios.example/f/abc123?x=1\nno es una url\n").unwrap();

        assert!(coincide(&c, "https://banco-falso.example/login").unwrap());
        assert!(coincide(&c, "http://banco-falso.example/login/paso2?token=1").unwrap());
        assert!(!coincide(&c, "https://banco-falso.example/otra").unwrap());
        assert!(coincide(&c, "https://formularios.example/f/abc123").unwrap());
        assert!(!coincide(&c, "https://formularios.example/f/abc1234").unwrap(), "otro formulario del mismo servicio");
        assert!(!coincide(&c, "https://formularios.example/").unwrap());
    }
}
