const $ = (sel) => document.querySelector(sel);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const hora = (ts) => new Date(ts * 1000).toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" });
const fechaHora = (ts) => new Date(ts * 1000).toLocaleString("es", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
const minutos = (seg) => Math.round(seg / 60);
const duracion = (seg) => (seg < 60 ? `${seg} s` : seg < 3600 ? `${minutos(seg)} min` : `${Math.floor(seg / 3600)} h ${minutos(seg % 3600)} min`);

const SECCIONES = [
  ["alertas", "Alertas"],
  ["solicitudes", "Solicitudes"],
  ["reglas", "Reglas y órdenes"],
  ["bienestar", "Bienestar digital"],
  ["dispositivos", "Dispositivos y licencias"],
  ["ia", "IA y operación"],
  ["evaluacion", "Evaluación"],
];
const CATEGORIAS = {
  apuestas: "Apuestas",
  sexual_explicito: "Contenido sexual explícito",
  posible_engano: "Posible engaño",
  regla_dominio: "Regla de dominio",
  no_evaluado: "No evaluado",
};
const ACCIONES = {
  bloquear: ["critico", "Bloqueada"],
  advertir: ["aviso", "Advertencia mostrada"],
  no_evaluado: ["", "No evaluada"],
};
const FALLOS = {
  sin_clave: "sin clave configurada",
  rechazo_modelo: "el modelo rechazó la consulta",
  fallo_tecnico: "fallo técnico o de conexión",
  respuesta_invalida: "respuesta fuera del esquema",
};

let estado = null;
let seccion = location.hash.slice(1) || "alertas";
let dispositivoBienestar = null;
let resumenIA = null;
let verTabla = false;
let enlaceNuevo = null;
let equiposVistos = null;
let huellaAlerta = null;
let alertaNueva = null;
let alertasSinVer = 0;
let filtroAlertas = "todas";
let corridaAbierta = null;
let altaInicial = false;
const NOMBRES_IA = { anthropic: "Anthropic · Claude", openai: "OpenAI · GPT", gemini: "Google · Gemini" };
const dolares = (n) => `US${(n || 0).toFixed(n && n < 1 ? 4 : 2)}`;
let ultimoHtml = "";
const abiertas = new Set();

const svg = (trazos) => `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${trazos}</svg>`;
const ICONOS = {
  bloquear: svg('<path d="M12 3l7 3v5c0 4.500-3 8.300-7 10-4-1.700-7-5.500-7-10V6z"/><path d="M9.500 9.500l5 5m0-5l-5 5"/>'),
  advertir: svg('<path d="M12 4l9 16H3z"/><path d="M12 10v4m0 3.200v.100"/>'),
  no_evaluado: svg('<circle cx="12" cy="12" r="8.500" stroke-dasharray="3 3.200"/><path d="M9 12h6"/>'),
  escudo: svg('<path d="M12 3l7 3v5c0 4.500-3 8.300-7 10-4-1.700-7-5.500-7-10V6z"/><path d="M9 12l2.200 2.200L15 10.500"/>'),
  mensaje: svg('<path d="M5 6h14v9h-8l-4 3v-3H5z"/>'),
  papelera: svg('<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>'),
  flecha: svg('<path d="M9 6l6 6-6 6"/>'),
  ok: svg('<path d="M5 12.500l4.500 4.500L19 7.500"/>'),
  reloj: svg('<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500V12l3 2"/>'),
  chispa: svg('<path d="M12 4v4m0 8v4M4 12h4m8 0h4M6.500 6.500l2.500 2.500m6 6l2.500 2.500m0-11l-2.500 2.500m-6 6l-2.500 2.500"/>'),
  regla: svg('<path d="M4 16a8 8 0 0116 0"/><path d="M12 16l3.500-4.500"/>'),
};
const sello = (tono, icono, texto) => `<span class="estado ${tono}">${icono === "punto" ? '<i class="punto"></i>' : ICONOS[icono] || ""}${texto}</span>`;

function dia(ts) {
  const fecha = new Date(ts * 1000);
  const hoy = new Date();
  const ayer = new Date(hoy.getFullYear(), hoy.getMonth(), hoy.getDate() - 1);
  if (fecha.toDateString() === hoy.toDateString()) return "Hoy";
  if (fecha.toDateString() === ayer.toDateString()) return "Ayer";
  return fecha.toLocaleDateString("es", { weekday: "long", day: "numeric", month: "long" });
}

async function api(metodo, ruta, cuerpo) {
  const r = await fetch(`/api${ruta}`, {
    method: metodo,
    headers: cuerpo ? { "Content-Type": "application/json" } : {},
    body: cuerpo ? JSON.stringify(cuerpo) : undefined,
  });
  if (r.status === 401 && ruta !== "/login") {
    mostrarAcceso();
    throw new Error("Sesión caducada");
  }
  const datos = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(datos.error || `Error ${r.status}`);
  return datos;
}

function avisar(texto, tono = "", ms = 4000) {
  const a = $("#aviso");
  a.textContent = texto;
  a.className = `aviso-flotante ${tono}`;
  a.hidden = false;
  clearTimeout(avisar.t);
  avisar.t = setTimeout(() => (a.hidden = true), ms);
}

function detectarAlertaNueva() {
  const u = estado.ultima_alerta;
  const huella = u ? `${u.id}:${u.repeticiones}` : "";
  const primeraCarga = huellaAlerta === null;
  if (!primeraCarga && huella && huella !== huellaAlerta) {
    const bloqueada = u.accion === "bloquear";
    avisar(`${bloqueada ? "Página bloqueada" : "Advertencia mostrada"}: ${u.dominio} · ${CATEGORIAS[u.categoria] || u.categoria}`, bloqueada ? "critico" : "aviso", 9000);
    alertaNueva = u.id;
    setTimeout(() => (alertaNueva = null), 2500);
    if (seccion !== "alertas") alertasSinVer += 1;
  }
  huellaAlerta = huella;
}

function detectarEquipoNuevo() {
  const ids = estado.dispositivos.map((d) => d.id);
  const nuevo = equiposVistos && estado.dispositivos.find((d) => !equiposVistos.includes(d.id));
  if (nuevo) avisar(`Equipo nuevo vinculado: ${nuevo.nombre}`, "aviso", 9000);
  equiposVistos = ids;
}

async function accion(fn, exito) {
  try {
    await fn();
    if (exito) avisar(exito);
    await refrescar(true);
  } catch (e) {
    avisar(e.message);
  }
}

async function mostrarAcceso() {
  $("#app").hidden = true;
  $("#acceso").hidden = false;
  altaInicial = await fetch("/api/inicio").then((r) => r.json()).then((j) => j.requiere_cuenta).catch(() => false);
  $("#acceso-guia").textContent = altaInicial
    ? "Primer acceso: crea la cuenta del responsable. La contraseña necesita 8 caracteres o más."
    : "Panel del responsable";
  $("#acceso-boton").textContent = altaInicial ? "Crear cuenta" : "Entrar";
  $("#clave").autocomplete = altaInicial ? "new-password" : "current-password";
}

$("#form-acceso").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  $("#acceso-error").textContent = "";
  try {
    await api("POST", altaInicial ? "/cuenta" : "/login", { usuario: $("#usuario").value, clave: $("#clave").value });
    $("#clave").value = "";
    iniciar();
  } catch (e) {
    $("#acceso-error").textContent = e.message;
  }
});
$("#salir").addEventListener("click", async () => {
  await api("POST", "/logout").catch(() => {});
  mostrarAcceso();
});

function escalarTexto(delta) {
  const actual = parseFloat(localStorage.getItem("texto") || "16");
  const nuevo = Math.min(22, Math.max(14, actual + delta));
  localStorage.setItem("texto", nuevo);
  document.documentElement.style.fontSize = `${nuevo}px`;
}
$("#texto-menos").addEventListener("click", () => escalarTexto(-1));
$("#texto-mas").addEventListener("click", () => escalarTexto(1));
escalarTexto(0);

function chipConexion(d) {
  if (d.estado === "revocado") return `<span class="chip critico">Credencial revocada</span>`;
  if (d.conexion === "conectado") return `<span class="chip bueno"><i class="punto"></i>Conectado</span>`;
  if (d.conexion === "nunca") return `<span class="chip"><i class="punto hueco"></i>Nunca conectado</span>`;
  return `<span class="chip aviso"><i class="punto hueco"></i>Estado desconocido · último contacto ${fechaHora(d.ultimo_contacto)}</span>`;
}

function pintarMarco() {
  $("#chips").innerHTML = estado.dispositivos
    .filter((d) => d.estado === "activo")
    .map((d) => `<span class="chip">${esc(d.nombre)} · ${d.perfil === "kids" ? "Kids" : "Senior"}</span>${chipConexion(d)}`)
    .join("");
  $("#nav").innerHTML = SECCIONES.map(([id, nombre]) => {
    const n = id === "solicitudes" ? estado.pendientes.solicitudes : id === "alertas" ? alertasSinVer : 0;
    const cuenta = n ? `<span class="cuenta" aria-label="${n} ${id === "alertas" ? "nuevas" : "pendientes"}">${n}</span>` : "";
    return `<button data-seccion="${id}" ${id === seccion ? 'aria-current="page"' : ""}>${nombre}${cuenta}</button>`;
  }).join("");
}
$("#nav").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-seccion]");
  if (!b) return;
  seccion = b.dataset.seccion;
  if (seccion === "alertas") alertasSinVer = 0;
  location.hash = seccion;
  refrescar(true);
});

const vistas = {
  async alertas() {
    const { alertas, senior_no_compartidas } = await api("GET", "/alertas");
    const cuenta = (accion) => alertas.filter((a) => a.accion === accion).length;
    const filtros = [
      ["todas", "Todas", alertas.length],
      ["bloquear", "Bloqueadas", cuenta("bloquear")],
      ["advertir", "Advertencias", cuenta("advertir")],
      ["no_evaluado", "No evaluadas", cuenta("no_evaluado")],
    ];
    const visibles = alertas.filter((a) => filtroAlertas === "todas" || a.accion === filtroAlertas);

    const evento = (a) => {
      const senales = JSON.parse(a.senales || "[]");
      const evaluada = a.accion !== "no_evaluado";
      const detalle = [CATEGORIAS[a.categoria] || a.categoria, a.dispositivo, a.repeticiones > 1 ? `${a.repeticiones} veces` : "", a.perfil === "senior" ? "compartida por el usuario Senior" : ""];
      const revision = (valor, texto) => `<button class="texto" data-a="revision" data-id="${a.id}" data-valor="${a.revision === valor ? "" : valor}" aria-pressed="${a.revision === valor}">${texto}</button>`;
      return `<li class="evento ${a.id === alertaNueva ? "nueva" : ""}">
        <time datetime="${new Date(a.ts * 1000).toISOString()}">${hora(a.ts)}</time>
        <span class="icono ${esc(a.accion)}">${ICONOS[a.accion] || ICONOS.no_evaluado}</span>
        <div>
          <div class="sitio-linea">
            <h3 class="sitio">${esc(a.dominio)}<span class="ruta">${a.ruta === "/" ? "" : esc(a.ruta)}</span></h3>
            <span class="estado ${esc(a.accion)}">${(ACCIONES[a.accion] || ["", a.accion])[1]}</span>
          </div>
          <p class="meta-linea">${detalle.filter(Boolean).map(esc).join(" · ")}${a.https ? " · HTTPS" : ""}</p>
          <p class="explicacion">${esc(a.explicacion)}</p>
          ${a.solicitud === "pendiente" ? `<p class="pedido">${ICONOS.mensaje}<span>El menor pidió que revises este sitio.</span><button class="texto" data-a="ir" data-seccion="solicitudes">Ver solicitud</button></p>` : ""}
          ${senales.length ? `<details class="senales" data-id="${a.id}" ${abiertas.has(String(a.id)) ? "open" : ""}>
            <summary>${ICONOS.flecha}${senales.length === 1 ? "1 señal observada" : `${senales.length} señales observadas`}</summary>
            <ul>${senales.map((s) => `<li>${esc(s)}</li>`).join("")}</ul>
            <p class="tenue">Analizado con ${esc(a.proveedor)} · ${esc(a.modelo)}${a.suficiente ? "" : " · información insuficiente"}</p>
          </details>` : ""}
          <div class="evento-acciones">
            ${evaluada ? `<span class="tenue">¿Clasificación?</span>${revision("correcta", "Correcta")}${revision("falsa_alarma", "Falsa alarma")}
            <button class="texto" data-a="bloquear" data-id="${a.id}">Bloquear dominio</button>` : ""}
            <button class="texto icono-solo" data-a="borrar" data-id="${a.id}" aria-label="Borrar alerta de ${esc(a.dominio)}">${ICONOS.papelera}</button>
          </div>
        </div>
      </li>`;
    };

    const dias = [];
    for (const a of visibles) {
      const etiqueta = dia(a.ts);
      if (dias.at(-1)?.etiqueta !== etiqueta) dias.push({ etiqueta, eventos: [] });
      dias.at(-1).eventos.push(a);
    }
    const registro = dias.map((d) => `<h2 class="dia">${d.etiqueta}</h2><ul class="registro">${d.eventos.map(evento).join("")}</ul>`).join("");
    const vacio = alertas.length
      ? `<p class="vacio">Ninguna alerta con este filtro.</p>`
      : `<div class="vacio">${ICONOS.escudo}<p><strong>Sin alertas por ahora.</strong></p><p>Cuando Guardian detenga una página o muestre una advertencia, aparecerá aquí en segundos.</p></div>`;

    return `<div class="cabecera"><h1>Alertas</h1>
        <button class="texto peligro" data-a="borrar-todo" ${alertas.length ? "" : "disabled"}>Borrar historial</button></div>
      <div class="filtros" role="group" aria-label="Filtrar alertas">${filtros.map(([id, nombre, n]) =>
        `<button data-a="filtro" data-filtro="${id}" aria-pressed="${filtroAlertas === id}">${nombre}<span class="n">${n}</span></button>`).join("")}</div>
      ${registro || vacio}
      <p class="pie">El historial guarda fecha, sitio, categoría, explicación breve y acción, nunca el contenido de las páginas. Un bloqueo no demuestra qué vio la persona.
        ${senior_no_compartidas ? `Hay ${senior_no_compartidas} alerta(s) de Guardian Senior que su usuario no ha compartido: son privadas y no se muestran aquí.` : ""}</p>`;
  },

  async solicitudes() {
    const lista = await api("GET", "/solicitudes");
    const ESTADOS = {
      pendiente: sello("aviso", "reloj", "Pendiente"),
      aprobada: sello("bueno", "ok", "Sitio permitido"),
      rechazada: sello("critico", "bloquear", "Restricción mantenida"),
    };
    const fila = (s) => `<li class="evento">
      <time datetime="${new Date(s.creado * 1000).toISOString()}">${hora(s.creado)}</time>
      <span class="icono">${ICONOS.mensaje}</span>
      <div>
        <div class="sitio-linea"><h3 class="sitio">${esc(s.dominio)}</h3>${ESTADOS[s.estado] || ""}</div>
        <p class="meta-linea">${esc(s.dispositivo)} · ${dia(s.creado)} · detectado como ${esc(CATEGORIAS[s.categoria] || "sin categoría")}</p>
        <blockquote class="motivo">${esc(s.motivo)}</blockquote>
        ${s.estado === "pendiente" ? "" : `<div class="evento-acciones"><button class="texto icono-solo" data-a="solicitud-borrar" data-id="${s.id}" aria-label="Borrar solicitud de ${esc(s.dominio)}">${ICONOS.papelera}</button></div>`}
        ${s.estado === "pendiente" ? `<div class="acciones">
          <button data-a="resolver" data-aprobar="1" data-id="${s.id}">Permitir este sitio</button>
          <button class="secundario" data-a="resolver" data-aprobar="0" data-id="${s.id}">Mantener la restricción</button></div>` : ""}
      </div>
    </li>`;
    const grupo = (titulo, items) => (items.length ? `<h2 class="dia">${titulo}</h2><ul class="registro">${items.map(fila).join("")}</ul>` : "");
    const pendientes = lista.filter((s) => s.estado === "pendiente");
    const resueltas = lista.filter((s) => s.estado !== "pendiente");
    return `<h1>Solicitudes de acceso</h1>
      <p class="guia">Cuando el menor pide revisar un sitio detenido, la página sigue restringida hasta que respondas.</p>
      ${lista.length ? grupo("Pendientes", pendientes) + grupo("Resueltas", resueltas)
        : `<div class="vacio">${ICONOS.mensaje}<p><strong>Sin solicitudes.</strong></p><p>Aparecen aquí cuando el menor pulsa "Pedir revisión" en una página detenida.</p></div>`}`;
  },

  async reglas() {
    const [reglas, ordenes, cfg] = await Promise.all([api("GET", "/reglas"), api("GET", "/ordenes"), api("GET", "/config")]);
    const opciones = (actual) => ["bloquear", "advertir", "permitir"].map((o) => `<option ${o === actual ? "selected" : ""}>${o}</option>`).join("");
    const ORIGEN = { responsable: "Responsable", solicitud: "Solicitud aprobada" };
    const filasReglas = reglas.map((r) => `<tr><td class="fuerte">${esc(r.dominio)}</td>
      <td>${r.accion === "bloquear" ? sello("critico", "bloquear", "Bloquear") : sello("bueno", "ok", "Permitir")}</td>
      <td>${esc(ORIGEN[r.origen] || r.origen)}</td><td class="num">${fechaHora(r.creado)}</td>
      <td class="fin"><button class="texto" data-a="regla-borrar" data-id="${r.id}">Quitar</button></td></tr>`).join("");
    const TIPOS = { bloquear_dominio: "Bloquear dominio", permitir_dominio: "Permitir dominio", quitar_regla: "Quitar regla", aviso: "Aviso al dispositivo" };
    const filasOrdenes = ordenes.map((o) => `<tr><td>${esc(TIPOS[o.tipo] || o.tipo)}</td><td class="fuerte">${esc(o.detalle)}</td><td>${esc(o.dispositivo)}</td>
      <td>${o.estado === "aplicada" ? sello("bueno", "ok", `Aplicada a las ${hora(o.aplicado)}`) : sello("aviso", "reloj", "Pendiente de confirmación")}</td>
      <td class="num">${fechaHora(o.creado)}</td></tr>`).join("");
    const destinos = estado.dispositivos.filter((d) => d.estado === "activo").map((d) => `<option value="${d.id}">${esc(d.nombre)}</option>`).join("");
    return `<h1>Reglas y órdenes</h1>
      <section class="tarjeta"><h2>Reglas de dominio</h2>
        <form class="formulario" data-form="regla">
          <div><label for="r-dom">Dominio</label><input id="r-dom" name="dominio" placeholder="ejemplo.com" required></div>
          <div><label for="r-acc">Acción</label><select id="r-acc" name="accion"><option>bloquear</option><option>permitir</option></select></div>
          <button type="submit">Añadir regla</button>
        </form>
        ${filasReglas ? `<div class="tabla-scroll"><table><thead><tr><th>Dominio</th><th>Acción</th><th>Origen</th><th class="num">Creada</th><th></th></tr></thead>
          <tbody>${filasReglas}</tbody></table></div>` : `<p class="guia hueco">Sin reglas todavía. Una regla de dominio se aplica al instante, sin esperar el análisis de la IA.</p>`}
      </section>
      <section class="tarjeta"><h2>Órdenes enviadas</h2>
        <p class="guia">Una orden solo figura como aplicada cuando el componente local confirma que la cargó.</p>
        ${filasOrdenes ? `<div class="tabla-scroll"><table><thead><tr><th>Orden</th><th>Detalle</th><th>Dispositivo</th><th>Estado</th><th class="num">Enviada</th></tr></thead>
          <tbody>${filasOrdenes}</tbody></table></div>` : `<p class="guia hueco">Aún no se ha enviado ninguna orden.</p>`}
      </section>
      <section class="tarjeta"><h2>Guardian Kids: acción por categoría</h2>
        <dl class="props">
          <div><dt><label for="c-ap">Apuestas</label></dt><dd><select id="c-ap" name="accion_apuestas" data-config>${opciones(cfg.accion_apuestas)}</select></dd></div>
          <div><dt><label for="c-sx">Contenido sexual explícito</label></dt><dd><select id="c-sx" name="accion_sexual_explicito" data-config>${opciones(cfg.accion_sexual_explicito)}</select></dd></div>
        </dl>
        <p class="guia">Se guarda al cambiar. Guardian Senior no bloquea: muestra una advertencia ante posibles engaños y la persona decide.</p>
      </section>
      <section class="tarjeta"><h2>Aviso al dispositivo</h2>
        <form class="formulario" data-form="aviso">
          <div><label for="av-d">Dispositivo</label><select id="av-d" name="dispositivo_id">${destinos}</select></div>
          <div class="crece"><label for="av-t">Texto</label><input id="av-t" name="texto" maxlength="200" required></div>
          <button type="submit">Enviar aviso</button>
        </form>
      </section>
      <section class="tarjeta"><h2>Dominios que nunca se inspeccionan</h2>
        <form class="formulario" data-form="no-inspeccionar">
          <div class="crece"><label for="ni">Separados por coma</label>
          <input id="ni" name="no_inspeccionar" value="${esc(cfg.no_inspeccionar)}" placeholder="mibanco.com, portal-salud.com"></div>
          <button class="secundario" type="submit">Guardar</button>
        </form>
        <p class="guia">En estos dominios el proxy no descifra HTTPS y solo aplica reglas de dominio. Úsalo para bancos y servicios de salud.</p>
      </section>
      <section class="tarjeta"><h2>Conservación de datos</h2>
        <dl class="props">
          <div><dt><label for="ret">Días que se conservan alertas y actividad</label></dt>
            <dd><input id="ret" name="retencion_dias" type="number" min="1" max="30" value="${esc(cfg.retencion_dias)}" data-config></dd></div>
        </dl>
        <p class="guia">Se guarda al cambiar. Pasado ese plazo los registros se borran solos. El texto de las páginas nunca se guarda.</p>
      </section>`;
  },

  async bienestar() {
    const activos = estado.dispositivos.filter((d) => d.estado === "activo");
    if (!activos.length) return `<h1>Bienestar digital</h1><p class="vacio">No hay dispositivos activos.</p>`;
    if (!activos.some((d) => d.id === dispositivoBienestar)) dispositivoBienestar = activos[0].id;
    const b = await api("GET", `/bienestar/${dispositivoBienestar}`);
    const selector = activos.map((d) => `<option value="${d.id}" ${d.id === dispositivoBienestar ? "selected" : ""}>${esc(d.nombre)}</option>`).join("");
    const hayDemo = b.semana.some((d) => d.origen === "demo");
    const fuenteIA = !resumenIA ? ""
      : resumenIA.origen === "ia"
        ? `<div class="fuente"><p class="fuente-titulo">${sello("aviso", "chispa", `Resumen generado por IA · ${esc(resumenIA.proveedor)} · ${esc(resumenIA.modelo)}`)}</p>
           <p>${esc(resumenIA.texto)}</p><p class="guia">Es una orientación basada en las mediciones, no un diagnóstico.</p></div>`
        : `<div class="fuente"><p class="fuente-titulo">${sello("", "no_evaluado", `IA no disponible: ${esc(FALLOS[resumenIA.motivo] || resumenIA.motivo)}`)}</p>
           <p class="guia">Se mantiene la sugerencia calculada por el software.</p></div>`;
    return `<div class="cabecera"><h1>Bienestar digital</h1>
        <div class="en-linea"><label for="b-disp">Dispositivo</label><select id="b-disp">${selector}</select></div></div>
      <p class="guia">${b.midiendo ? `<span class="estado bueno"><i class="punto"></i>Midiendo ahora</span>` : `<span class="estado aviso"><i class="punto hueco"></i>Sin mediciones recientes</span>`}
        Actividad estimada con el último evento de teclado o ratón; ${b.umbral_inactividad_seg} s sin entrada cuentan como inactividad.
        No registra teclas, capturas ni contenido, y no demuestra atención continua.</p>
      <dl class="datos tarjeta">
        <div><dt>Tiempo activo estimado hoy</dt><dd>${duracion(b.hoy.activo_seg)}</dd><dd class="nota">Límite configurado: ${b.limite_diario_min} min</dd></div>
        <div><dt>Sesión actual</dt><dd>${duracion(b.hoy.sesion_actual_seg)}</dd><dd class="nota">Pausa sugerida cada ${b.intervalo_pausa_min} min</dd></div>
        <div><dt>Sesiones hoy</dt><dd>${b.hoy.sesiones.length}</dd><dd class="nota">Periodos de actividad continua</dd></div>
        <div><dt>Pausas hoy</dt><dd>${b.hoy.pausas.length}</dd><dd class="nota">${duracion(b.hoy.inactivo_seg)} de inactividad medida</dd></div>
      </dl>
      <section class="tarjeta"><h2>Actividad e inactividad de hoy</h2>${graficoHoy(b)}
        <div class="leyenda"><span><i style="background:var(--serie)"></i>Actividad</span><span><i style="background:var(--pausa)"></i>Inactividad medida</span><span>Sin color: sin medición</span></div>
      </section>
      <section class="tarjeta"><div class="cabecera"><h2>Tiempo activo por día, últimos 7 días</h2>
        <button class="texto" data-a="tabla">${verTabla ? "Ver gráfico" : "Ver como tabla"}</button></div>
        ${verTabla ? tablaSemana(b) : graficoSemana(b)}
        ${hayDemo ? `<p class="guia">Los días rayados son datos de ejemplo ficticios, no mediciones.</p>` : ""}
      </section>
      <section class="tarjeta"><h2>Resumen y sugerencia de pausa</h2>
        <div class="fuente"><p class="fuente-titulo">${sello("", "regla", "Medición del software")}</p><p>${esc(b.regla.texto)}</p></div>
        ${fuenteIA}
        <div class="acciones"><button data-a="resumen-ia">Ver sugerencia de descanso</button></div>
      </section>
      <section class="tarjeta"><h2>Intervalos y límites</h2>
        <form class="formulario" data-form="bienestar">
          <div><label for="b-um">Umbral de inactividad (s)</label><input id="b-um" name="umbral_inactividad_seg" type="number" min="5" max="3600" value="${b.umbral_inactividad_seg}"></div>
          <div><label for="b-in">Pausa sugerida cada (min)</label><input id="b-in" name="intervalo_pausa_min" type="number" min="1" max="480" value="${b.intervalo_pausa_min}"></div>
          <div><label for="b-li">Límite diario (min)</label><input id="b-li" name="limite_diario_min" type="number" min="1" max="1440" value="${b.limite_diario_min}"></div>
          <button type="submit">Guardar</button>
        </form>
        <div class="acciones">
          <button class="texto" data-a="demo-sembrar">Cargar datos de ejemplo (6 días)</button>
          ${hayDemo ? `<button class="texto" data-a="demo-borrar">Quitar datos de ejemplo</button>` : ""}
        </div>
      </section>`;
  },

  async dispositivos() {
    const l = estado.licencia;
    const { direccion: red, publica } = estado.red;
    const alcanzable = red || publica;
    const en = estado.enlace;
    if (enlaceNuevo && en?.vence !== enlaceNuevo.vence) enlaceNuevo = null;
    const KIDS = {
      sin_perfil: sello("", "no_evaluado", "Sin perfil"),
      pendiente: sello("aviso", "reloj", "Pendiente de revisión humana"),
      aprobado: sello("bueno", "ok", "Aprobado"),
      rechazado: sello("critico", "bloquear", "Rechazado: no es menor de edad"),
    };
    const tarjetas = estado.dispositivos.map((d) => {
      const revocado = d.estado === "revocado";
      return `<section class="tarjeta">
        <div class="cabecera"><h2>${esc(d.nombre)}</h2>${chipConexion(d)}</div>
        <dl class="props">
          <div><dt>Modalidad</dt><dd>${d.perfil === "kids" ? "Guardian Kids" : "Guardian Senior"}</dd></div>
          <div><dt>Perfil Kids</dt><dd>${KIDS[d.kids_estado]}${d.kids_alias ? `<span class="nota">${esc(d.kids_alias)} · nacimiento declarado ${esc(d.kids_nacimiento)}</span>` : ""}</dd></div>
          <div><dt>HTTPS</dt><dd>${d.mitm ? "Inspección con la CA local" : "Solo dominio"}</dd></div>
          <div><dt>Medición de actividad</dt><dd>${d.medicion ? sello("bueno", "ok", "Activa") : sello("aviso", "reloj", "No disponible")}</dd></div>
        </dl>
        ${revocado ? "" : `<div class="acciones">
          ${d.perfil === "kids" ? `<button class="secundario" data-a="perfil" data-perfil="senior" data-id="${d.id}">Cambiar a Guardian Senior</button>`
            : `<button class="secundario" data-a="perfil" data-perfil="kids" data-id="${d.id}" ${d.kids_estado === "aprobado" ? "" : "disabled"}>Cambiar a Guardian Kids</button>`}
          ${d.kids_estado === "pendiente" ? `<button data-a="kids-revisar" data-aprobar="1" data-id="${d.id}">Aprobar perfil Kids</button>
            <button class="texto" data-a="kids-revisar" data-aprobar="0" data-id="${d.id}">Rechazar</button>` : ""}
          <button class="texto peligro" data-a="revocar" data-id="${d.id}">Revocar credencial</button>
        </div>
        <details class="mas"><summary>${ICONOS.flecha}Solicitar un perfil Kids nuevo</summary>
          <form class="formulario" data-form="kids" data-id="${d.id}">
            <div><label for="k-a-${d.id}">Alias del menor</label><input id="k-a-${d.id}" name="alias" maxlength="60" required></div>
            <div><label for="k-n-${d.id}">Fecha de nacimiento</label><input id="k-n-${d.id}" name="nacimiento" type="date" required></div>
            <button class="secundario" type="submit">Solicitar perfil</button>
          </form>
          <p class="guia">Guardian Kids es solo para menores. La fecha declarada no basta: el alta queda pendiente hasta la revisión, y los perfiles adultos se rechazan.</p>
        </details>`}
      </section>`;
    });
    return `<h1>Dispositivos y licencias</h1>
      <dl class="datos tarjeta">
        <div><dt>Dispositivos con licencia</dt><dd>${l.usados} de ${l.cupos}</dd><dd class="nota">Cupos del plan</dd></div>
        <div><dt>Tarifa</dt><dd>US$${l.precio_usd}</dd><dd class="nota">Por dispositivo al mes</dd></div>
        <div><dt>Total mensual</dt><dd>US$${l.total_mensual_usd}</dd><dd class="nota">Precio tentativo; la demostración no procesa pagos</dd></div>
      </dl>
      ${tarjetas.join("")}
      <section class="tarjeta"><h2>Añadir otros equipos</h2>
        ${alcanzable ? `${en ? `<div class="fuente">
            <p class="fuente-titulo">${sello("bueno", "ok", `Enlace de instalación activo hasta el ${fechaHora(en.vence)} · ${en.usos === 1 ? "1 equipo vinculado" : `${en.usos} equipos vinculados`}`)}</p>
            ${enlaceNuevo ? `<p class="mono">${esc(enlaceNuevo.url)}</p>` : `<p class="guia">El enlace solo se muestra al crearlo. Si ya no lo tienes, crea otro: el anterior deja de servir.</p>`}
            <div class="acciones">
              ${enlaceNuevo ? `<button data-a="copiar-enlace">Copiar enlace</button>${navigator.share ? `<button class="secundario" data-a="compartir-enlace">Compartir</button>` : ""}` : ""}
              <button class="secundario" data-a="enlace-crear">Crear otro enlace</button>
              <button class="texto peligro" data-a="enlace-anular">Anular enlace</button>
            </div></div>`
          : `<p>Crea un enlace y envíalo a quien vaya a instalar Guardian. Sirve para varios equipos durante 24 horas.</p>
            <div class="acciones"><button data-a="enlace-crear">Crear enlace de instalación</button></div>`}
          <p class="guia">Quien abra el enlace descarga Guardian ya vinculado a esta cuenta. Cada equipo aparece aquí al instalarlo, empieza en Guardian Senior y ocupa un cupo del plan; puedes revocarlo cuando quieras.</p>`
        : `<p>Para crear un enlace de instalación, este equipo tiene que ser alcanzable desde los demás: con una dirección pública o dentro de la red local.</p>`}
        <details class="mas" data-id="alcance" ${abiertas.has("alcance") || !alcanzable ? "open" : ""}><summary>${ICONOS.flecha}Cómo llegan los otros equipos a este</summary>
          <form class="formulario" data-form="publica">
            <div><label for="d-pub">Dirección pública</label><input id="d-pub" name="direccion_publica" type="url" size="38" placeholder="https://guardian.tu-dominio.com" value="${esc(publica || "")}"></div>
            <button class="secundario" type="submit">Guardar</button>
          </form>
          <p class="guia">Con un dominio propio y un túnel, los equipos se vinculan desde cualquier red y la comunicación va cifrada. El túnel debe apuntar a la puerta de equipos de este programa, que no incluye el panel. Los pasos están en la guía de uso.</p>
          ${red ? `<p>${sello("bueno", "ok", `También acepta equipos de la red local en ${esc(red)}`)}</p>
            <div class="acciones"><button class="texto" data-a="red" data-activar="0">Dejar de aceptar equipos de la red local</button></div>`
          : `<div class="acciones"><button class="secundario" data-a="red" data-activar="1">Aceptar equipos de la red local</button></div>
            <p class="guia">Sin dominio, sirve dentro de la misma red. Windows puede pedir permiso al firewall: permite el acceso en redes privadas.</p>`}
        </details>
        <div class="mas"><form class="formulario" data-form="cupos">
          <div><label for="d-cup">Cupos del plan</label><input id="d-cup" name="licencia_cupos" type="number" min="1" max="50" value="${l.cupos}"></div>
          <button class="secundario" type="submit">Cambiar plan</button>
        </form></div>
      </section>
      <section class="tarjeta"><h2>Cuenta del responsable</h2>
        <form class="formulario" data-form="clave">
          <div><label for="cl-a">Contraseña actual</label><input id="cl-a" name="actual" type="password" autocomplete="current-password" required></div>
          <div><label for="cl-n">Contraseña nueva</label><input id="cl-n" name="nueva" type="password" autocomplete="new-password" minlength="8" required></div>
          <button class="secundario" type="submit">Cambiar contraseña</button>
        </form>
      </section>`;
  },

  async ia() {
    const uso = await api("GET", "/uso_ia");
    const proveedores = estado.proveedores.map((p) => {
      const enUso = p.nombre === estado.proveedor_activo;
      const precio = p.precio_in || p.precio_out ? `US$${p.precio_in} entrada · US$${p.precio_out} salida por millón de tokens` : "precio sin definir";
      return `<div class="proveedor">
        <div class="sitio-linea"><h3 class="sitio">${NOMBRES_IA[p.nombre]}</h3>
          <div class="en-linea">${p.configurado ? sello("bueno", "ok", "Configurado") : sello("aviso", "reloj", p.tiene_clave ? "Falta el modelo" : "Falta la clave")}
            ${enUso ? sello("bueno", "punto", "En uso") : p.configurado ? `<button class="texto" data-a="proveedor" data-nombre="${p.nombre}">Usar para los análisis</button>` : ""}</div></div>
        <p class="meta-linea">Modelo: ${p.modelo ? `<span class="mono">${esc(p.modelo)}</span>` : "sin definir"} · ${precio}</p>
        <details class="mas" data-id="ia-${p.nombre}" ${abiertas.has(`ia-${p.nombre}`) ? "open" : ""}><summary>${ICONOS.flecha}Configurar</summary>
          <form class="formulario" data-form="proveedor" data-nombre="${p.nombre}" autocomplete="off">
            <div class="crece"><label for="ia-c-${p.nombre}">Clave de API</label>
              <input id="ia-c-${p.nombre}" name="clave" type="password" autocomplete="off" placeholder="${p.tiene_clave ? "Guardada. Escribe otra para reemplazarla" : "Pega aquí la clave"}"></div>
            <div><label for="ia-m-${p.nombre}">Modelo</label><input id="ia-m-${p.nombre}" name="modelo" value="${esc(p.modelo)}"></div>
            <div><label for="ia-pi-${p.nombre}">US$ por millón, entrada</label><input id="ia-pi-${p.nombre}" name="precio_in" type="number" min="0" max="1000" step="0.01" value="${p.precio_in}"></div>
            <div><label for="ia-po-${p.nombre}">US$ por millón, salida</label><input id="ia-po-${p.nombre}" name="precio_out" type="number" min="0" max="1000" step="0.01" value="${p.precio_out}"></div>
            <button type="submit">Guardar</button>
          </form>
        </details>
      </div>`;
    }).join("");
    const filas = uso.por_modelo.map((u) => `<tr><td class="fuerte">${esc(u.proveedor)}</td><td class="mono">${esc(u.modelo)}</td>
      <td class="num">${u.llamadas}</td><td class="num">${u.correctas}</td><td class="num">${u.latencia_media_ms ?? "sin datos"}</td>
      <td class="num">${u.tokens_in}</td><td class="num">${u.tokens_out}</td><td class="num">${dolares(u.costo_usd)}</td></tr>`).join("");
    const noEvaluadas = uso.fallos.reduce((n, f) => n + f.veces, 0);
    const fallos = uso.fallos.map((f) => `<li>${esc(FALLOS[f.resultado] || f.resultado)}: ${f.veces}</li>`).join("");
    const total = uso.por_modelo.reduce((n, u) => n + u.costo_usd, 0);
    return `<h1>IA y operación</h1>
      <section class="tarjeta"><h2>Proveedores</h2>
        <p class="guia">Se consulta un proveedor por análisis. Las claves se guardan solo en el servidor: el panel no vuelve a mostrarlas y el componente local no las recibe.</p>
        ${proveedores}
      </section>
      <dl class="datos tarjeta">
        <div><dt>Análisis de páginas en 24 h</dt><dd>${uso.ultimas_24h} de ${uso.limite_diario}</dd><dd class="nota">Límite diario para controlar el costo</dd></div>
        <div><dt>Resultados reutilizables</dt><dd>${uso.resultados_en_cache}</dd><dd class="nota">Mismo texto, perfil, proveedor y modelo</dd></div>
        <div><dt>Consultas no evaluadas</dt><dd>${noEvaluadas}</dd><dd class="nota">Fallos, rechazos o respuestas inválidas</dd></div>
        <div><dt>Phishing conocido</dt><dd>${uso.phishing_conocidos}</dd><dd class="nota">Direcciones de la lista pública OpenPhish</dd></div>
        <div><dt>Costo estimado acumulado</dt><dd>${dolares(total)}</dd><dd class="nota">Tokens registrados por la tarifa configurada</dd></div>
      </dl>
      <section class="tarjeta"><h2>Lista pública de phishing</h2>
        <dl class="props">
          <div><dt><label for="lp">Avisar al instante de direcciones ya reportadas</label></dt>
            <dd><select id="lp" name="lista_phishing" data-config><option value="1" ${uso.lista_phishing ? "selected" : ""}>Sí</option><option value="0" ${uso.lista_phishing ? "" : "selected"}>No</option></select></dd></div>
        </dl>
        <p class="guia">Guardian descarga cada hora la lista comunitaria de OpenPhish. Una dirección que figura ahí se advierte sin consultar a la IA. Las demás páginas se siguen analizando.</p>
      </section>
      <section class="tarjeta"><h2>Uso por modelo</h2>
        ${filas ? `<div class="tabla-scroll"><table><thead><tr><th>Proveedor</th><th>Modelo</th><th class="num">Consultas</th><th class="num">Válidas</th>
          <th class="num">Latencia media (ms)</th><th class="num">Tokens de entrada</th><th class="num">Tokens de salida</th><th class="num">Costo estimado</th></tr></thead>
          <tbody>${filas}</tbody></table></div>` : `<p class="guia hueco">Todavía no hay consultas. Aparecen cuando el proxy envía la primera página a analizar.</p>`}
        ${fallos ? `<h3>Motivos de las no evaluadas</h3><ul class="lista">${fallos}</ul>` : ""}
      </section>`;
  },

  async evaluacion() {
    const e = await api("GET", "/evaluacion");
    const detalle = corridaAbierta ? await api("GET", `/evaluacion/${corridaAbierta}`) : [];
    const configurados = estado.proveedores.filter((p) => p.configurado);
    const RESULTADOS = {
      acierto: ["bueno", "ok", "Acierto"],
      falsa_alarma: ["aviso", "advertir", "Falsa alarma"],
      riesgo_omitido: ["critico", "bloquear", "Riesgo omitido"],
      categoria_distinta: ["aviso", "advertir", "Otra categoría"],
      no_evaluado: ["", "no_evaluado", "No evaluado"],
    };
    const aciertos = (r) => {
      const texto = `${r.aciertos} de ${r.total}`;
      if (r.conjunto !== "reservado" || r.total !== 20) return `<strong>${texto}</strong>`;
      return r.aciertos >= 18 ? sello("bueno", "ok", `${texto} · meta cumplida`) : sello("critico", "bloquear", `${texto} · bajo la meta de 18`);
    };
    const filas = e.corridas.map((r) => `<tr>
      <td class="num">${fechaHora(r.ts)}</td><td><span class="fuerte">${esc(r.proveedor)}</span> <span class="mono nota">${esc(r.modelo)}</span></td>
      <td>${esc(r.conjunto)}</td><td>${aciertos(r)}</td>
      <td class="num">${r.falsas_alarmas}</td><td class="num">${r.riesgos_omitidos}</td><td class="num">${r.categoria_distinta}</td><td class="num">${r.no_evaluados}</td>
      <td class="num">${r.latencia_media_ms ?? "sin datos"}</td><td class="num">${dolares(r.costo_usd)}</td>
      <td class="fin"><button class="texto" data-a="corrida-ver" data-corrida="${esc(r.corrida)}">${corridaAbierta === r.corrida ? "Ocultar casos" : "Ver casos"}</button>
        <a class="texto" href="/api/evaluacion/${encodeURIComponent(r.corrida)}/csv" download>CSV</a>
        <button class="texto" data-a="corrida-borrar" data-corrida="${esc(r.corrida)}">Borrar</button></td></tr>`).join("");
    const filasDetalle = detalle.map((d) => `<tr><td class="fuerte">${esc(d.caso)}</td><td>${esc(d.perfil)}</td><td>${esc(d.tipo)}</td>
      <td>${esc(CATEGORIAS[d.esperado] || d.esperado)}</td><td>${esc(CATEGORIAS[d.obtenido] || FALLOS[d.obtenido] || d.obtenido)}</td>
      <td>${sello(...(RESULTADOS[d.resultado] || ["", "", d.resultado]))}</td><td>${esc(d.titulo || "")}</td></tr>`).join("");
    const a = e.avance;
    return `<h1>Evaluación de modelos</h1>
      <p class="guia">Cada conjunto tiene ${e.casos.reservado} páginas ficticias con etiquetas acordadas por el equipo. El conjunto de ajuste sirve para afinar las instrucciones;
        el reservado mide el resultado final y no debe usarse para ajustar. Meta del proyecto: 18 aciertos de 20 en el reservado, por modelo.</p>
      <section class="tarjeta"><h2>Nueva ejecución</h2>
        ${a.en_curso ? `<p>${sello("aviso", "reloj", `Evaluando con ${esc(a.proveedor)}, conjunto ${esc(a.conjunto)}: ${a.hechos} de ${a.total} casos`)}</p>
          <progress value="${a.hechos}" max="${a.total}"></progress>`
        : configurados.length ? `<form class="formulario" data-form="evaluar">
          <div><label for="ev-p">Proveedor</label><select id="ev-p" name="proveedor">${configurados.map((p) => `<option value="${p.nombre}">${NOMBRES_IA[p.nombre]} (${esc(p.modelo)})</option>`).join("")}</select></div>
          <div><label for="ev-c">Conjunto</label><select id="ev-c" name="conjunto"><option value="ajuste">Ajuste (20 casos)</option><option value="reservado">Reservado (20 casos)</option></select></div>
          <button type="submit">Ejecutar evaluación</button>
        </form><p class="guia hueco">Cada ejecución hace 20 consultas nuevas al proveedor, sin reutilizar resultados.</p>`
        : `<p class="guia">Ningún proveedor tiene clave y modelo. Configúralos en "IA y operación".</p>`}
      </section>
      <section class="tarjeta"><h2>Ejecuciones</h2>
        ${filas ? `<div class="tabla-scroll"><table><thead><tr><th class="num">Fecha</th><th>Proveedor y modelo</th><th>Conjunto</th><th>Aciertos</th>
          <th class="num">Falsas alarmas</th><th class="num">Riesgos omitidos</th><th class="num">Otra categoría</th><th class="num">No evaluados</th>
          <th class="num">Latencia media (ms)</th><th class="num">Costo</th><th></th></tr></thead><tbody>${filas}</tbody></table></div>`
        : `<p class="guia hueco">Aún no hay ejecuciones. Empieza por el conjunto de ajuste.</p>`}
      </section>
      ${filasDetalle ? `<section class="tarjeta"><h2>Casos de la ejecución ${esc(corridaAbierta)}</h2>
        <div class="tabla-scroll"><table><thead><tr><th>Caso</th><th>Perfil</th><th>Tipo</th><th>Esperado</th><th>Obtenido</th><th>Resultado</th><th>Página</th></tr></thead>
        <tbody>${filasDetalle}</tbody></table></div></section>` : ""}`;
  },
};

function graficoSemana(b) {
  const W = 680, H = 250, izq = 44, der = 16, sup = 26, inf = 34;
  const mins = b.semana.map((d) => minutos(d.activo_seg));
  const tope = Math.max(...mins, b.limite_diario_min, 30) * 1.12;
  const y = (m) => sup + (H - sup - inf) * (1 - m / tope);
  const paso = (W - izq - der) / 7, ancho = 34;
  const indiceMax = mins.indexOf(Math.max(...mins));
  const marcas = [0, 0.5, 1].map((f) => Math.round((tope / 1.12) * f / 10) * 10);
  const rejilla = marcas.map((m) => `<line x1="${izq}" x2="${W - der}" y1="${y(m)}" y2="${y(m)}" stroke="var(--linea)"/>
    <text x="${izq - 8}" y="${y(m) + 4}" text-anchor="end">${m}</text>`).join("");
  const barras = b.semana.map((d, i) => {
    const m = mins[i], x = izq + paso * i + (paso - ancho) / 2, alto = Math.max(y(0) - y(m), m ? 2 : 0), r = Math.min(4, alto);
    const forma = `M${x},${y(0)} V${y(0) - alto + r} Q${x},${y(0) - alto} ${x + r},${y(0) - alto} H${x + ancho - r} Q${x + ancho},${y(0) - alto} ${x + ancho},${y(0) - alto + r} V${y(0)} Z`;
    const origen = d.origen === "demo" ? "datos de ejemplo" : d.origen === "medido" ? "medido" : "sin datos";
    const etiqueta = i === indiceMax || i === 6 ? `<text class="valor" x="${x + ancho / 2}" y="${y(0) - alto - 6}" text-anchor="middle">${m} min</text>` : "";
    return `<g data-tip="${esc(`${d.dia} ${d.fecha} · ${m} min activos · ${origen}`)}">
      <rect x="${izq + paso * i}" y="${sup}" width="${paso}" height="${H - sup - inf}" fill="transparent"/>
      ${m ? `<path d="${forma}" fill="${d.origen === "demo" ? "url(#rayado)" : "var(--serie)"}"/>` : ""}${etiqueta}
      <text x="${x + ancho / 2}" y="${H - 12}" text-anchor="middle">${d.dia}${i === 6 ? " (hoy)" : ""}</text></g>`;
  }).join("");
  return `<svg class="grafico" viewBox="0 0 ${W} ${H}" role="img" aria-label="Minutos de actividad estimada por día en los últimos 7 días">
    <defs><pattern id="rayado" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
      <rect width="6" height="6" fill="var(--serie)" opacity=".35"/><rect width="2.5" height="6" fill="var(--serie)"/></pattern></defs>
    ${rejilla}
    <line x1="${izq}" x2="${W - der}" y1="${y(b.limite_diario_min)}" y2="${y(b.limite_diario_min)}" stroke="var(--tinta-2)" stroke-dasharray="5 4"/>
    <text x="${W - der}" y="${y(b.limite_diario_min) - 6}" text-anchor="end">Límite diario: ${b.limite_diario_min} min</text>
    <line x1="${izq}" x2="${W - der}" y1="${y(0)}" y2="${y(0)}" stroke="var(--eje)"/>
    <text x="${izq - 8}" y="14" text-anchor="end">min</text>${barras}</svg>`;
}

function tablaSemana(b) {
  const ORIGEN = { demo: "Datos de ejemplo", medido: "Medido", sin_datos: "Sin datos" };
  return `<div class="tabla-scroll"><table><thead><tr><th>Día</th><th>Fecha</th><th class="num">Minutos activos</th><th>Origen</th></tr></thead><tbody>
    ${b.semana.map((d) => `<tr><td>${d.dia}</td><td>${d.fecha}</td><td class="num">${minutos(d.activo_seg)}</td><td>${ORIGEN[d.origen]}</td></tr>`).join("")}
  </tbody></table></div>`;
}

function graficoHoy(b) {
  const W = 680, H = 74, izq = 8, der = 8, arriba = 10, alto = 26;
  const inicioDia = new Date(b.ahora * 1000).setHours(0, 0, 0, 0) / 1000;
  const x = (ts) => izq + ((ts - inicioDia) / 86400) * (W - izq - der);
  const tramo = (t, tipo) => {
    const ancho = Math.max(x(t.fin) - x(t.inicio), 2);
    const nombre = tipo === "activo" ? "Actividad" : "Inactividad";
    return `<rect data-tip="${nombre} ${hora(t.inicio)}–${hora(t.fin)} · ${duracion(t.seg)}" x="${x(t.inicio)}" y="${arriba}" width="${ancho}" height="${alto}" rx="3"
      fill="var(--${tipo === "activo" ? "serie" : "pausa"})" stroke="var(--superficie)" stroke-width="1"/>`;
  };
  const horas = [0, 6, 12, 18, 24].map((h) => `<line x1="${x(inicioDia + h * 3600)}" x2="${x(inicioDia + h * 3600)}" y1="${arriba + alto}" y2="${arriba + alto + 6}" stroke="var(--eje)"/>
    <text x="${x(inicioDia + h * 3600)}" y="${H - 6}" text-anchor="${h === 0 ? "start" : h === 24 ? "end" : "middle"}">${String(h).padStart(2, "0")}:00</text>`).join("");
  return `<svg class="grafico" viewBox="0 0 ${W} ${H}" role="img" aria-label="Línea de tiempo de actividad e inactividad de hoy">
    <rect x="${izq}" y="${arriba}" width="${W - izq - der}" height="${alto}" rx="4" fill="var(--neutro-fondo)"/>
    ${b.hoy.pausas.map((t) => tramo(t, "inactivo")).join("")}${b.hoy.sesiones.map((t) => tramo(t, "activo")).join("")}
    <line x1="${x(b.ahora)}" x2="${x(b.ahora)}" y1="${arriba - 6}" y2="${arriba + alto + 6}" stroke="var(--tinta)" stroke-width="2"/>${horas}</svg>`;
}

const tooltip = $("#tooltip");
document.addEventListener("mousemove", (ev) => {
  const el = ev.target.closest?.("[data-tip]");
  if (!el) return (tooltip.hidden = true);
  tooltip.textContent = el.dataset.tip;
  tooltip.hidden = false;
  tooltip.style.left = `${Math.min(ev.clientX + 14, innerWidth - tooltip.offsetWidth - 8)}px`;
  tooltip.style.top = `${ev.clientY + 16}px`;
});

const ACCIONES_UI = {
  bloquear: (d) => accion(() => api("POST", `/alertas/${d.id}/bloquear_dominio`), "Orden de bloqueo enviada. Queda pendiente hasta que el dispositivo la confirme."),
  revision: (d) => accion(() => api("POST", `/alertas/${d.id}/revision`, { valor: d.valor }), "Revisión registrada."),
  borrar: (d) => accion(() => api("DELETE", `/alertas/${d.id}`), "Alerta borrada."),
  "borrar-todo": () => confirm("¿Borrar todo el historial de alertas visible?") && accion(() => api("DELETE", "/alertas"), "Historial borrado."),
  resolver: (d) => accion(() => api("POST", `/solicitudes/${d.id}/resolver`, { aprobar: d.aprobar === "1" }), d.aprobar === "1" ? "Sitio permitido. La orden queda pendiente de confirmación." : "Se mantiene la restricción."),
  "regla-borrar": (d) => accion(() => api("DELETE", `/reglas/${d.id}`), "Regla quitada."),
  tabla: () => { verTabla = !verTabla; refrescar(true); },
  filtro: (d) => { filtroAlertas = d.filtro; refrescar(true); },
  "solicitud-borrar": (d) => accion(() => api("DELETE", `/solicitudes/${d.id}`), "Solicitud borrada."),
  "corrida-ver": (d) => { corridaAbierta = corridaAbierta === d.corrida ? null : d.corrida; refrescar(true); },
  "corrida-borrar": (d) => confirm("¿Borrar esta ejecución y sus resultados?") && accion(() => api("DELETE", `/evaluacion/${encodeURIComponent(d.corrida)}`), "Ejecución borrada."),
  ir: (d) => document.querySelector(`#nav button[data-seccion="${d.seccion}"]`).click(),
  "resumen-ia": async (d, boton) => {
    boton.disabled = true;
    boton.textContent = "Consultando…";
    try { resumenIA = await api("POST", `/bienestar/${dispositivoBienestar}/resumen`); } catch (e) { avisar(e.message); }
    refrescar(true);
  },
  "demo-sembrar": () => accion(() => api("POST", `/bienestar/${dispositivoBienestar}/demo`), "Datos de ejemplo cargados."),
  "demo-borrar": () => accion(() => api("DELETE", `/bienestar/${dispositivoBienestar}/demo`), "Datos de ejemplo quitados."),
  perfil: (d) => accion(() => api("POST", `/dispositivos/${d.id}/perfil`, { perfil: d.perfil }), "Modalidad cambiada."),
  "kids-revisar": (d) => accion(() => api("POST", `/dispositivos/${d.id}/kids/revisar`, { aprobar: d.aprobar === "1" }), "Revisión registrada."),
  revocar: (d) => confirm("¿Revocar la credencial de este dispositivo? Dejará de recibir reglas y de enviar datos.") && accion(() => api("POST", `/dispositivos/${d.id}/revocar`), "Credencial revocada."),
  proveedor: (d) => accion(() => api("POST", "/config", { proveedor_ia: d.nombre }), "Proveedor cambiado."),
  red: (d) => {
    const activar = d.activar === "1";
    if (!activar && !confirm("Los equipos instalados por enlace dejarán de comunicarse con este equipo hasta que vuelvas a activarlo. ¿Continuar?")) return;
    return accion(() => api("POST", "/red", { activar }), activar ? "Este equipo ya acepta otros equipos de la red local." : "Este equipo dejó de aceptar equipos de la red.");
  },
  "enlace-crear": async () => {
    if (estado.enlace && !confirm("El enlace anterior dejará de servir. Los equipos ya vinculados no cambian. ¿Crear uno nuevo?")) return;
    try {
      enlaceNuevo = await api("POST", "/enlace");
      await refrescar(true);
    } catch (e) { avisar(e.message); }
  },
  "enlace-anular": () => confirm("Nadie más podrá instalar con este enlace. Los equipos ya vinculados no cambian. ¿Anularlo?") && accion(() => api("DELETE", "/enlace"), "Enlace anulado."),
  "compartir-enlace": () => navigator.share({ title: "Guardian Family AI", text: "Instala Guardian en tu equipo con este enlace:", url: enlaceNuevo.url }).catch(() => {}),
  "copiar-enlace": async () => {
    try {
      await navigator.clipboard.writeText(enlaceNuevo.url);
      avisar("Enlace copiado.");
    } catch { avisar("No se pudo copiar. Selecciona el enlace y cópialo a mano."); }
  },
};

const FORMULARIOS = {
  regla: (f) => accion(() => api("POST", "/reglas", f), "Regla enviada. Queda pendiente hasta que el dispositivo la confirme."),
  "no-inspeccionar": (f) => accion(() => api("POST", "/config", f), "Lista guardada."),
  aviso: (f) => accion(() => api("POST", "/avisos", { dispositivo_id: Number(f.dispositivo_id), texto: f.texto }), "Aviso enviado."),
  bienestar: (f) => accion(() => api("POST", "/config", f), "Intervalos guardados."),
  cupos: (f) => accion(() => api("POST", "/config", f), "Plan actualizado."),
  evaluar: (f) => accion(() => api("POST", "/evaluacion", f), "Evaluación iniciada."),
  clave: (f) => accion(() => api("POST", "/cuenta/clave", f), "Contraseña cambiada."),
  proveedor: (f, form) => accion(() => api("POST", `/proveedores/${form.dataset.nombre}`, {
    clave: f.clave || undefined,
    modelo: f.modelo.trim() || undefined,
    precio_in: f.precio_in === "" ? undefined : Number(f.precio_in),
    precio_out: f.precio_out === "" ? undefined : Number(f.precio_out),
  }), "Proveedor guardado."),
  kids: (f, form) => accion(async () => {
    const r = await api("POST", `/dispositivos/${form.dataset.id}/kids`, f);
    avisar(r.kids_estado === "rechazado" ? "Perfil rechazado: la fecha corresponde a una persona adulta." : "Perfil pendiente de revisión humana.");
  }),
  publica: (f) => accion(() => api("POST", "/config", f), f.direccion_publica ? "Dirección pública guardada. Los enlaces nuevos la usarán." : "Dirección pública quitada."),
};

$("#vista").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-a]");
  if (b) ACCIONES_UI[b.dataset.a]?.(b.dataset, b);
});
$("#vista").addEventListener("submit", (ev) => {
  const form = ev.target.closest("form[data-form]");
  if (!form) return;
  ev.preventDefault();
  FORMULARIOS[form.dataset.form]?.(Object.fromEntries(new FormData(form)), form);
});
$("#vista").addEventListener("toggle", (ev) => {
  const id = ev.target.dataset?.id;
  if (!id) return;
  if (ev.target.open) abiertas.add(id);
  else abiertas.delete(id);
}, true);
$("#vista").addEventListener("change", (ev) => {
  if ("config" in ev.target.dataset) return accion(() => api("POST", "/config", { [ev.target.name]: ev.target.value }), "Guardado.");
  if (ev.target.id !== "b-disp") return;
  dispositivoBienestar = Number(ev.target.value);
  resumenIA = null;
  refrescar(true);
});

async function refrescar(forzar = false) {
  try {
    estado = await api("GET", "/estado");
  } catch {
    return;
  }
  detectarAlertaNueva();
  detectarEquipoNuevo();
  pintarMarco();
  const activo = document.activeElement;
  // No repintar mientras alguien escribe en un formulario: perderia lo tecleado.
  const escribiendo = !forzar && $("#vista").contains(activo) && ["INPUT", "SELECT", "TEXTAREA"].includes(activo.tagName);
  if (escribiendo) return;
  try {
    const html = await (vistas[seccion] || vistas.alertas)();
    // Repintar solo si algo cambio: evita cerrar desplegables y cortar animaciones cada 2 s.
    if (html !== ultimoHtml) $("#vista").innerHTML = ultimoHtml = html;
  } catch (e) {
    avisar(e.message);
  }
}

async function iniciar() {
  try {
    await api("GET", "/yo");
  } catch {
    return;
  }
  $("#acceso").hidden = true;
  $("#app").hidden = false;
  await refrescar(true);
  clearInterval(iniciar.reloj);
  iniciar.reloj = setInterval(() => document.hidden || refrescar(), 2000);
}
iniciar();
