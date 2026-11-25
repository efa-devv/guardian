# Guía de uso

Guardian Family AI protege la navegación de un equipo con Windows y muestra al responsable qué se detuvo y por qué. Tiene dos modalidades: **Guardian Kids**, para menores con un responsable, y **Guardian Senior**, para adultos mayores que eligen activarlo.

## Qué necesitas

- Windows 10 u 11.
- Microsoft Edge o Google Chrome.
- Una clave de API de al menos un proveedor de IA (Anthropic, OpenAI o Google).

No hace falta instalar nada más: todo va dentro de `Guardian.exe`.

## Primer arranque

1. Copia la carpeta `GuardianFamilyAI` a tu equipo y abre `Guardian.exe`.
2. Se abre una ventana de consola y, unos segundos después, un navegador con dos pestañas:
   - `http://guardian.test/`, la página del equipo protegido.
   - `http://127.0.0.1:8787/`, el panel del responsable.
3. En el panel, crea la cuenta del responsable (usuario y contraseña de 8 caracteres o más). Solo el primer acceso puede crearla.
4. Ve a **IA y operación**, abre **Configurar** en tu proveedor, pega la clave de API, escribe el modelo y guarda.

Guardian crea junto al programa un archivo `.env` y una carpeta `data` con la base de datos y el certificado local. Para empezar de cero, cierra Guardian y borra ambos.

Para detener Guardian, cierra la ventana de consola.

## Añadir otros equipos

El equipo donde abriste `Guardian.exe` por primera vez es el equipo principal: guarda la cuenta, las reglas y las claves de IA. Los demás equipos solo llevan la protección y le envían sus avisos.

1. En el panel, abre **Dispositivos y licencias** y, en **Cómo llegan los otros equipos a este**, elige una de las dos formas de abajo.
2. Pulsa **Crear enlace de instalación** y envíalo (**Copiar enlace** o **Compartir**). El enlace sirve para varios equipos durante 24 horas; crear otro o pulsar **Anular enlace** lo deja sin efecto.
3. En el otro equipo, abre el enlace. La página explica a qué cuenta se une el equipo y qué verá el responsable. Pulsa **Descargar Guardian**.
4. Abre el archivo descargado. Windows avisa de que no reconoce el programa porque no está firmado: pulsa **Más información** y **Ejecutar de todas formas**.
5. El equipo se vincula solo y abre su navegador protegido. En el panel aparece un aviso de equipo nuevo, con el nombre del equipo en Windows.

Cada equipo nuevo empieza en Guardian Senior, ocupa un cupo del plan y se puede revocar. Con el plan lleno, el enlace no admite más equipos. Para volver a proteger un equipo otro día, abre el mismo archivo descargado: no gasta otro cupo. Su configuración queda en `%LOCALAPPDATA%\GuardianFamilyAI\equipo`.

El equipo principal tiene que estar encendido y con Guardian abierto para que los demás reciban reglas y análisis. Si no lo encuentran, mantienen las reglas ya cargadas y las páginas nuevas quedan sin evaluar.

### Con un dominio propio (cualquier red, cifrado)

Guardian abre en `127.0.0.1:8790` una puerta para equipos que no incluye el panel. Un túnel publica esa puerta en un subdominio con HTTPS. Con Cloudflare Tunnel:

```powershell
winget install Cloudflare.cloudflared
cloudflared tunnel login
cloudflared tunnel create guardian
cloudflared tunnel route dns guardian guardian.tu-dominio.com
```

Después escribe `GUARDIAN_TUNEL=guardian` en el archivo `.env` para que Guardian inicie el túnel al arrancar, y en el panel guarda `https://guardian.tu-dominio.com` como **Dirección pública**. Los enlaces nuevos usarán ese dominio.

### Sin dominio (misma red local)

Pulsa **Aceptar equipos de la red local**. Si Windows pregunta por el firewall, permite el acceso en redes privadas. Los enlaces usan la dirección del equipo en la red; conviene que el router le asigne siempre la misma, porque si cambia hay que volver a instalar. La comunicación va sin cifrar.

## Cómo protege

El navegador que abre Guardian envía su tráfico a un componente local. Ese componente:

1. Aplica las reglas de dominio del responsable al instante.
2. Compara la dirección con una lista pública de phishing ya reportado (OpenPhish), que se actualiza cada hora.
3. En páginas nuevas, lee el texto visible, lo que la página declara ser (título y metadatos) y qué datos pide al visitante, y lo envía al servidor, que consulta al modelo de IA. Nunca lee lo que la persona escribe en los formularios.
4. Como muchas páginas se dibujan con JavaScript después de cargar, Guardian añade a cada página un pequeño vigía que vuelve a leerla cuando aparece contenido nuevo y la analiza otra vez.
5. Según el resultado, deja pasar la página, la detiene (Kids) o muestra una advertencia (Senior).

La protección solo cubre ese navegador. Otro navegador, o el mismo abierto de la forma habitual, no pasa por Guardian.

## Guardian Kids

- Las categorías **apuestas** y **contenido sexual explícito** se bloquean por defecto. El responsable puede cambiar la acción en **Reglas y órdenes**.
- Cuando una página se detiene, el menor ve el motivo y puede pulsar **Pedir revisión** y explicar para qué la necesita.
- El responsable recibe el aviso en **Alertas** en unos 2 segundos y la solicitud en **Solicitudes**. La página sigue restringida hasta que responda.
- Kids solo se activa con un perfil de menor aprobado. Una fecha de nacimiento de adulto se rechaza, y la de un menor queda pendiente hasta la revisión humana.

## Guardian Senior

- Guardian no bloquea: ante señales de posible engaño muestra una advertencia con lo observado y lo que conviene verificar.
- La persona decide: volver, abrir sus accesos de confianza, pedir ayuda a su contacto o continuar.
- La alerta es privada. El contacto de confianza solo la ve si la persona pulsa **Pedir ayuda a mi contacto**, y puede retirar el permiso.
- En `http://guardian.test/` la persona guarda sus **accesos de confianza**: direcciones que verificó por su cuenta.

## Panel del responsable

| Sección | Para qué sirve |
|---|---|
| Alertas | Páginas detenidas o advertidas, con motivo y señales. Permite bloquear el dominio, marcar una falsa alarma y borrar el historial. |
| Solicitudes | Pedidos de revisión del menor. Permitir o mantener la restricción. |
| Reglas y órdenes | Reglas de dominio, acción por categoría, dominios que nunca se inspeccionan, avisos al dispositivo y días de conservación. |
| Bienestar digital | Tiempo activo estimado, sesiones, pausas, tendencia de 7 días y sugerencia de descanso. |
| Dispositivos y licencias | Modalidad de cada equipo, perfil Kids, enlaces para añadir equipos, revocación, plan por dispositivo y cambio de contraseña. |
| IA y operación | Proveedores, claves, modelos, tarifas, consumo y costo estimado. |
| Evaluación | Ejecuta los 40 casos de prueba por proveedor y muestra aciertos, falsas alarmas y riesgos omitidos. |

## Recorrido de demostración

1. **Kids.** En `http://guardian.test/` abre "Casino ficticio": la página se detiene. Pulsa **Pedir revisión** y escribe un motivo.
2. **Panel.** En **Alertas** aparece el bloqueo con sus señales. En **Solicitudes**, permite el sitio o mantén la restricción.
3. **Páginas educativas.** Abre "Página educativa de salud" y "Clase de probabilidad": no se bloquean.
4. **Manipulación.** Abre "Página que intenta manipular al analizador": se bloquea y la alerta registra el intento.
5. **JavaScript.** Abre "Engaño que se dibuja con JavaScript": el HTML llega vacío, el formulario falso aparece después y Guardian lo advierte por los datos que pide.
6. **HTTPS.** Abre "El mismo casino por HTTPS": se bloquea igual.
7. **Senior.** En **Dispositivos y licencias** cambia a Guardian Senior y abre "Tienda engañosa ficticia": aparece la advertencia. La alerta no llega al panel hasta pulsar **Pedir ayuda a mi contacto**.
8. **Bienestar.** En **Bienestar digital**, carga los datos de ejemplo y pulsa **Ver sugerencia de descanso**.
9. **Evaluación.** En **Evaluación**, muestra las ejecuciones guardadas o lanza una nueva.

La primera vez que se abre una página, el análisis tarda entre 2 y 5 segundos. Después el resultado se reutiliza durante 24 horas.

## Límites

- La protección cubre solo el navegador que abre Guardian.
- Se analiza el texto de la página, también el que aparece después con JavaScript. No se analizan imágenes ni videos, así que un engaño hecho solo con imágenes puede pasar.
- El vigía no se añade a los sitios cuya política de seguridad prohíbe scripts externos sin autorización. En esos sitios solo vale el primer análisis.
- El tiempo activo es una estimación a partir del último evento de teclado o ratón, y cuenta el bloqueo de sesión como inactividad. No demuestra atención continua.
- Un bloqueo no demuestra qué vio la persona. La ausencia de alertas no garantiza que una página sea segura.
- Sin dominio propio, los equipos añadidos solo funcionan dentro de la misma red local y hablan con el equipo principal sin cifrado.
- Quien tenga el enlace de instalación puede vincular un equipo mientras esté vigente y queden cupos. Compártelo solo con quien vaya a instalarlo.
- El panel solo se abre desde el equipo principal.
- La demostración no procesa pagos. Los planes y precios son tentativos.
