use scraper::{Html, Node, Selector};

// Formularios fuera: lo que la persona escribe (contrasenas, datos de pago) nunca se analiza.
const OMITIR: [&str; 9] = ["script", "style", "noscript", "template", "svg", "input", "textarea", "select", "option"];

const METADATOS: &str = r#"meta[name="description"], meta[property="og:site_name"], meta[property="og:title"], meta[property="og:description"]"#;
const DESCRIPTORES: [&str; 5] = ["type", "name", "placeholder", "aria-label", "autocomplete"];
pub const TEXTO_MINIMO: usize = 80;
const DESCRIPCION_MINIMA: usize = 4;
const CAMPOS_MAX: usize = 25;
const CAMPO_MAX: usize = 80;

pub struct Extraido {
    pub titulo: String,
    pub texto: String,
    pub metadatos: Vec<String>,
    pub campos: Vec<String>,
}

impl Extraido {
    pub fn para_analizar(&self) -> Option<String> {
        componer(&self.titulo, &self.texto, &self.metadatos, &self.campos)
    }
}

/// Arma lo que recibe el clasificador. Una pagina dibujada con scripts llega sin texto:
/// quedan lo que declara ser y los datos que pide.
pub fn componer(titulo: &str, texto: &str, metadatos: &[String], campos: &[String]) -> Option<String> {
    let declarado = metadatos.join(" · ");
    let con_texto = texto.chars().count() >= TEXTO_MINIMO;
    // Un titulo basta: "Instagram" en un dominio ajeno ya delata una suplantacion.
    if !con_texto && campos.is_empty() && titulo.chars().count() + declarado.chars().count() < DESCRIPCION_MINIMA {
        return None;
    }
    let mut partes = Vec::new();
    if !con_texto {
        partes.push("[El HTML casi no trae texto visible: la página se dibuja con scripts.]".to_string());
    }
    if !texto.is_empty() {
        partes.push(texto.to_string());
    }
    if !declarado.is_empty() {
        partes.push(format!("[Metadatos declarados por la página] {declarado}"));
    }
    if !campos.is_empty() {
        // Solo la descripcion de cada campo (tipo, nombre, etiqueta): nunca lo que la persona escribe.
        let lista: Vec<String> = campos.iter().take(CAMPOS_MAX).map(|c| c.chars().take(CAMPO_MAX).collect()).collect();
        partes.push(format!("[Datos que la página pide al visitante] {}", lista.join(" | ")));
    }
    Some(partes.join("\n\n"))
}

pub fn extraer(html: &str) -> Extraido {
    let doc = Html::parse_document(html);
    let titulo = Selector::parse("title")
        .ok()
        .and_then(|s| doc.select(&s).next().map(|t| t.text().collect::<String>()))
        .unwrap_or_default();

    let mut metadatos: Vec<String> = Vec::new();
    if let Ok(s) = Selector::parse(METADATOS) {
        for valor in doc.select(&s).filter_map(|m| m.value().attr("content")).map(compactar) {
            if !valor.is_empty() && !metadatos.contains(&valor) {
                metadatos.push(valor);
            }
        }
    }

    let mut campos: Vec<String> = Vec::new();
    if let Ok(s) = Selector::parse("input, select, textarea") {
        for campo in doc.select(&s).filter(|c| c.value().attr("type") != Some("hidden")) {
            let mut descripcion = vec![campo.value().name().to_string()];
            descripcion.extend(DESCRIPTORES.iter().filter_map(|a| campo.value().attr(a)).map(compactar));
            campos.push(descripcion.join(" "));
        }
    }

    let mut texto = String::new();
    for nodo in doc.tree.nodes() {
        let Node::Text(t) = nodo.value() else { continue };
        let omitido = nodo
            .ancestors()
            .any(|a| matches!(a.value(), Node::Element(e) if OMITIR.contains(&e.name())));
        if !omitido {
            texto.push_str(t);
            texto.push(' ');
        }
    }
    Extraido {
        titulo: compactar(&titulo),
        texto: compactar(&texto).replacen(&compactar(&titulo), "", 1).trim().to_string(),
        metadatos,
        campos,
    }
}

fn compactar(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omite_scripts_y_valores_de_formulario() {
        let e = extraer(
            "<html><head><title> Mi  tienda </title><script>var x = 'secreto_js';</script></head>
             <body><p>Oferta de hoy</p><form><textarea>dato privado</textarea>
             <input type=password name=clave placeholder='Tu contraseña' value=clave123><button>Pagar ahora</button></form>
             <p style='display:none'>texto oculto</p></body></html>",
        );
        assert_eq!(e.titulo, "Mi tienda");
        assert!(e.texto.contains("Oferta de hoy"));
        assert!(e.texto.contains("Pagar ahora"));
        assert!(e.texto.contains("texto oculto"));
        let enviado = e.para_analizar().unwrap();
        for secreto in ["secreto_js", "dato privado", "clave123"] {
            assert!(!enviado.contains(secreto), "{secreto} no debe enviarse");
        }
        assert!(enviado.contains("input password clave Tu contraseña"), "se describe el campo, no su valor");
    }

    #[test]
    fn una_pagina_dibujada_con_scripts_se_analiza_por_lo_que_declara_ser() {
        let e = extraer(
            r#"<html><head><title>Rastreo Envíos Rápidos | Sigue tu pedido</title>
               <meta name="description" content="Consulta tu pedido y confirma la dirección de entrega.">
               <meta property="og:site_name" content="Envíos Rápidos">
               <script type="module" src="/assets/app.js"></script></head>
               <body><div id="root"></div></body></html>"#,
        );
        assert_eq!(e.texto, "");
        let enviado = e.para_analizar().expect("debe analizarse aunque no haya texto visible");
        assert!(enviado.contains("se dibuja con scripts"));
        assert!(enviado.contains("Envíos Rápidos"));
        assert!(enviado.contains("confirma la dirección de entrega"));
    }

    #[test]
    fn una_pagina_vacia_no_se_envia_pero_un_titulo_si() {
        assert!(extraer("<html><head></head><body><div id=root></div></body></html>").para_analizar().is_none());
        let solo_titulo = extraer("<html><head><title>Instagram</title></head><body><div id=root></div></body></html>");
        assert!(solo_titulo.para_analizar().unwrap().contains("se dibuja con scripts"));
    }
}
