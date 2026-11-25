use anyhow::Context;
use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
use argon2::Argon2;
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, OptionalExtension, ToSql};
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};

use crate::util::sha_hex;

pub type Db = Arc<Mutex<Connection>>;

const ESQUEMA: &str = r#"
CREATE TABLE IF NOT EXISTS cuentas (
    id INTEGER PRIMARY KEY,
    usuario TEXT NOT NULL UNIQUE,
    hash TEXT NOT NULL,
    rol TEXT NOT NULL DEFAULT 'responsable'
);
CREATE TABLE IF NOT EXISTS sesiones (
    token_hash TEXT PRIMARY KEY,
    cuenta_id INTEGER NOT NULL REFERENCES cuentas(id),
    expira INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS dispositivos (
    id INTEGER PRIMARY KEY,
    nombre TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    perfil TEXT NOT NULL DEFAULT 'senior',
    estado TEXT NOT NULL DEFAULT 'activo',
    kids_estado TEXT NOT NULL DEFAULT 'sin_perfil',
    kids_alias TEXT,
    kids_nacimiento TEXT,
    creado INTEGER NOT NULL,
    ultimo_contacto INTEGER,
    mitm INTEGER NOT NULL DEFAULT 0,
    medicion INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS config (
    clave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS reglas_dominio (
    id INTEGER PRIMARY KEY,
    dominio TEXT NOT NULL UNIQUE,
    accion TEXT NOT NULL,
    origen TEXT NOT NULL,
    creado INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS ordenes (
    id INTEGER PRIMARY KEY,
    dispositivo_id INTEGER NOT NULL REFERENCES dispositivos(id),
    tipo TEXT NOT NULL,
    detalle TEXT NOT NULL,
    estado TEXT NOT NULL DEFAULT 'pendiente',
    creado INTEGER NOT NULL,
    aplicado INTEGER
);
CREATE TABLE IF NOT EXISTS alertas (
    id INTEGER PRIMARY KEY,
    dispositivo_id INTEGER NOT NULL REFERENCES dispositivos(id),
    perfil TEXT NOT NULL,
    ts INTEGER NOT NULL,
    dominio TEXT NOT NULL,
    ruta TEXT NOT NULL DEFAULT '/',
    https INTEGER NOT NULL DEFAULT 0,
    categoria TEXT NOT NULL,
    senales TEXT NOT NULL DEFAULT '[]',
    explicacion TEXT NOT NULL DEFAULT '',
    accion TEXT NOT NULL,
    suficiente INTEGER NOT NULL DEFAULT 1,
    proveedor TEXT NOT NULL DEFAULT '',
    modelo TEXT NOT NULL DEFAULT '',
    repeticiones INTEGER NOT NULL DEFAULT 1,
    compartida INTEGER NOT NULL DEFAULT 0,
    revision TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS solicitudes (
    id INTEGER PRIMARY KEY,
    alerta_id INTEGER NOT NULL,
    dispositivo_id INTEGER NOT NULL,
    dominio TEXT NOT NULL,
    motivo TEXT NOT NULL,
    estado TEXT NOT NULL DEFAULT 'pendiente',
    creado INTEGER NOT NULL,
    resuelto INTEGER
);
CREATE TABLE IF NOT EXISTS cache_eval (
    clave TEXT PRIMARY KEY,
    resultado TEXT NOT NULL,
    creado INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS uso_ia (
    id INTEGER PRIMARY KEY,
    ts INTEGER NOT NULL,
    proveedor TEXT NOT NULL,
    modelo TEXT NOT NULL,
    proposito TEXT NOT NULL,
    tokens_in INTEGER NOT NULL DEFAULT 0,
    tokens_out INTEGER NOT NULL DEFAULT 0,
    latencia_ms INTEGER NOT NULL DEFAULT 0,
    resultado TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS intervalos (
    id INTEGER PRIMARY KEY,
    dispositivo_id INTEGER NOT NULL,
    inicio INTEGER NOT NULL,
    fin INTEGER NOT NULL,
    estado TEXT NOT NULL,
    origen TEXT NOT NULL DEFAULT 'medido'
);
CREATE INDEX IF NOT EXISTS idx_intervalos ON intervalos(dispositivo_id, fin);
CREATE TABLE IF NOT EXISTS favoritos (
    id INTEGER PRIMARY KEY,
    dispositivo_id INTEGER NOT NULL,
    titulo TEXT NOT NULL,
    url TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS phishing (
    prefijo TEXT PRIMARY KEY,
    host TEXT NOT NULL,
    visto INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_phishing_host ON phishing(host);
CREATE TABLE IF NOT EXISTS enlaces_cuenta (
    codigo_hash TEXT PRIMARY KEY,
    base TEXT NOT NULL,
    expira INTEGER NOT NULL,
    usos INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS evaluaciones (
    id INTEGER PRIMARY KEY,
    corrida TEXT NOT NULL,
    ts INTEGER NOT NULL,
    proveedor TEXT NOT NULL,
    modelo TEXT NOT NULL,
    conjunto TEXT NOT NULL,
    caso TEXT NOT NULL,
    perfil TEXT NOT NULL,
    tipo TEXT NOT NULL,
    esperado TEXT NOT NULL,
    obtenido TEXT NOT NULL,
    resultado TEXT NOT NULL,
    suficiente INTEGER NOT NULL DEFAULT 1,
    latencia_ms INTEGER NOT NULL DEFAULT 0,
    tokens_in INTEGER NOT NULL DEFAULT 0,
    tokens_out INTEGER NOT NULL DEFAULT 0
);
"#;

const CONFIG_INICIAL: &[(&str, &str)] = &[
    ("accion_apuestas", "bloquear"),
    ("accion_sexual_explicito", "bloquear"),
    ("umbral_inactividad_seg", "120"),
    ("intervalo_pausa_min", "45"),
    ("limite_diario_min", "180"),
    ("no_inspeccionar", ""),
    ("proveedor_ia", ""),
    ("licencia_cupos", "3"),
    ("precio_dispositivo_usd", "5"),
    ("retencion_dias", "7"),
    ("lista_phishing", "1"),
    ("red_local", "0"),
    ("direccion_publica", ""),
];

pub fn ahora() -> i64 {
    chrono::Utc::now().timestamp()
}

pub const CLAVE_MINIMA: usize = 8;

#[derive(Default)]
pub struct Semilla {
    pub usuario: String,
    pub clave: String,
    pub token_dispositivo: String,
}

impl Semilla {
    pub fn desde_entorno() -> Self {
        let leer = |k: &str| std::env::var(k).unwrap_or_default().trim().to_string();
        Semilla {
            usuario: leer("GUARDIAN_ADMIN_USER"),
            clave: leer("GUARDIAN_ADMIN_PASSWORD"),
            token_dispositivo: leer("GUARDIAN_DEVICE_TOKEN"),
        }
    }
}

pub fn abrir(ruta: &str, semilla: &Semilla) -> anyhow::Result<Db> {
    if let Some(dir) = std::path::Path::new(ruta).parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let c = Connection::open(ruta).with_context(|| format!("no se pudo abrir {ruta}"))?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    c.execute_batch(ESQUEMA)?;
    sembrar(&c, semilla)?;
    Ok(Arc::new(Mutex::new(c)))
}

pub fn crear_cuenta(c: &Connection, usuario: &str, clave: &str) -> anyhow::Result<i64> {
    c.execute("INSERT INTO cuentas (usuario, hash) VALUES (?1, ?2)", params![usuario, hash_clave(clave)?])?;
    Ok(c.last_insert_rowid())
}

fn sembrar(c: &Connection, semilla: &Semilla) -> anyhow::Result<()> {
    for (k, v) in CONFIG_INICIAL {
        c.execute("INSERT OR IGNORE INTO config (clave, valor) VALUES (?1, ?2)", params![k, v])?;
    }

    let cuentas: i64 = c.query_row("SELECT COUNT(*) FROM cuentas", [], |r| r.get(0))?;
    // Sin clave en el entorno no se crea cuenta: el panel la pide en el primer acceso.
    if cuentas == 0 && !semilla.usuario.is_empty() && semilla.clave.len() >= CLAVE_MINIMA && semilla.clave != "CAMBIAR" {
        crear_cuenta(c, &semilla.usuario, &semilla.clave)?;
        println!("[servidor] cuenta del responsable creada: {}", semilla.usuario);
    }

    let dispositivos: i64 = c.query_row("SELECT COUNT(*) FROM dispositivos", [], |r| r.get(0))?;
    if dispositivos == 0 {
        let token = &semilla.token_dispositivo;
        if token.len() < 16 || token == "CAMBIAR" {
            anyhow::bail!("Define GUARDIAN_DEVICE_TOKEN (16+ caracteres) en .env antes del primer arranque");
        }
        c.execute(
            "INSERT INTO dispositivos (nombre, token_hash, perfil, kids_estado, kids_alias, kids_nacimiento, creado)
             VALUES ('Equipo de demostración', ?1, 'kids', 'aprobado', 'Perfil ficticio (demo)', '2015-03-10', ?2)",
            params![sha_hex(token), ahora()],
        )?;
        let id = c.last_insert_rowid();
        c.execute(
            "INSERT INTO favoritos (dispositivo_id, titulo, url) VALUES (?1, 'Noticias del barrio (demo)', 'http://noticias-barrio.test/')",
            params![id],
        )?;
        println!("[servidor] dispositivo de demostracion registrado");
    }
    Ok(())
}

pub fn hash_clave(clave: &str) -> anyhow::Result<String> {
    let sal = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(clave.as_bytes(), &sal)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("no se pudo calcular el hash: {e}"))
}

pub fn cfg(c: &Connection, clave: &str) -> String {
    c.query_row("SELECT valor FROM config WHERE clave = ?1", params![clave], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn cfg_i64(c: &Connection, clave: &str, defecto: i64) -> i64 {
    cfg(c, clave).parse().unwrap_or(defecto)
}

pub fn cfg_set(c: &Connection, clave: &str, valor: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO config (clave, valor) VALUES (?1, ?2) ON CONFLICT(clave) DO UPDATE SET valor = ?2",
        params![clave, valor],
    )?;
    Ok(())
}

pub fn consulta(c: &Connection, sql: &str, p: &[&dyn ToSql]) -> rusqlite::Result<Vec<Value>> {
    let mut st = c.prepare(sql)?;
    let nombres: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
    let filas = st.query_map(p, |r| {
        let mut m = Map::new();
        for (i, n) in nombres.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Null | ValueRef::Blob(_) => Value::Null,
                ValueRef::Integer(x) => json!(x),
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
            };
            m.insert(n.clone(), v);
        }
        Ok(Value::Object(m))
    })?;
    filas.collect()
}

pub fn crear_orden(c: &Connection, dispositivo_id: i64, tipo: &str, detalle: &str) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO ordenes (dispositivo_id, tipo, detalle, creado) VALUES (?1, ?2, ?3, ?4)",
        params![dispositivo_id, tipo, detalle, ahora()],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn crear_orden_todos(c: &Connection, tipo: &str, detalle: &str) -> rusqlite::Result<()> {
    let ids: Vec<i64> = {
        let mut st = c.prepare("SELECT id FROM dispositivos WHERE estado = 'activo'")?;
        let r = st.query_map([], |r| r.get(0))?;
        r.collect::<rusqlite::Result<_>>()?
    };
    for id in ids {
        crear_orden(c, id, tipo, detalle)?;
    }
    Ok(())
}

pub fn guardar_regla(c: &Connection, dominio: &str, accion: &str, origen: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO reglas_dominio (dominio, accion, origen, creado) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(dominio) DO UPDATE SET accion = ?2, origen = ?3, creado = ?4",
        params![dominio, accion, origen, ahora()],
    )?;
    let tipo = if accion == "bloquear" { "bloquear_dominio" } else { "permitir_dominio" };
    crear_orden_todos(c, tipo, dominio)
}

pub fn aplicar_retencion(c: &Connection) -> rusqlite::Result<()> {
    let dias = cfg_i64(c, "retencion_dias", 7).max(1);
    let limite = ahora() - dias * 86_400;
    c.execute("DELETE FROM alertas WHERE ts < ?1", params![limite])?;
    c.execute("DELETE FROM intervalos WHERE fin < ?1", params![limite])?;
    c.execute("DELETE FROM cache_eval WHERE creado < ?1", params![ahora() - 86_400])?;
    c.execute("DELETE FROM sesiones WHERE expira < ?1", params![ahora()])?;
    c.execute("DELETE FROM ordenes WHERE creado < ?1", params![limite])?;
    c.execute(
        "DELETE FROM solicitudes WHERE estado != 'pendiente' AND creado < ?1",
        params![limite],
    )?;
    Ok(())
}
