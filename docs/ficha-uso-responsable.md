# Ficha de uso responsable

Referencia: ISO/IEC 42001:2023 (gestión de sistemas de IA). Esta ficha es una propuesta del equipo; no es una declaración de conformidad ni de certificación.

## Finalidad

Ayudar a familias a reconocer riesgos al navegar y a entender sus hábitos de uso, con acompañamiento autorizado. La IA clasifica el texto de páginas web y redacta explicaciones y resúmenes. El software calcula los tiempos y aplica los permisos.

## Personas usuarias

| Rol | Quién es | Qué puede hacer |
|---|---|---|
| Menor (Kids) | Persona menor de edad con perfil aprobado | Navegar, ver el motivo de un bloqueo, pedir revisión |
| Responsable | Adulto a cargo del menor | Configurar reglas, atender alertas y solicitudes, ver bienestar |
| Usuario Senior | Adulto mayor que activa el acompañamiento | Navegar, decidir ante advertencias, compartir o no una alerta |
| Contacto de confianza | Persona elegida por el usuario Senior | Ver solo las alertas que le comparten |

## Usos permitidos

- Protección de un menor por su responsable, con el perfil revisado.
- Acompañamiento voluntario de un adulto mayor, con su aceptación expresa.
- Pruebas con perfiles ficticios y páginas de prueba bajo control del equipo.

## Usos prohibidos

- Supervisar a adultos con Guardian Kids. El alta rechaza fechas de nacimiento de adultos.
- Uso oculto para controlar parejas, empleados u otros adultos.
- Tomar el resultado de la IA como prueba de lo que una persona vio o hizo.

## Datos

| Dato | Se envía al proveedor de IA | Se guarda | Conservación |
|---|---|---|---|
| Texto visible de la página (hasta 6000 caracteres) | Sí, para clasificar | No | Solo en memoria durante el análisis |
| Campos de formulario, contraseñas | No | No | No se leen |
| Dominio, ruta sin parámetros, categoría, señales, explicación, acción | No | Sí, en el historial | 7 días por defecto, configurable de 1 a 30 |
| Tiempos de actividad e inactividad | Solo cifras agregadas, al pedir la sugerencia | Sí | 7 días por defecto |
| Teclas, capturas de pantalla, conversaciones | No | No | No se registran |
| Claves de API de los proveedores | No | Sí, solo en el servidor | Hasta que se reemplacen |

Borrar el historial en Guardian no borra las copias que el proveedor de IA conserve según sus condiciones.

Si el responsable publica el equipo principal con un dominio propio, el tráfico entre los equipos añadidos y el principal (direcciones, texto de página y resultados) pasa cifrado por el proveedor del túnel, que en la configuración probada es Cloudflare. Ese proveedor no recibe el panel ni las claves de IA.

## Supervisión humana

- La IA no cambia reglas, no elige destinatarios y no otorga permisos. Su salida se valida contra un esquema antes de usarse.
- El alta de un perfil Kids requiere revisión humana.
- El responsable puede marcar una clasificación como falsa alarma y permitir un sitio.
- El usuario Senior decide siempre si continúa y si comparte.

## Límites conocidos

- Los modelos pueden equivocarse: falsas alarmas y riesgos omitidos. La pestaña Evaluación mide ambos.
- Si la IA falla o no responde, la página se marca como no evaluada y solo valen las reglas de dominio.
- La protección cubre solo el tráfico del navegador que abre Guardian.
- El contenido de una página puede intentar manipular al modelo. Se trata como datos y la respuesta se valida, pero el riesgo no desaparece.

## Cambios y suspensión

Un cambio de modelo, de instrucciones o de datos de prueba exige volver a ejecutar la evaluación antes de usarlo. Ante un incidente relevante, el responsable puede desactivar el análisis cambiando la acción de cada categoría a "permitir" o deteniendo Guardian.
