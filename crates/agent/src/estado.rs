use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::Cfg;

const CADA: Duration = Duration::from_secs(3);
const PASE_VIGENTE: Duration = Duration::from_secs(600);
const AVISOS_MAX: usize = 5;

#[derive(Deserialize, Clone)]
pub struct Favorito {
    pub id: i64,
    pub titulo: String,
    pub url: String,
}

#[derive(Default)]
pub struct Vivo {
    pub perfil: String,
    pub reglas: HashMap<String, String>,
    pub no_inspeccionar: Vec<String>,
    pub favoritos: Vec<Favorito>,
    pub avisos: Vec<String>,
    pub servidor_ok: bool,
}

pub struct Estado {
    pub cfg: Cfg,
    pub http: reqwest::Client,
    pub vivo: RwLock<Vivo>,
    pases: Mutex<HashMap<String, (String, Instant)>>,
    permitidas: Mutex<HashMap<String, Instant>>,
    paginas: Mutex<HashMap<String, (String, Instant)>>,
    contador: AtomicU64,
}

#[derive(Deserialize)]
struct Orden {
    id: i64,
    tipo: String,
    detalle: String,
}

#[derive(Deserialize)]
struct Regla {
    dominio: String,
    accion: String,
}

#[derive(Deserialize)]
struct SyncResp {
    perfil: String,
    reglas: Vec<Regla>,
    ordenes: Vec<Orden>,
    favoritos: Vec<Favorito>,
    no_inspeccionar: Vec<String>,
}

fn coincide(host: &str, dominio: &str) -> bool {
    host == dominio || host.strip_suffix(dominio).is_some_and(|resto| resto.ends_with('.'))
}

impl Estado {
    pub fn nuevo(cfg: Cfg) -> anyhow::Result<Self> {
        Ok(Estado {
            // Sin proxy: el agente no debe enrutar sus propias llamadas a traves de si mismo.
            http: reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(35)).build()?,
            cfg,
            vivo: RwLock::new(Vivo::default()),
            pases: Mutex::new(HashMap::new()),
            permitidas: Mutex::new(HashMap::new()),
            paginas: Mutex::new(HashMap::new()),
            contador: AtomicU64::new(0),
        })
    }

    pub fn perfil(&self) -> String {
        self.vivo.read().unwrap().perfil.clone()
    }

    pub fn regla(&self, host: &str) -> Option<String> {
        let vivo = self.vivo.read().unwrap();
        // Gana la regla mas especifica: sub.ejemplo.com antes que ejemplo.com.
        vivo.reglas
            .iter()
            .filter(|(dominio, _)| coincide(host, dominio))
            .max_by_key(|(dominio, _)| dominio.len())
            .map(|(_, accion)| accion.clone())
    }

    pub fn sin_inspeccion(&self, host: &str) -> bool {
        self.vivo.read().unwrap().no_inspeccionar.iter().any(|d| coincide(host, d))
    }

    fn token(&self, semilla: &str) -> String {
        let n = self.contador.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        // Impredecible para una pagina web: depende de la credencial secreta del dispositivo.
        format!("{:x}", Sha256::digest(format!("{}|{n}|{nanos}|{semilla}", self.cfg.token)))
    }

    pub fn guardar_pagina(&self, html: String) -> String {
        let token = self.token("pagina");
        let mut paginas = self.paginas.lock().unwrap();
        paginas.retain(|_, (_, t)| t.elapsed() < PASE_VIGENTE);
        paginas.insert(token.clone(), (html, Instant::now()));
        token
    }

    pub fn pagina_guardada(&self, token: &str) -> Option<String> {
        self.paginas.lock().unwrap().get(token).filter(|(_, t)| t.elapsed() < PASE_VIGENTE).map(|(html, _)| html.clone())
    }

    pub fn crear_pase(&self, url: &str) -> String {
        let token = self.token(url);
        let mut pases = self.pases.lock().unwrap();
        pases.retain(|_, (_, t)| t.elapsed() < PASE_VIGENTE);
        pases.insert(token.clone(), (url.to_string(), Instant::now()));
        token
    }

    pub fn usar_pase(&self, token: &str) -> Option<String> {
        let (url, creado) = self.pases.lock().unwrap().remove(token)?;
        if creado.elapsed() >= PASE_VIGENTE {
            return None;
        }
        self.permitidas.lock().unwrap().insert(url.clone(), Instant::now());
        Some(url)
    }

    pub fn permitida_una_vez(&self, url: &str) -> bool {
        let mut permitidas = self.permitidas.lock().unwrap();
        permitidas.retain(|_, t| t.elapsed() < PASE_VIGENTE);
        permitidas.contains_key(url)
    }

    pub async fn api(&self, metodo: reqwest::Method, ruta: &str, cuerpo: Option<Value>) -> Option<Value> {
        let mut req = self
            .http
            .request(metodo, format!("{}/api/agent{ruta}", self.cfg.servidor))
            .bearer_auth(&self.cfg.token);
        if let Some(c) = cuerpo {
            req = req.json(&c);
        }
        let resp = req.send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.json().await.ok()
    }
}

pub async fn sincronizar(e: Arc<Estado>) {
    let mut aplicadas: Vec<i64> = Vec::new();
    let mut avisos_vistos: Vec<i64> = Vec::new();
    let mut conectado = false;
    loop {
        let muestra = crate::actividad::muestra();
        let cuerpo = json!({
            "idle_seg": muestra.as_ref().map(|m| m.inactivo_seg),
            "bloqueada": muestra.is_some_and(|m| m.bloqueada),
            "mitm": e.cfg.mitm,
            "aplicadas": aplicadas,
        });
        let resp = e
            .api(reqwest::Method::POST, "/sync", Some(cuerpo))
            .await
            .and_then(|v| serde_json::from_value::<SyncResp>(v).ok());
        match resp {
            Some(r) => {
                if !conectado {
                    println!("[agente] conectado al servidor, perfil: {}", r.perfil);
                }
                conectado = true;
                let mut vivo = e.vivo.write().unwrap();
                vivo.perfil = r.perfil;
                vivo.reglas = r.reglas.into_iter().map(|x| (x.dominio, x.accion)).collect();
                vivo.no_inspeccionar = r.no_inspeccionar;
                vivo.favoritos = r.favoritos;
                vivo.servidor_ok = true;
                for o in &r.ordenes {
                    if o.tipo == "aviso" && !avisos_vistos.contains(&o.id) {
                        avisos_vistos.push(o.id);
                        vivo.avisos.insert(0, o.detalle.clone());
                        vivo.avisos.truncate(AVISOS_MAX);
                    }
                }
                // Las reglas de esta misma respuesta ya estan cargadas: la orden se confirma en el siguiente ciclo.
                aplicadas = r.ordenes.iter().map(|o| o.id).collect();
            }
            None => {
                if conectado {
                    eprintln!("[agente] sin conexion con el servidor; se mantienen las reglas cargadas");
                }
                conectado = false;
                e.vivo.write().unwrap().servidor_ok = false;
            }
        }
        tokio::time::sleep(CADA).await;
    }
}

#[cfg(test)]
mod tests {
    use super::coincide;

    #[test]
    fn una_regla_cubre_el_dominio_y_sus_subdominios() {
        assert!(coincide("ejemplo.com", "ejemplo.com"));
        assert!(coincide("juegos.ejemplo.com", "ejemplo.com"));
        assert!(!coincide("noejemplo.com", "ejemplo.com"));
        assert!(!coincide("ejemplo.com.estafa.test", "ejemplo.com"));
    }
}
