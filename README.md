# Guardian Family AI

Prototipo de protección y bienestar digital familiar (Proyecto 2, UIP). Rust en el servidor y en el componente local.

## Usar el programa

Descarga `Guardian.exe` de la sección **Releases** del repositorio, ábrelo y sigue [docs/guia-de-uso.md](docs/guia-de-uso.md). No requiere instalar nada más.

## Piezas

| Pieza | Carpeta | Qué hace |
|---|---|---|
| Aplicación | `crates/app` | `Guardian.exe`: arranca servidor y componente local en un proceso y abre el navegador protegido. Descargado desde un enlace de instalación, arranca solo el componente local y se vincula al equipo principal. |
| Servidor | `crates/server` | Panel web, API, SQLite, adaptadores de IA (Anthropic, OpenAI, Google) y evaluación. Las claves solo viven aquí. |
| Componente local | `crates/agent` | Proxy con inspección HTTPS (CA propia), páginas de bloqueo y advertencia, medición de actividad en Windows. |
| Común | `crates/comun` | Carpeta de datos, configuración, primer arranque y lectura del enlace que viaja al final del instalador. |
| Panel | `panel/` | HTML, CSS y JavaScript sin dependencias. Va embebido en el ejecutable. |
| Páginas de prueba | `demo-sites/` | Sitios ficticios `*.test` que el proxy resuelve localmente. |
| Casos de evaluación | `eval/casos.json` | 40 páginas ficticias etiquetadas: 20 de ajuste y 20 reservadas. |

El servidor y el componente local también se compilan por separado (`guardian-server`, `guardian-agent`) para alojar el servidor en otra máquina.

## Desarrollo

Requisitos: Windows 10 u 11, Rust (rustup) con el toolchain MSVC, Visual Studio Build Tools con C++ y Edge o Chrome.

```powershell
cargo run -p guardian-app      # todo en uno, lee .env y data/ de esta carpeta
cargo test --workspace         # pruebas de lógica y de permisos
powershell -ExecutionPolicy Bypass -File scripts\empaquetar.ps1   # genera dist\GuardianFamilyAI
node scripts/prueba-fraudes.mjs 40   # con Guardian en marcha: mide la detección con phishing real y sitios legítimos
scripts\demo.cmd                # abre el Guardian empaquetado con el .env y los datos de esta carpeta
node scripts/ensayo-demo.mjs    # con Guardian en marcha: recorre la demostración en un navegador sin ventana
```

En modo desarrollo el panel y las páginas de prueba se leen del disco, así que basta recargar el navegador. En `--release` van dentro del ejecutable.

Si la carpeta del proyecto tiene una ruta larga, el enlazador de MSVC falla: define `CARGO_TARGET_DIR` con una ruta corta.

## Documentos

- [Guía de uso](docs/guia-de-uso.md)
- [Ficha de uso responsable](docs/ficha-uso-responsable.md)
- [Matriz de riesgos y controles](docs/matriz-de-riesgos.md)
- [Inventario de proveedores y modelos](docs/inventario-modelos.md)
- [Registro de pruebas y correcciones](docs/registro-de-pruebas.md)
- [Guion de la presentación](docs/guion-presentacion.md)
