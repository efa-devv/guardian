use chrono::{Datelike, Days, Local, NaiveDate, TimeZone};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

use crate::db::{ahora, cfg_i64};

const DIAS_ES: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];

struct Intervalo {
    inicio: i64,
    fin: i64,
    activo: bool,
    demo: bool,
}

fn inicio_del_dia(fecha: NaiveDate) -> i64 {
    let medianoche = fecha.and_hms_opt(0, 0, 0).unwrap();
    Local.from_local_datetime(&medianoche).earliest().map(|d| d.timestamp()).unwrap_or(0)
}

fn solape(i: &Intervalo, desde: i64, hasta: i64) -> i64 {
    (i.fin.min(hasta) - i.inicio.max(desde)).max(0)
}

fn minutos(seg: i64) -> i64 {
    (seg + 30) / 60
}

pub fn resumen(c: &Connection, disp: i64) -> rusqlite::Result<Value> {
    let t = ahora();
    let hoy = Local::now().date_naive();
    let desde = inicio_del_dia(hoy - Days::new(6));

    let intervalos: Vec<Intervalo> = {
        let mut st = c.prepare(
            "SELECT inicio, fin, estado, origen FROM intervalos
             WHERE dispositivo_id = ?1 AND fin >= ?2 ORDER BY inicio",
        )?;
        let filas = st.query_map(params![disp, desde], |r| {
            Ok(Intervalo {
                inicio: r.get(0)?,
                fin: r.get(1)?,
                activo: r.get::<_, String>(2)? == "activo",
                demo: r.get::<_, String>(3)? == "demo",
            })
        })?;
        filas.collect::<rusqlite::Result<_>>()?
    };

    let semana: Vec<Value> = (0..7u64)
        .rev()
        .map(|atras| {
            let fecha = hoy - Days::new(atras);
            let (a, b) = (inicio_del_dia(fecha), inicio_del_dia(fecha + Days::new(1)));
            let del_dia = || intervalos.iter().filter(move |i| solape(i, a, b) > 0);
            let activo: i64 = del_dia().filter(|i| i.activo).map(|i| solape(i, a, b)).sum();
            let origen = match (del_dia().count(), del_dia().any(|i| i.demo)) {
                (0, _) => "sin_datos",
                (_, true) => "demo",
                _ => "medido",
            };
            json!({
                "fecha": fecha.to_string(),
                "dia": DIAS_ES[fecha.weekday().num_days_from_monday() as usize],
                "activo_seg": activo,
                "origen": origen,
            })
        })
        .collect();

    let (a, b) = (inicio_del_dia(hoy), inicio_del_dia(hoy + Days::new(1)));
    let de_hoy: Vec<&Intervalo> = intervalos.iter().filter(|i| solape(i, a, b) > 0).collect();
    let tramo = |i: &&Intervalo| json!({ "inicio": i.inicio.max(a), "fin": i.fin.min(b), "seg": solape(i, a, b) });
    let sesiones: Vec<Value> = de_hoy.iter().filter(|i| i.activo).map(tramo).collect();
    let pausas: Vec<Value> = de_hoy.iter().filter(|i| !i.activo).map(tramo).collect();
    let activo_hoy: i64 = de_hoy.iter().filter(|i| i.activo).map(|i| solape(i, a, b)).sum();
    let inactivo_hoy: i64 = de_hoy.iter().filter(|i| !i.activo).map(|i| solape(i, a, b)).sum();

    let ultimo = intervalos.iter().filter(|i| !i.demo).max_by_key(|i| i.fin);
    let midiendo = ultimo.is_some_and(|i| i.fin >= t - 30);
    let sesion_actual = ultimo.filter(|i| i.activo && i.fin >= t - 30).map(|i| i.fin - i.inicio).unwrap_or(0);

    let intervalo_pausa = cfg_i64(c, "intervalo_pausa_min", 45).max(1);
    let limite_diario = cfg_i64(c, "limite_diario_min", 180).max(1);
    let toca_pausa = sesion_actual >= intervalo_pausa * 60;
    let limite_superado = activo_hoy >= limite_diario * 60;
    let texto = if toca_pausa {
        format!(
            "La sesión actual lleva {} min de actividad continua y el intervalo configurado es de {} min. Conviene hacer una pausa.",
            minutos(sesion_actual),
            intervalo_pausa
        )
    } else if limite_superado {
        format!(
            "El tiempo activo estimado de hoy ({} min) supera el límite configurado de {} min.",
            minutos(activo_hoy),
            limite_diario
        )
    } else {
        format!(
            "Sesión actual: {} min. La próxima pausa sugerida llega a los {} min de actividad continua.",
            minutos(sesion_actual),
            intervalo_pausa
        )
    };

    Ok(json!({
        "ahora": t,
        "midiendo": midiendo,
        "umbral_inactividad_seg": cfg_i64(c, "umbral_inactividad_seg", 120),
        "intervalo_pausa_min": intervalo_pausa,
        "limite_diario_min": limite_diario,
        "hoy": {
            "activo_seg": activo_hoy,
            "inactivo_seg": inactivo_hoy,
            "sesion_actual_seg": sesion_actual,
            "sesiones": sesiones,
            "pausas": pausas,
        },
        "semana": semana,
        "regla": { "toca_pausa": toca_pausa, "limite_superado": limite_superado, "texto": texto },
    }))
}

pub fn sembrar_demo(c: &Connection, disp: i64) -> rusqlite::Result<()> {
    borrar_demo(c, disp)?;
    let hoy = Local::now().date_naive();
    for atras in 1..=6u64 {
        let base = inicio_del_dia(hoy - Days::new(atras));
        let horas_inicio = [9 * 3600 + 600, 15 * 3600 + 1800, 19 * 3600 + 900];
        for (n, inicio) in horas_inicio.iter().enumerate() {
            let duracion_min = 25 + ((atras as i64 * 37 + n as i64 * 53) % 70);
            let a = base + inicio;
            c.execute(
                "INSERT INTO intervalos (dispositivo_id, inicio, fin, estado, origen) VALUES (?1, ?2, ?3, 'activo', 'demo')",
                params![disp, a, a + duracion_min * 60],
            )?;
        }
    }
    Ok(())
}

pub fn borrar_demo(c: &Connection, disp: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM intervalos WHERE dispositivo_id = ?1 AND origen = 'demo'", params![disp])?;
    Ok(())
}
