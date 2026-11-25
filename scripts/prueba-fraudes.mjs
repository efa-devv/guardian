// Mide la deteccion con paginas de phishing reales y con sitios legitimos de control.
// Requiere Guardian en marcha (cargo run -p guardian-app) y la cuenta del panel en .env.
// Uso:  node scripts/prueba-fraudes.mjs [cantidad]
//
// Solo descarga el HTML de cada pagina a traves del proxy: no ejecuta su codigo ni envia datos.

import { execFile } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const raiz = join(dirname(fileURLToPath(import.meta.url)), "..");
const cantidad = Number(process.argv[2] || 40);
const env = Object.fromEntries(
  readFileSync(join(raiz, ".env"), "utf8").split(/\r?\n/).filter((l) => /^[A-Z_]+=/.test(l)).map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]),
);
const PANEL = `http://${env.GUARDIAN_SERVER_ADDR || "127.0.0.1:8787"}/api`;
const PROXY = `http://${env.GUARDIAN_PROXY_ADDR || "127.0.0.1:8899"}`;
const NAVEGADOR = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const LEGITIMOS = [
  "https://www.jadlog.com.br/", "https://www.correios.com.br/", "https://www.mercadolivre.com.br/", "https://www.amazon.com/",
  "https://es.wikipedia.org/wiki/Fraude", "https://github.com/login", "https://www.paypal.com/signin", "https://www.dhl.com/pa-es/home.html",
  "https://www.fedex.com/es-pa/home.html", "https://www.netflix.com/login", "https://www.microsoft.com/es-es/", "https://stackoverflow.com/questions",
  "https://www.bbc.com/mundo", "https://www.banconal.com.pa/", "https://www.ups.com/pa/es/Home.page", "https://www.booking.com/",
  "https://www.linkedin.com/login", "https://www.apple.com/la/", "https://www.unicef.org/es", "https://www.ftc.gov/es",
];

let cookie = "";
async function panel(metodo, ruta, cuerpo) {
  const r = await fetch(PANEL + ruta, { method: metodo, headers: { cookie, ...(cuerpo ? { "content-type": "application/json" } : {}) }, body: cuerpo ? JSON.stringify(cuerpo) : undefined });
  const c = r.headers.get("set-cookie");
  if (c) cookie = c.split(";")[0];
  if (!r.ok) throw new Error(`${ruta}: HTTP ${r.status}`);
  return r.json();
}

function abrir(url) {
  const args = ["-s", "-x", PROXY, "--ssl-no-revoke", "--cacert", join(raiz, "data", "ca", "guardian-ca.pem"), "-A", NAVEGADOR,
    "-H", "Accept: text/html,application/xhtml+xml", "-H", "Sec-Fetch-Dest: document", "-L", "--max-redirs", "4", "--max-time", "45",
    "-o", "-", "-w", "\n%{http_code} %{content_type}", url];
  return new Promise((resolver) => {
    execFile("curl", args, { maxBuffer: 16 * 1024 * 1024, encoding: "utf8" }, (error, salida) => {
      if (error && !salida) return resolver({ estado: "inaccesible", detalle: `curl ${error.code}` });
      const corte = salida.lastIndexOf("\n");
      const [codigo, tipo = ""] = salida.slice(corte + 1).split(" ");
      const html = salida.slice(0, corte);
      if (html.includes("<header>Guardian Family AI</header>")) {
        const senal = (html.match(/<li>([^<]*)<\/li>/) || [])[1] || "";
        return resolver({ estado: "detectado", detalle: senal.replace(/&#39;/g, "'").slice(0, 110) });
      }
      if (codigo.startsWith("2") && tipo.includes("html") && html.length > 200) return resolver({ estado: "paso", detalle: `${html.length} bytes` });
      resolver({ estado: "inaccesible", detalle: `HTTP ${codigo} ${tipo.split(";")[0]}` });
    });
  });
}

const sinArmar = (url) => url.replace(/^http/, "hxxp").replace(/\./g, "[.]");

async function medir(nombre, urls) {
  const filas = [];
  for (const url of urls) {
    const r = await abrir(url);
    filas.push({ url, ...r });
    console.log(`  ${r.estado.padEnd(11)} ${sinArmar(url).slice(0, 80)}  ${r.detalle}`);
  }
  const cuenta = (e) => filas.filter((f) => f.estado === e).length;
  const evaluables = cuenta("detectado") + cuenta("paso");
  console.log(`${nombre}: ${cuenta("detectado")} detectadas, ${cuenta("paso")} pasaron, ${cuenta("inaccesible")} inaccesibles de ${urls.length}. Sobre las ${evaluables} alcanzables: ${evaluables ? Math.round((100 * cuenta("detectado")) / evaluables) : 0} %\n`);
  return filas;
}

await panel("POST", "/login", { usuario: env.GUARDIAN_ADMIN_USER, clave: env.GUARDIAN_ADMIN_PASSWORD });
// Sin la lista publica: asi se mide lo que detecta el analisis por si solo.
await panel("POST", "/config", { lista_phishing: "0" });
try {
  const lista = (await (await fetch("https://openphish.com/feed.txt")).text()).split(/\r?\n/).filter(Boolean);
  const vistos = new Set();
  const fraudes = lista.filter((u) => { const h = new URL(u).host; return vistos.has(h) ? false : vistos.add(h); }).slice(0, cantidad);
  console.log(`Fraudes reales (${fraudes.length} direcciones de la lista OpenPhish, un dominio cada una)`);
  const f = await medir("Fraudes", fraudes);
  console.log(`Sitios legitimos de control (${LEGITIMOS.length})`);
  const l = await medir("Legitimos", LEGITIMOS);
  const salida = join(raiz, "eval", `fraudes-reales-${new Date().toISOString().slice(0, 10)}.json`);
  writeFileSync(salida, JSON.stringify({ fecha: new Date().toISOString(), fraudes: f.map((x) => ({ ...x, url: sinArmar(x.url) })), legitimos: l }, null, 2));
  console.log(`Resultados guardados en ${salida}`);
} finally {
  await panel("POST", "/config", { lista_phishing: "1" });
}
