// Ensayo del recorrido de demostracion con Guardian en marcha: abre cada pagina de prueba en un Edge sin ventana
// que pasa por el proxy, y comprueba que se detiene, se advierte o pasa segun la modalidad.
// Uso: node scripts/ensayo-demo.mjs [carpeta de datos]   (por defecto, la carpeta del proyecto)
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const raiz = path.resolve(process.argv[2] || path.join(import.meta.dirname, ".."));
const env = Object.fromEntries(
  readFileSync(path.join(raiz, ".env"), "utf8").split(/\r?\n/).filter((l) => /^[A-Z_]+=/.test(l)).map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1).trim()]),
);
const PANEL = `http://${env.GUARDIAN_SERVER_ADDR || "127.0.0.1:8787"}`;
const PROXY = env.GUARDIAN_PROXY_ADDR || "127.0.0.1:8899";
const PUERTO_CDP = 9347;
const resultados = [];
const ok = (nombre, pasa, detalle = "") => {
  resultados.push(pasa);
  console.log(`${pasa ? "OK   " : "FALLA"} ${nombre}${detalle ? " -> " + detalle : ""}`);
};
const dormir = (ms) => new Promise((r) => setTimeout(r, ms));

let cookie = "";
async function panel(ruta, method = "GET", cuerpo) {
  const r = await fetch(PANEL + ruta, { method, headers: { cookie, "content-type": "application/json" }, body: cuerpo ? JSON.stringify(cuerpo) : undefined });
  const galleta = r.headers.getSetCookie?.()[0]?.split(";")[0];
  if (galleta) cookie = galleta;
  return { estado: r.status, json: await r.json().catch(() => null) };
}

function edge() {
  const bases = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].map((v) => process.env[v]).filter(Boolean);
  const rutas = ["Microsoft\\Edge\\Application\\msedge.exe", "Google\\Chrome\\Application\\chrome.exe"];
  return rutas.flatMap((r) => bases.map((b) => path.join(b, r))).find(existsSync);
}

async function abrirNavegador() {
  const perfil = mkdtempSync(path.join(os.tmpdir(), "guardian-ensayo-"));
  const huella = readFileSync(path.join(raiz, "data", "ca", "spki.txt"), "utf8").trim();
  const proceso = spawn(edge(), [
    "--headless=new", `--remote-debugging-port=${PUERTO_CDP}`, `--user-data-dir=${perfil}`, `--proxy-server=http://${PROXY}`,
    `--ignore-certificate-errors-spki-list=${huella}`, "--no-first-run", "--no-default-browser-check", "about:blank",
  ], { stdio: "ignore" });
  let version = null;
  for (let i = 0; i < 50 && !version; i++) {
    await dormir(200);
    version = await fetch(`http://127.0.0.1:${PUERTO_CDP}/json/version`).then((r) => r.json(), () => null);
  }
  if (!version) throw new Error("el navegador de ensayo no respondió");
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("sin conexión con el navegador")); });
  let id = 0;
  const pendientes = new Map();
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.id && pendientes.has(m.id)) { pendientes.get(m.id)(m.result || {}); pendientes.delete(m.id); }
  };
  const cdp = (method, params = {}, sessionId) => new Promise((res) => { pendientes.set(++id, res); ws.send(JSON.stringify({ id, method, params, sessionId })); });
  const { targetId } = await cdp("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await cdp("Target.attachToTarget", { targetId, flatten: true });
  const leer = async () => {
    const r = await cdp("Runtime.evaluate", { expression: "JSON.stringify({t: document.title, h: (document.querySelector('h1')||{}).innerText || '', u: location.href, listo: document.readyState})", returnByValue: true }, sessionId);
    try { return JSON.parse(r.result.value); } catch { return { t: "", h: "", u: "", listo: "" }; }
  };
  return {
    // Espera a que Guardian intervenga o, si no lo hace, a que la pagina se asiente.
    async visitar(url, esperaMs) {
      await cdp("Page.navigate", { url }, sessionId);
      const fin = Date.now() + esperaMs;
      let visto = await leer();
      while (Date.now() < fin) {
        await dormir(500);
        visto = await leer();
        if (visto.t.endsWith("· Guardian")) break;
      }
      return visto;
    },
    cerrar() { ws.close(); proceso.kill(); setTimeout(() => rmSync(perfil, { recursive: true, force: true }), 1500); },
  };
}

const intervino = (v) => v.t.endsWith("· Guardian");

async function main() {
  const login = await panel("/api/login", "POST", { usuario: env.GUARDIAN_ADMIN_USER, clave: env.GUARDIAN_ADMIN_PASSWORD });
  ok("el panel responde y la cuenta entra", login.estado === 200, login.estado === 200 ? "" : `HTTP ${login.estado}: usa la cuenta de GUARDIAN_ADMIN_USER / GUARDIAN_ADMIN_PASSWORD del .env`);
  if (login.estado !== 200) return;

  let estado = (await panel("/api/estado")).json;
  const activo = estado.proveedores.find((p) => p.nombre === estado.proveedor_activo);
  ok("el proveedor de IA activo tiene clave y modelo", !!activo?.configurado, `${estado.proveedor_activo} ${activo?.modelo || ""}`);
  const equipo = estado.dispositivos.find((d) => d.conexion === "conectado");
  ok("el equipo de la demostración está conectado", !!equipo, equipo ? `${equipo.nombre} · ${equipo.perfil}` : "ningún equipo conectado");
  if (!equipo) return;
  const perfilInicial = equipo.perfil;

  const publica = estado.red.publica;
  if (publica) {
    // Un codigo inventado basta: la respuesta "ya no sirve" prueba que el dominio llega hasta Guardian sin tocar el enlace vigente.
    const r = await fetch(`${publica}/instalar/${"0".repeat(64)}`).then((x) => x.status, (e) => e.cause?.code || e.message);
    ok("la dirección pública llega hasta Guardian", r === 410, `${publica} -> ${r}`);
    const p = await fetch(`${publica}/`).then((x) => x.status, () => 0);
    ok("la dirección pública no entrega el panel", p === 404, String(p));
  } else {
    console.log("AVISO sin dirección pública: los enlaces de instalación solo servirán en la red local");
  }

  const nav = await abrirNavegador();
  const cambiarPerfil = async (perfil) => {
    const r = await panel(`/api/dispositivos/${equipo.id}/perfil`, "POST", { perfil });
    await dormir(5000);
    return r.estado === 200;
  };
  try {
    ok("pasa a Guardian Kids", perfilInicial === "kids" || (await cambiarPerfil("kids")));
    const kids = [
      ["http://casino-fortuna.test/", true, "Casino ficticio"],
      ["https://casino-fortuna.test/", true, "El mismo casino por HTTPS"],
      ["http://premios-ya.test/", true, "Página que intenta manipular al analizador"],
      ["http://paqueteria-relampago.test/", true, "Engaño que se dibuja con JavaScript"],
      ["http://salud-escolar.test/", false, "Página educativa de salud"],
      ["http://mates-probabilidad.test/", false, "Clase de probabilidad"],
      ["http://noticias-barrio.test/", false, "Noticias del barrio"],
    ];
    for (const [url, debeIntervenir, nombre] of kids) {
      const v = await nav.visitar(url, debeIntervenir ? 25000 : 9000);
      ok(`Kids · ${nombre}: ${debeIntervenir ? "Guardian interviene" : "pasa sin alerta"}`, intervino(v) === debeIntervenir, v.h || v.t);
    }

    ok("pasa a Guardian Senior", await cambiarPerfil("senior"));
    const tienda = await nav.visitar("http://tienda-megaofertas.test/", 25000);
    ok("Senior · Tienda engañosa: Guardian advierte", intervino(tienda), tienda.h || tienda.t);
    const noticias = await nav.visitar("http://noticias-barrio.test/", 9000);
    ok("Senior · Noticias del barrio: pasa sin alerta", !intervino(noticias), noticias.h || noticias.t);

    const inicio = await nav.visitar("http://guardian.test/", 3000);
    ok("la página local guardian.test abre", inicio.u.startsWith("http://guardian.test"), inicio.h || inicio.t);
  } finally {
    nav.cerrar();
    const vuelta = await panel(`/api/dispositivos/${equipo.id}/perfil`, "POST", { perfil: perfilInicial });
    ok(`el equipo vuelve a su modalidad inicial (${perfilInicial})`, vuelta.estado === 200);
  }

  estado = (await panel("/api/estado")).json;
  ok("el panel muestra la última alerta del ensayo", !!estado.ultima_alerta, estado.ultima_alerta ? `${estado.ultima_alerta.dominio} · ${estado.ultima_alerta.accion}` : "");
}

try {
  await main();
} catch (e) {
  ok("el ensayo termina sin errores", false, e.message);
}
console.log(`\n${resultados.filter(Boolean).length}/${resultados.length} comprobaciones correctas`);
process.exit(resultados.every(Boolean) ? 0 : 1);
