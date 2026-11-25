(() => {
  if (window.top !== window.self) return;
  const yo = document.currentScript;
  const visto = Number(yo.dataset.visto);
  const camposVistos = Number(yo.dataset.campos);
  const ENVIOS_MAX = 4;
  const RONDAS_MAX = 12;
  let envios = 0;
  let ultimo = { largo: visto, campos: camposVistos };
  let reloj = 0;

  // Una pagina sin texto aun no fue evaluada: se oculta hasta el primer veredicto, con salida a los 8 s.
  let velo = visto < 80;
  const ocultar = (si) => {
    const raiz = document.documentElement;
    if (!raiz) return;
    if (si) raiz.style.setProperty("visibility", "hidden", "important");
    else raiz.style.removeProperty("visibility");
  };
  ocultar(velo);
  const descubrir = () => {
    if (!velo) return;
    velo = false;
    ocultar(false);
  };
  setTimeout(descubrir, 8000);

  const seVe = (el) => el.type !== "hidden" && el.getClientRects().length > 0;
  // Solo la descripcion de cada campo, nunca su valor.
  const describir = (c) =>
    [c.type || c.tagName.toLowerCase(), c.name, c.placeholder, c.getAttribute("aria-label"), c.labels && c.labels[0] && c.labels[0].innerText, c.autocomplete]
      .filter(Boolean).join(" ").replace(/\s+/g, " ").slice(0, 80);

  async function revisar() {
    const texto = ((document.body && document.body.innerText) || "").replace(/\s+/g, " ").trim().slice(0, 6000);
    const campos = [...document.querySelectorAll("input, select, textarea")].filter(seVe).slice(0, 25).map(describir);
    const crecio = texto.length > ultimo.largo * 1.3 + 200 || texto.length < ultimo.largo * 0.5;
    if (envios >= ENVIOS_MAX || (texto.length < 80 && !campos.length)) return;
    const sinEvaluar = envios === 0 && visto < 80;
    if (!sinEvaluar && !crecio && campos.length <= ultimo.campos) return;
    envios += 1;
    ultimo = { largo: texto.length, campos: campos.length };
    const veredicto = await fetch("/__guardian/analizar", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url: location.href, titulo: document.title, texto, campos }),
    }).then((r) => r.json()).catch(() => null);
    if (veredicto && veredicto.destino) return location.replace(veredicto.destino);
    descubrir();
  }

  const programar = () => {
    clearTimeout(reloj);
    reloj = setTimeout(revisar, 1200);
  };

  let observada = null;
  const vigilar = () => {
    const raiz = document.documentElement;
    if (!raiz || raiz === observada) return;
    observada = raiz;
    if (velo) ocultar(true);
    new MutationObserver(programar).observe(raiz, { childList: true, subtree: true, characterData: true });
  };
  // Algunas paginas se reescriben enteras con document.write: el documento cambia y hay que volver a engancharse.
  let rondas = 0;
  const ronda = setInterval(() => {
    vigilar();
    programar();
    if (++rondas >= RONDAS_MAX) clearInterval(ronda);
  }, 2000);

  vigilar();
  addEventListener("load", programar);
  programar();
})();
