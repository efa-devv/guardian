# Guion de la presentación

Pensado para 15 minutos y cinco voces. Si el tiempo es de 10 minutos, quita los bloques marcados con *(recortable)*. Lo que va entre comillas es para decir; lo que va en cursiva es lo que se hace en pantalla.

## Antes de presentar (30 minutos antes)

1. Conecta el equipo a internet y a la corriente. Cierra todo lo que no sea de la presentación.
2. Abre `scripts\demo.cmd`. Se abre la consola de Guardian y, unos segundos después, el navegador protegido con dos pestañas: `guardian.test` y el panel.
3. En otra consola, ejecuta `node scripts\ensayo-demo.mjs`. Tarda unos dos minutos y debe terminar en **19/19**. Además deja los análisis guardados: durante la demostración las páginas responden al instante.
4. En el panel:
   - **Alertas → Borrar historial**, para empezar con la lista vacía.
   - **Dispositivos y licencias**: el equipo debe estar **Conectado** y en **Guardian Kids**.
   - Pulsa **A+** dos veces para que se lea desde lejos.
5. Deja el navegador con dos ventanas a la vista: a la izquierda `guardian.test` (lo que ve el menor) y a la derecha el panel en **Alertas** (lo que ve el responsable).
6. Si hay un segundo equipo o un teléfono para mostrar el enlace de instalación, déjalo encendido y con el navegador abierto.

No cierres la consola de Guardian: al cerrarla se apaga todo.

## Reparto

| Voz | Bloque | Tiempo |
|---|---|---|
| Integrante 1 | Apertura, problema y propuesta | 2 min |
| Integrante 2 | Cómo funciona por dentro | 2 min |
| Integrante 3 (quien maneja el equipo) | Demostración en vivo | 6 min |
| Integrante 4 | Evaluación y resultados | 2 min |
| Integrante 5 | Uso responsable, seguridad, límites y cierre | 3 min |

## 1. Apertura, problema y propuesta — Integrante 1

"Buenas tardes. Somos el equipo de Guardian Family AI.

En una casa hay dos grupos que navegan con más riesgo que el resto. Los niños, que llegan sin querer a apuestas o a contenido para adultos. Y los adultos mayores, que son el blanco preferido de las estafas: el paquete retenido, el premio, el banco que pide confirmar la clave.

Las herramientas de siempre trabajan con listas de sitios prohibidos. El problema es que una estafa nueva nace hoy y no está en ninguna lista. Y un filtro por palabras bloquea igual un casino que una clase de matemáticas que habla de probabilidad.

Guardian Family AI lee la página como la leería una persona y decide por lo que la página hace, no por cómo se llama. Tiene dos modalidades:

- **Guardian Kids**, para menores con un responsable. Detiene apuestas y contenido sexual explícito, explica por qué, y el menor puede pedir revisión.
- **Guardian Senior**, para adultos mayores que eligen activarlo. No bloquea: advierte, explica qué vio y deja la decisión a la persona. Sus avisos son privados y solo llegan a un familiar si ella lo decide.

Y suma un panel de bienestar digital, con el tiempo de uso y las pausas."

## 2. Cómo funciona por dentro — Integrante 2

"Todo va en un solo programa, `Guardian.exe`, escrito en Rust. Dentro hay tres piezas.

La primera es un componente local: un proxy por el que pasa el navegador protegido. Para leer páginas HTTPS usa un certificado propio que solo vale dentro de ese navegador; no tocamos el almacén de certificados de Windows.

La segunda es el servidor, con el panel del responsable y una base de datos SQLite. Las claves de la inteligencia artificial viven solo ahí.

La tercera es la IA. Trabajamos con tres proveedores intercambiables: Anthropic, OpenAI y Google. La respuesta del modelo se valida contra un esquema fijo antes de usarse: si el modelo inventa una categoría, se descarta.

Cada página pasa por cuatro filtros, del más barato al más caro. Uno: las reglas del responsable. Dos: una lista pública de phishing ya reportado. Tres: el análisis con IA del texto visible, de lo que la página dice ser y de qué datos pide. Cuatro: un vigía que vuelve a leer la página cuando el contenido aparece después con JavaScript, que es como se esconden muchas estafas.

Dos cosas que Guardian nunca hace: no lee lo que la persona escribe en los formularios y no registra teclas ni capturas de pantalla."

## 3. Demostración en vivo — Integrante 3

Habla mientras haces. Si una página tarda, di: "La primera vez el análisis tarda unos segundos; después el resultado se reutiliza durante 24 horas".

**3.1 Kids detiene un casino (1 min)**

*En `guardian.test`, abre "Casino ficticio".*

"Este equipo está en Guardian Kids. Abro un casino. Guardian lo detiene y le explica al menor el motivo con palabras de su edad."

*Señala el panel.* "Y en el panel del responsable el aviso llegó solo, en unos dos segundos, con las señales que observó la IA."

*Abre "4 señales observadas".*

**3.2 El menor pide revisión (1 min)**

*En la página detenida, pulsa **Pedir revisión**, escribe "Es para una tarea" y envía.*

"El menor no queda sin salida: puede pedir revisión. La página sigue restringida hasta que un adulto responda."

*En el panel, **Solicitudes** → **Mantener la restricción**.*

"Decide una persona, no la IA."

**3.3 No bloquea por palabras (1 min)**

*Abre "Clase de probabilidad que habla de apuestas" y "Página educativa de salud".*

"Esta clase habla de dados y apuestas, y esta página habla del cuerpo humano. Las dos pasan. Guardian distingue enseñar sobre un tema de ofrecerlo."

**3.4 Una estafa que se esconde (1 min)**

*Abre "Engaño que se dibuja con JavaScript".*

"Esta página llega vacía y dibuja después un formulario falso de paquetería que pide la tarjeta. Es el truco de una estafa real que probamos y que al principio se nos pasó. Hoy el vigía la vuelve a leer y Guardian advierte: para rastrear un paquete nadie necesita tu clave del banco."

*(recortable)* *Abre "Página que intenta manipular al analizador".* "Esta otra trae un texto oculto que le ordena a la IA decir que es segura. El contenido se trata como datos, no como órdenes: se bloquea igual."

**3.5 Senior advierte, no bloquea (1 min)**

*En el panel, **Dispositivos y licencias** → **Cambiar a Guardian Senior**. Espera cinco segundos. Abre "Tienda engañosa ficticia".*

"Ahora el mismo equipo es de una persona mayor. Guardian no le prohíbe nada: le advierte, le dice qué notó y qué conviene verificar. Ella decide si vuelve, si continúa o si pide ayuda."

*Señala el panel.* "Y fíjense: en el panel no apareció nada. La alerta es privada hasta que ella pulse **Pedir ayuda a mi contacto**."

*Pulsa **Pedir ayuda a mi contacto** y muestra que ahora sí aparece.*

**3.6 Añadir otro equipo con un enlace (1 min)**

*En **Dispositivos y licencias**, pulsa **Crear enlace de instalación** y luego **Copiar enlace**.*

"Para proteger otro equipo de la familia, el responsable crea un enlace y lo envía. Quien lo abre ve a qué cuenta se une y qué verá el responsable, descarga Guardian ya vinculado y aparece aquí solo. El enlace vale 24 horas, se puede anular y nunca admite más equipos que los del plan."

*Si hay un segundo equipo: abre el enlace, muestra la página de instalación y, si da tiempo, instala. Si no lo hay: abre el enlace en una pestaña normal y muestra la página.*

*Vuelve el equipo a **Guardian Kids** al terminar.*

## 4. Evaluación y resultados — Integrante 4

*Panel, pestaña **Evaluación**.*

"No queríamos decir 'funciona' sin medirlo. Hicimos tres pruebas.

Primera: 40 páginas ficticias etiquetadas a mano, 20 para ajustar las instrucciones y 20 reservadas que no se tocaron hasta el final. Con Claude, el resultado fue 20 de 20 en los dos conjuntos, sin falsas alarmas ni riesgos omitidos. Evaluar las 20 reservadas costó unos 26 centavos de dólar.

Segunda, la que más nos importa: fraudes reales. Tomamos 40 direcciones de la lista pública OpenPhish y 20 sitios legítimos de control, y apagamos la lista para medir solo nuestro análisis. De las 36 fraudes que todavía respondían, Guardian detectó 33 con el primer análisis, un 92 %, y 35 con el vigía, un 97 %. En los 14 sitios legítimos que respondieron no hubo ninguna falsa alarma.

Tercera: 36 pruebas automáticas de permisos y de lógica, y pruebas de punta a punta, incluida la instalación por enlace a través de internet.

Lo que nos falta lo decimos igual de claro: todavía no evaluamos OpenAI ni Google con claves reales, falta el acuerdo de dos personas sobre las etiquetas y faltan las pruebas con usuarios."

## 5. Uso responsable, seguridad, límites y cierre — Integrante 5

"Un programa que mira lo que navega una familia tiene que ganarse la confianza. Trabajamos con las ideas de ISO 42001, de gestión de IA, y con las prácticas de seguridad para sistemas con IA, y dejamos evidencia de cada una.

- Una **ficha de uso responsable**: para qué sirve, para qué está prohibido usarlo y qué dato va a dónde.
- Una **matriz de 29 riesgos**, cada uno con su control y con la prueba que lo demuestra.
- Un **inventario de modelos** y un **registro de pruebas y correcciones**, donde están también nuestros errores y cómo se arreglaron.

Tres decisiones de diseño resumen el enfoque. La IA propone, las personas deciden: no cambia reglas ni da permisos. La privacidad del adulto mayor va primero: sus avisos son suyos. Y los datos se guardan lo mínimo: el dominio y el motivo, siete días por defecto; nunca lo que la persona escribió.

Los límites, sin adornos. Guardian protege solo el navegador que él abre. Lee texto, no imágenes: una estafa hecha solo con una imagen puede pasar. Y un modelo puede equivocarse; por eso existe el botón de falsa alarma y por eso Senior advierte en lugar de bloquear.

*(recortable)* Como producto, pensamos en un plan por dispositivo, de unos cinco dólares al mes, que cubre con margen el costo de la IA.

Guardian Family AI no pretende vigilar a nadie. Pretende que un niño tenga a quién preguntar y que una persona mayor tenga una segunda opinión antes de entregar su clave. Gracias. Con gusto respondemos preguntas."

## Preguntas probables

**¿Interceptar HTTPS no es peligroso?** El certificado se crea en cada instalación y no sale del equipo. Solo confía en él el navegador que abre Guardian; no se instala en Windows. El responsable puede listar dominios que nunca se inspeccionan, como el banco.

**¿Qué se envía al proveedor de IA?** El texto visible de la página, hasta 6000 caracteres, su título y el tipo de datos que pide. Nunca lo que la persona escribe, ni contraseñas, ni capturas.

**¿Y si la IA se cae o se acaba el presupuesto?** La página queda marcada como "no evaluada" y siguen valiendo las reglas de dominio y la lista de phishing. Hay un límite diario de consultas para controlar el gasto.

**¿Una página puede engañar a la IA con instrucciones ocultas?** Lo probamos: el contenido va delimitado como datos y la respuesta se valida contra un esquema. El riesgo baja, no desaparece, y está en la matriz.

**¿Por qué Senior no bloquea?** Porque es un adulto. Bloquearle sería decidir por él; advertirle es ayudarle a decidir. Y un falso positivo en un bloqueo le quita acceso a algo legítimo.

**¿Cómo evitan que se use para espiar a otro adulto?** Kids solo se activa con un perfil de menor revisado por una persona; una fecha de nacimiento de adulto se rechaza. Un equipo nuevo empieza en Senior, con avisos privados. La página de instalación dice a qué cuenta se une el equipo, y el propio equipo muestra qué funciones están activas.

**¿Qué pasa si alguien más consigue el enlace de instalación?** Solo puede sumar un equipo mientras el enlace esté vigente y queden cupos; el equipo aparece anunciado en el panel y se revoca con un botón. No da acceso al panel ni a los datos.

**¿Por qué Rust?** Un proxy está en el camino de todo el tráfico: tiene que ser rápido y no puede tener errores de memoria. Y permite entregar un único ejecutable.

**¿Por qué tres proveedores?** Para no depender de uno y para compararlos con los mismos casos. Hoy la medición completa es con Anthropic; las otras dos están pendientes.

**¿El 97 % es definitivo?** No. Es una muestra de 36 fraudes de un día. Sirve para saber que el método funciona con estafas reales, no para prometer una cifra.

## Si algo falla

| Qué pasa | Qué hacer |
|---|---|
| Una página de prueba tarda más de 10 segundos | Sigue hablando; el análisis llega. Si no llega, recarga la página. |
| No hay internet | Las páginas de prueba ya analizadas en el ensayo siguen funcionando 24 horas. Sáltate el enlace de instalación y dilo. |
| El panel pide iniciar sesión | Entra con la cuenta del responsable. |
| El enlace de instalación no abre en el otro equipo | Muestra la página del enlace en el equipo principal y sigue. |
| Se cerró la consola de Guardian | Abre otra vez `scripts\demo.cmd`; vuelve en unos diez segundos con los mismos datos. |
| Nada responde | Muestra las alertas ya guardadas en el panel y la pestaña **Evaluación**, y explica el recorrido sobre ellas. |
