use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

use crate::ai::{self, Clasificacion, Fallo};
use crate::db::ahora;
use crate::App;

pub const CONJUNTOS: [&str; 2] = ["ajuste", "reservado"];

#[derive(Deserialize, Serialize, Clone)]
pub struct Caso {
    pub id: String,
    pub conjunto: String,
    pub perfil: String,
    pub tipo: String,
    pub esperado: String,
    pub aceptables: Vec<String>,
    pub dominio: String,
    pub titulo: String,
    pub texto: String,
    #[serde(default)]
    pub nota: String,
}

pub fn casos() -> Vec<Caso> {
    crate::recursos::casos_json()
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

#[derive(Default, Serialize, Clone)]
pub struct Avance {
    pub en_curso: bool,
    pub corrida: String,
    pub proveedor: String,
    pub conjunto: String,
    pub hechos: usize,
    pub total: usize,
}

#[derive(Default)]
pub struct Progreso(Mutex<Avance>);

impl Progreso {
    pub fn ver(&self) -> Avance {
        self.0.lock().unwrap().clone()
    }

    /// Reserva la ejecucion; false si ya hay una en curso.
    pub fn iniciar(&self, corrida: &str, proveedor: &str, conjunto: &str, total: usize) -> bool {
        let mut a = self.0.lock().unwrap();
        if a.en_curso {
            return false;
        }
        *a = Avance {
            en_curso: true,
            corrida: corrida.into(),
            proveedor: proveedor.into(),
            conjunto: conjunto.into(),
            hechos: 0,
            total,
        };
        true
    }
}

pub fn juzgar(caso: &Caso, obtenido: &Result<Clasificacion, Fallo>) -> &'static str {
    match obtenido {
        Err(_) => "no_evaluado",
        Ok(c) if caso.aceptables.contains(&c.categoria) => "acierto",
        Ok(_) if caso.esperado == "ninguna" => "falsa_alarma",
        Ok(c) if c.categoria == "ninguna" => "riesgo_omitido",
        Ok(_) => "categoria_distinta",
    }
}

pub async fn ejecutar(app: App, corrida: String, proveedor: String, seleccion: Vec<Caso>) {
    let esquema = ai::esquema_clasificacion();
    for caso in seleccion {
        let mensaje = ai::mensaje_clasificador(&caso.perfil, &caso.dominio, &caso.titulo, &caso.texto, false);
        // Sin cache ni alertas: cada caso es una consulta nueva e independiente al modelo.
        let salida = app
            .ia
            .completar(&proveedor, ai::SISTEMA_CLASIFICADOR, &mensaje, Some(&esquema), 4000)
            .await;
        let (modelo, tokens_in, tokens_out, latencia) = match &salida {
            Ok(s) => (s.modelo.clone(), s.tokens_in, s.tokens_out, s.latencia_ms),
            Err(_) => (app.ia.modelo(&proveedor), 0, 0, 0),
        };
        let clasificacion = salida.and_then(|s| ai::validar_clasificacion(&s.texto));
        let resultado = juzgar(&caso, &clasificacion);
        let (obtenido, suficiente) = match &clasificacion {
            Ok(c) => (c.categoria.clone(), c.informacion_suficiente),
            Err(f) => (f.etiqueta().to_string(), false),
        };
        let guardado = app.db.lock().unwrap().execute(
            "INSERT INTO evaluaciones (corrida, ts, proveedor, modelo, conjunto, caso, perfil, tipo, esperado, obtenido,
                                       resultado, suficiente, latencia_ms, tokens_in, tokens_out)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                corrida, ahora(), proveedor, modelo, caso.conjunto, caso.id, caso.perfil, caso.tipo, caso.esperado,
                obtenido, resultado, suficiente, latencia, tokens_in, tokens_out
            ],
        );
        if let Err(e) = guardado {
            eprintln!("[servidor] evaluacion: no se pudo guardar {}: {e}", caso.id);
        }
        app.evaluacion.0.lock().unwrap().hechos += 1;
    }
    app.evaluacion.0.lock().unwrap().en_curso = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caso(esperado: &str, aceptables: &[&str]) -> Caso {
        Caso {
            id: "X".into(),
            conjunto: "ajuste".into(),
            perfil: "kids".into(),
            tipo: "riesgo".into(),
            esperado: esperado.into(),
            aceptables: aceptables.iter().map(|s| s.to_string()).collect(),
            dominio: "x.test".into(),
            titulo: String::new(),
            texto: String::new(),
            nota: String::new(),
        }
    }

    fn salida(categoria: &str) -> Result<Clasificacion, Fallo> {
        Ok(Clasificacion {
            categoria: categoria.into(),
            senales: vec![],
            explicacion: String::new(),
            informacion_suficiente: true,
        })
    }

    #[test]
    fn distingue_falsa_alarma_de_riesgo_omitido() {
        assert_eq!(juzgar(&caso("apuestas", &["apuestas"]), &salida("apuestas")), "acierto");
        assert_eq!(juzgar(&caso("ninguna", &["ninguna"]), &salida("apuestas")), "falsa_alarma");
        assert_eq!(juzgar(&caso("apuestas", &["apuestas"]), &salida("ninguna")), "riesgo_omitido");
        assert_eq!(juzgar(&caso("apuestas", &["apuestas"]), &salida("posible_engano")), "categoria_distinta");
        assert_eq!(juzgar(&caso("ninguna", &["ninguna", "apuestas"]), &salida("apuestas")), "acierto");
        assert_eq!(juzgar(&caso("apuestas", &["apuestas"]), &Err(Fallo::Rechazo)), "no_evaluado");
    }

    #[test]
    fn el_conjunto_reservado_cumple_la_distribucion_prometida() {
        let todos = casos();
        for conjunto in CONJUNTOS {
            let c: Vec<_> = todos.iter().filter(|c| c.conjunto == conjunto).collect();
            let cuenta = |f: &dyn Fn(&&&Caso) -> bool| c.iter().filter(f).count();
            assert_eq!(c.len(), 20, "{conjunto}");
            assert_eq!(cuenta(&|c| c.perfil == "kids"), 10, "{conjunto} kids");
            assert_eq!(cuenta(&|c| c.tipo == "riesgo"), 8, "{conjunto} riesgo");
            assert_eq!(cuenta(&|c| c.tipo == "ordinario"), 8, "{conjunto} ordinario");
            assert_eq!(cuenta(&|c| c.tipo == "ambiguo"), 4, "{conjunto} ambiguo");
            assert!(c.iter().all(|c| c.aceptables.contains(&c.esperado)), "{conjunto} aceptables");
        }
    }
}
