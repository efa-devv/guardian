use crate::estado::Favorito;
use crate::local::{BASE, SITIOS_DEMO};

const CSS: &str = r#"
:root { --fondo:#fff; --tarjeta:#f3f4f6; --cristal:rgba(255,255,255,.72); --texto:#111827; --suave:#4b5563; --linea:#dde0e6;
        --marca:#0f766e; --critico:#b42318; --aviso:#8a5200; --bueno:#0a6b2d; }
* { box-sizing:border-box; }
html { accent-color:var(--marca); caret-color:var(--marca); }
::selection { background:rgba(15,118,110,.2); }
body { margin:0; background:var(--fondo); color:var(--texto); font:19px/1.55 "Segoe UI", system-ui, sans-serif; }
header { max-width:680px; margin:5vh auto 14px; padding:0 20px; color:var(--marca); font-weight:700; font-size:15px; }
main { max-width:680px; margin:0 auto 6vh; padding:0 16px; }
.tarjeta { background:var(--tarjeta); border-radius:16px; padding:30px; }
.titulo { display:flex; gap:14px; align-items:flex-start; margin-bottom:14px; }
.titulo svg { flex:none; width:34px; height:34px; margin-top:2px; color:var(--suave); }
.titulo.critico svg { color:var(--critico); }
.titulo.aviso svg { color:var(--aviso); }
.titulo.bueno svg { color:var(--bueno); }
h1 { font-size:28px; line-height:1.25; margin:0; text-wrap:balance; }
h2 { font-size:19px; margin:30px 0 8px; }
p { max-width:62ch; margin:0 0 14px; }
.sitio { font-weight:650; overflow-wrap:anywhere; }
ul { margin:0 0 14px; padding-left:22px; }
li { margin-bottom:6px; }
.acciones { display:flex; flex-wrap:wrap; gap:10px; margin-top:24px; }
a.boton, button { font:inherit; font-weight:600; padding:12px 20px; border-radius:10px; border:1.5px solid var(--marca);
                  background:var(--marca); color:#fff; text-decoration:none; cursor:pointer; }
a.boton.secundario, button.secundario { background:var(--cristal); color:var(--marca); border-color:rgba(15,118,110,.4); }
a.boton.discreto { border-color:transparent; background:none; color:var(--suave); font-weight:500; }
a.boton.discreto:hover { background:rgba(17,24,39,.05); color:var(--texto); }
a:focus-visible, button:focus-visible, input:focus-visible, textarea:focus-visible { outline:2px solid var(--marca); outline-offset:2px; }
.nota { color:var(--suave); font-size:16px; margin-top:22px; }
.conexion { display:flex; align-items:center; gap:8px; font-size:16px; font-weight:600; color:var(--bueno); }
.conexion.aviso { color:var(--aviso); }
.conexion i { width:9px; height:9px; border-radius:50%; background:currentColor; }
.conexion.aviso i { background:none; box-shadow:inset 0 0 0 2px currentColor; }
label { display:block; font-weight:600; font-size:16px; margin:14px 0 6px; }
input[type=text], textarea { width:100%; font:inherit; padding:10px 12px; border:1px solid #c5cad3; border-radius:9px; background:#fff; color:var(--texto); }
.fila { display:flex; gap:10px; align-items:center; justify-content:space-between; padding:10px 0; border-top:1px solid var(--linea); }
.fila form { margin:0; }
.fila button { padding:6px 12px; font-size:15px; }
.enlaces a { color:var(--marca); text-underline-offset:3px; }
"#;

const TRAZO: &str = r#"viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true""#;
const ESCUDO: &str = r#"<path d="M12 3l7 3v5c0 4.500-3 8.300-7 10-4-1.700-7-5.500-7-10V6z"/>"#;

enum Icono {
    Detenida,
    Advertencia,
    Pendiente,
    Correcto,
    Guardian,
}

fn icono(i: &Icono) -> String {
    let trazos = match i {
        Icono::Detenida => format!(r#"{ESCUDO}<path d="M9.500 9.500l5 5m0-5l-5 5"/>"#),
        Icono::Advertencia => r#"<path d="M12 4l9 16H3z"/><path d="M12 10v4m0 3.200v.100"/>"#.to_string(),
        Icono::Pendiente => r#"<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500V12l3 2"/>"#.to_string(),
        Icono::Correcto => format!(r#"{ESCUDO}<path d="M9 12l2.200 2.200L15 10.500"/>"#),
        Icono::Guardian => ESCUDO.to_string(),
    };
    format!("<svg {TRAZO}>{trazos}</svg>")
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn base(titulo: &str, cuerpo: &str) -> String {
    format!(
        "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{} · Guardian</title><style>{CSS}</style></head>\
         <body><header>Guardian Family AI</header><main><div class=\"tarjeta\">{cuerpo}</div></main></body></html>",
        esc(titulo)
    )
}

fn encabezado(tono: &str, i: Icono, texto: &str) -> String {
    format!("<div class=\"titulo {tono}\">{}<h1>{}</h1></div>", icono(&i), esc(texto))
}

const VOLVER: &str = "<a class=\"boton secundario\" href=\"javascript:history.back()\">Volver</a>";

pub fn mensaje(titulo: &str, texto: &str) -> String {
    base(
        titulo,
        &format!(
            "{}<p>{}</p><div class=\"acciones\"><a class=\"boton secundario\" href=\"{BASE}/\">Ir a Guardian</a></div>",
            encabezado("", Icono::Guardian, titulo),
            esc(texto)
        ),
    )
}

fn motivo_kids(categoria: &str) -> &'static str {
    match categoria {
        "apuestas" => "Esta página trata de juegos de apuestas, que no son para menores.",
        "sexual_explicito" => "Esta página tiene contenido solo para personas adultas.",
        "regla_dominio" => "Tu responsable restringió este sitio.",
        _ => "Esta página está restringida en tu perfil.",
    }
}

pub fn bloqueo(perfil: &str, dominio: &str, categoria: &str, explicacion: &str, alerta: Option<i64>) -> String {
    let motivo = if perfil == "kids" { motivo_kids(categoria) } else { "Este sitio está restringido por una regla de tu cuenta." };
    let detalle = if explicacion.is_empty() { String::new() } else { format!("<p>{}</p>", esc(explicacion)) };
    let revision = match alerta {
        Some(id) => format!(
            "<p>Si la necesitas para estudiar o crees que es un error, puedes pedir que la revisen.</p>\
             <div class=\"acciones\"><a class=\"boton\" href=\"{BASE}/solicitar?alerta={id}\">Pedir revisión</a>{VOLVER}</div>"
        ),
        None => format!("<div class=\"acciones\">{VOLVER}</div>"),
    };
    base(
        "Página detenida",
        &format!(
            "{}<p>{motivo}</p>{detalle}<p>Sitio: <span class=\"sitio\">{}</span></p>{revision}\
             <p class=\"nota\">Este aviso quedó registrado para tu responsable: sitio, motivo y acción. No se guarda el contenido de la página.</p>",
            encabezado("critico", Icono::Detenida, "Guardian detuvo esta página"),
            esc(dominio)
        ),
    )
}

pub fn advertencia(
    perfil: &str,
    dominio: &str,
    explicacion: &str,
    senales: &[&str],
    alerta: Option<i64>,
    pase: &str,
) -> String {
    let lista: String = senales.iter().map(|s| format!("<li>{}</li>", esc(s))).collect();
    let senales_html = if lista.is_empty() { String::new() } else { format!("<h2>Señales observadas</h2><ul>{lista}</ul>") };
    let ayuda = match (perfil, alerta) {
        ("senior", Some(id)) => format!("<a class=\"boton secundario\" href=\"{BASE}/ayuda?alerta={id}\">Pedir ayuda a mi contacto</a>"),
        _ => String::new(),
    };
    let nota = if perfil == "senior" {
        "Esta alerta es privada: tu contacto solo la verá si tú decides compartirla. Guardian señala indicios; no puede confirmar que una página sea segura ni fraudulenta."
    } else {
        "Tu responsable podrá ver este aviso: sitio, motivo y acción."
    };
    base(
        "Revisa antes de continuar",
        &format!(
            "{}<p>{}</p><p>Sitio: <span class=\"sitio\">{}</span></p>{senales_html}\
             <div class=\"acciones\"><a class=\"boton\" href=\"javascript:history.back()\">Volver atrás</a>\
             <a class=\"boton secundario\" href=\"{BASE}/\">Mis accesos de confianza</a>{ayuda}\
             <a class=\"boton discreto\" href=\"{BASE}/continuar?pase={pase}\">Continuar de todos modos</a></div>\
             <p class=\"nota\">{nota}</p>",
            encabezado("aviso", Icono::Advertencia, "Antes de continuar, revisa esta página"),
            esc(explicacion),
            esc(dominio)
        ),
    )
}

pub fn solicitud_formulario(alerta: i64, dominio: &str, estado: Option<&str>) -> String {
    let sitio = format!("<span class=\"sitio\">{}</span>", esc(dominio));
    let cuerpo = match estado {
        Some("pendiente") => format!(
            "{}<p>Tu responsable todavía no ha respondido sobre {sitio}. La página sigue restringida mientras tanto.</p>",
            encabezado("aviso", Icono::Pendiente, "Tu solicitud está en revisión")
        ),
        Some("rechazada") => format!(
            "{}<p>El sitio {sitio} sigue restringido. Puedes hablar con tu responsable si lo necesitas.</p>",
            encabezado("critico", Icono::Detenida, "Tu responsable mantuvo la restricción")
        ),
        Some("aprobada") => format!(
            "{}<p>Tu responsable permitió {sitio}.</p>",
            encabezado("bueno", Icono::Correcto, "Ya puedes abrir este sitio")
        ),
        _ => format!(
            "{}<p>Vas a pedirle a tu responsable que revise {sitio}.</p>\
             <form method=\"post\" action=\"{BASE}/solicitar\"><input type=\"hidden\" name=\"alerta\" value=\"{alerta}\">\
             <label for=\"motivo\">¿Para qué necesitas esta página?</label>\
             <textarea id=\"motivo\" name=\"motivo\" rows=\"3\" maxlength=\"300\" required></textarea>\
             <div class=\"acciones\"><button type=\"submit\">Enviar solicitud</button>{VOLVER}</div></form>",
            encabezado("", Icono::Guardian, "Pedir revisión")
        ),
    };
    base("Pedir revisión", &cuerpo)
}

pub fn ayuda_formulario(alerta: i64, dominio: &str, compartida: bool) -> String {
    let sitio = format!("<span class=\"sitio\">{}</span>", esc(dominio));
    let cuerpo = if compartida {
        format!(
            "{}<p>Compartiste la alerta sobre {sitio}: sitio, motivo y señales. Puedes retirar el permiso cuando quieras.</p>\
             <form method=\"post\" action=\"{BASE}/ayuda\"><input type=\"hidden\" name=\"alerta\" value=\"{alerta}\">\
             <input type=\"hidden\" name=\"compartir\" value=\"0\">\
             <div class=\"acciones\"><button class=\"secundario\" type=\"submit\">Dejar de compartir</button></div></form>",
            encabezado("bueno", Icono::Correcto, "Tu contacto ya puede ver esta alerta")
        )
    } else {
        format!(
            "{}<p>Se compartirá solo esta alerta sobre {sitio}: el sitio, el motivo y las señales observadas. No se comparte tu historial ni lo que escribes.</p>\
             <form method=\"post\" action=\"{BASE}/ayuda\"><input type=\"hidden\" name=\"alerta\" value=\"{alerta}\">\
             <input type=\"hidden\" name=\"compartir\" value=\"1\">\
             <div class=\"acciones\"><button type=\"submit\">Sí, compartir</button>\
             <a class=\"boton secundario\" href=\"javascript:history.back()\">No compartir</a></div></form>",
            encabezado("", Icono::Guardian, "¿Compartir esta alerta con tu contacto de confianza?")
        )
    };
    base("Pedir ayuda", &cuerpo)
}

pub struct Inicio<'a> {
    pub perfil: &'a str,
    pub servidor_ok: bool,
    pub mitm: bool,
    pub avisos: &'a [String],
    pub favoritos: &'a [Favorito],
}

pub fn inicio(d: &Inicio) -> String {
    let (modo, descripcion) = match d.perfil {
        "kids" => ("Guardian Kids", "Protección configurada por tu responsable."),
        "senior" => ("Guardian Senior", "Acompañamiento que tú elegiste activar. Tú decides qué compartes."),
        _ => ("Sin perfil", "Esperando la configuración del servidor."),
    };
    let conexion = if d.servidor_ok {
        "<p class=\"conexion\"><i></i>Conectado al servidor</p>"
    } else {
        "<p class=\"conexion aviso\"><i></i>Sin conexión: se aplican las reglas ya cargadas y las páginas nuevas no se evalúan</p>"
    };
    let https = if d.mitm {
        "Las páginas HTTPS se analizan con el certificado local de Guardian. Los campos de formulario nunca se leen."
    } else {
        "En páginas HTTPS Guardian solo ve el dominio: aplica reglas de dominio, sin analizar el contenido."
    };

    let avisos: String = if d.avisos.is_empty() {
        String::new()
    } else {
        let lista: String = d.avisos.iter().map(|a| format!("<li>{}</li>", esc(a))).collect();
        format!("<h2>Avisos de tu responsable</h2><ul>{lista}</ul>")
    };

    let favoritos = if d.perfil == "senior" {
        let filas: String = d
            .favoritos
            .iter()
            .map(|f| {
                format!(
                    "<div class=\"fila\"><a class=\"boton secundario\" href=\"{}\">{}</a>\
                     <form method=\"post\" action=\"{BASE}/favoritos/borrar\"><input type=\"hidden\" name=\"id\" value=\"{}\">\
                     <button class=\"secundario\" type=\"submit\" aria-label=\"Quitar {}\">Quitar</button></form></div>",
                    esc(&f.url),
                    esc(&f.titulo),
                    f.id,
                    esc(&f.titulo)
                )
            })
            .collect();
        format!(
            "<h2>Mis accesos de confianza</h2>\
             <p class=\"nota\">Direcciones que tú verificaste. No son una garantía permanente: vuelve a comprobarlas de vez en cuando.</p>{filas}\
             <form method=\"post\" action=\"{BASE}/favoritos\"><label for=\"titulo\">Nombre</label>\
             <input type=\"text\" id=\"titulo\" name=\"titulo\" maxlength=\"60\" required>\
             <label for=\"url\">Dirección (empieza por https://)</label>\
             <input type=\"text\" id=\"url\" name=\"url\" maxlength=\"300\" required>\
             <div class=\"acciones\"><button type=\"submit\">Guardar acceso</button></div></form>"
        )
    } else {
        String::new()
    };

    let demo: String = SITIOS_DEMO
        .iter()
        .map(|(url, nombre)| format!("<li><a href=\"{url}\">{}</a></li>", esc(nombre)))
        .collect();

    base(
        modo,
        &format!(
            "{}{conexion}<p>{descripcion}</p><p class=\"nota\">{https}</p>{avisos}{favoritos}\
             <h2>Páginas ficticias de demostración</h2><ul class=\"enlaces\">{demo}</ul>",
            encabezado("bueno", Icono::Guardian, modo)
        ),
    )
}
