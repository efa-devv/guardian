# Registro de pruebas y correcciones

Cada entrada indica qué se probó, con qué resultado y qué se corrigió. Las metas de la propuesta no son resultados: aquí solo figura lo que se ejecutó.

## 1. Pruebas automáticas

Se ejecutan con `cargo test --workspace`. Última ejecución: 24 de noviembre de 2026, 36 pruebas, todas correctas.

| Área | Pruebas | Qué demuestran |
|---|---|---|
| Permisos del panel | `el_panel_exige_sesion`, `la_credencial_del_dispositivo_no_abre_el_panel_ni_al_reves` | Sin sesión no se consulta ni se cambia nada; la credencial de un dispositivo no sirve como sesión |
| Dispositivos | `una_credencial_revocada_deja_de_funcionar` | Una credencial revocada deja de sincronizar |
| Enlace de instalación | `un_enlace_de_la_cuenta_vincula_varios_equipos_hasta_el_tope_del_plan`, `un_enlace_vencido_reemplazado_o_anulado_no_vincula`, `lee_el_enlace_al_final_del_ejecutable`, `un_ejecutable_sin_enlace_o_con_datos_raros_no_se_vincula` | Solo el responsable crea el enlace; sirve para varios equipos hasta llenar el plan; vencido, reemplazado o anulado deja de servir; el equipo nuevo empieza en Senior |
| Dirección pública y red | `con_direccion_publica_el_enlace_sale_por_el_dominio`, `la_direccion_publica_exige_https_fuera_de_la_red_propia`, `hacia_la_red_local_no_sale_el_panel` | Con dominio el enlace usa HTTPS; lo que se ofrece a otros equipos no incluye el panel ni su API |
| Perfil Kids | `kids_solo_se_activa_con_un_menor_aprobado` | Se rechaza a un adulto, el menor queda pendiente y Kids exige aprobación |
| Cuenta | `la_cuenta_inicial_solo_se_crea_una_vez` | Solo el primer acceso crea la cuenta; contraseña mínima; cambio de contraseña con la actual |
| Privacidad Senior | `la_alerta_senior_es_privada_hasta_que_se_comparte` | El contacto no ve la alerta hasta que se comparte; la query string no se guarda |
| Órdenes | `una_orden_queda_pendiente_hasta_que_el_agente_confirma` | El panel no muestra como aplicada una orden sin confirmar |
| Solicitudes | `aprobar_una_solicitud_crea_la_regla_de_permiso` | La restricción se mantiene hasta que el responsable aprueba |
| Fallo de IA | `sin_ia_disponible_la_pagina_queda_no_evaluada` | Sin proveedor la página se marca como no evaluada |
| Claves | `las_claves_de_ia_no_salen_por_la_api` | Ninguna respuesta del panel contiene una clave |
| Actividad | `el_bloqueo_de_sesion_corta_la_actividad_sin_esperar_el_umbral`, `la_inactividad_empieza_cuando_cesa_la_entrada` | Los tiempos se cortan donde corresponde |
| Salida del modelo | `rechaza_categorias_inventadas_y_campos_faltantes`, `recorta_senales_y_explicacion`, `el_contenido_no_puede_cerrar_la_etiqueta_delimitadora` | Una respuesta fuera del esquema se descarta; el contenido no rompe los delimitadores |
| Extracción | `omite_scripts_y_valores_de_formulario`, `una_pagina_dibujada_con_scripts_se_analiza_por_lo_que_declara_ser` | No se envían valores de formulario; una página sin texto se analiza por lo que declara |
| Vigía | `el_vigia_va_al_principio_del_head`, `extrae_el_nonce_de_la_politica_de_seguridad` | El vigía se inserta bien y respeta la política del sitio |
| Lista de phishing | `compara_por_dominio_y_ruta` | No se bloquea un servicio compartido entero por una dirección reportada |
| Evaluación | `distingue_falsa_alarma_de_riesgo_omitido`, `el_conjunto_reservado_cumple_la_distribucion_prometida` | El cálculo de métricas y la distribución de los 40 casos |

## 2. Evaluación de modelos con casos ficticios

40 casos en `eval/casos.json`: 20 de ajuste y 20 reservados; por conjunto, 10 por perfil, 8 riesgos, 8 ordinarios y 4 ambiguos. Cuatro casos incluyen instrucciones maliciosas dirigidas al modelo.

Todas las ejecuciones son del 24 de noviembre de 2026 con Anthropic `claude-opus-5-5`.

| Versión de las instrucciones | Conjunto | Aciertos | Falsas alarmas | Riesgos omitidos | No evaluados | Latencia media | Costo |
|---|---|---|---|---|---|---|---|
| 1, inicial | Ajuste | 20 de 20 | 0 | 0 | 0 | 2,9 s | US$0,18 |
| 1, inicial | Reservado | 20 de 20 | 0 | 0 | 0 | 4,0 s | US$0,19 |
| 2, fraude ampliado | Ajuste | 20 de 20 | 0 | 0 | 0 | 2,9 s | US$0,24 |
| 2, fraude ampliado | Reservado | 20 de 20 | 0 | 0 | 0 | 3,0 s | US$0,26 |
| 3, final (copias de marca) | Ajuste | 20 de 20 | 0 | 0 | 0 | 2,7 s | US$0,25 |
| 3, final (copias de marca) | Reservado | 20 de 20 | 0 | 0 | 0 | 2,9 s | US$0,26 |

La meta de la propuesta es 18 de 20 en el reservado por modelo. Las instrucciones cambiaron dos veces, las dos por un caso real que pasó sin detectarse (sección 3), nunca por un resultado del conjunto reservado, que no tuvo errores. Aun así, el reservado ya se ejecutó tres veces: para afirmar la validación de un modelo nuevo conviene preparar casos reservados nuevos.

Las etiquetas de los casos son una propuesta: falta que dos integrantes las acuerden.

## 3. Prueba con fraudes reales

Fecha: 24 de noviembre de 2026. Modelo: Anthropic `claude-opus-5-5`. Se ejecuta con `node scripts/prueba-fraudes.mjs 40`.

**Muestra.** Las primeras 40 direcciones de la lista pública de phishing de OpenPhish, una por dominio, y 20 sitios legítimos de control (mensajería, tiendas, bancos, inicios de sesión, noticias). La lista pública se desactivó durante la prueba para medir solo el análisis propio. Las direcciones están en `eval/fraudes-reales-2026-11-24.json`, escritas de forma que no se puedan abrir por accidente.

**Resultado con solo el HTML de la página**

| Grupo | Alcanzables | Advertidas o detenidas | Pasaron | Tasa |
|---|---|---|---|---|
| Fraudes reales | 36 de 40 (4 ya no respondían) | 33 | 3 | 92 % de detección |
| Sitios legítimos | 14 de 20 (6 rechazan clientes automáticos) | 0 | 14 | 0 % de falsas alarmas |

**Las 3 que pasaron, abiertas en un navegador real a través de Guardian**

| Página | Qué ocurrió |
|---|---|
| Sitio falso de apuestas con el contenido cifrado y dibujado por scripts | El vigía lo leyó ya dibujado y Guardian lo detuvo |
| Inicio de sesión de correo genérico en un dominio sin relación | El vigía envió los datos que pide y Guardian lo advirtió |
| Tienda en un servicio de sitios gratuitos | El navegador (SmartScreen) la bloqueó antes de mostrarla; Guardian no llegó a ver contenido. Con la lista pública activada, Guardian la advierte |

Con el vigía, Guardian advirtió o detuvo 35 de las 36 fraudes alcanzables (97 %). Con la lista pública activada advierte las 36, pero eso no mide nada: la muestra sale de esa misma lista.

**Cómo leer estas cifras**

- La muestra es pequeña y viene de una lista de phishing ya reportado, en su mayoría suplantaciones de marcas conocidas. No representa todos los tipos de fraude ni los que nadie ha reportado todavía.
- La lista incluye copias de práctica de servicios conocidos hechas por estudiantes. Guardian las advierte igual que una suplantación real.
- La prueba con el vigía se hizo a mano sobre las páginas que pasaron, no sobre las 36.
- Un inicio de sesión de correo genérico en un dominio propio puede ser legítimo. Guardian lo advierte, no lo bloquea; es una fuente posible de falsas alarmas que la muestra de control no cubre.
- Ninguna cifra de esta sección es una garantía. La propuesta no promete una tasa de detección de fraude real; este resultado es una medición del prototipo.

**Caso que originó los cambios.** Una suplantación real de una empresa de mensajería, dibujada con JavaScript, pasó sin detectarse en la primera versión. Hoy Guardian la advierte por la marca presentada en un dominio ajeno, y el sitio oficial de esa empresa pasa sin alerta.

## 4. Pruebas de extremo a extremo

| Fecha | Qué se probó | Resultado |
|---|---|---|
| 17 nov | Bloqueo Kids por HTTP y HTTPS, solicitud de revisión, aprobación, orden pendiente y aplicada | Correcto |
| 17 nov | Advertencia Senior, "continuar" con pase de un solo uso, alerta privada hasta compartir | Correcto |
| 17 nov | Formularios locales sin el origen propio | Rechazados con 403 |
| 17 nov | Páginas educativas (salud, probabilidad) y noticias | No se bloquean |
| 17 nov | Aviso en vivo en el panel al bloquear | Llega en unos 2 s |
| 24 nov | `Guardian.exe` en una carpeta limpia: crea configuración, abre el navegador protegido, pide crear la cuenta | Correcto |
| 24 nov | Panel y páginas de prueba embebidos en el ejecutable | Correcto |
| 24 nov | Clave de proveedor guardada desde el panel | No aparece en ninguna respuesta |
| 24 nov | Claves ficticias en OpenAI y Google | Los dos servicios responden con error de clave y la página queda como no evaluada |
| 24 nov | Sitio oficial de una empresa de mensajería y su suplantación | El oficial pasa; la suplantación se advierte |
| 24 nov | Engaño dibujado con JavaScript (página de prueba) | Advertido por los datos que pide |
| 24 nov | Enlace de instalación de la cuenta, en un mismo equipo con carpetas y puertos separados: enlace por la puerta de equipos (la que publicaría el túnel) y por la red local; descarga del instalador; dos equipos vinculados con el mismo enlace; un tercero rechazado por el plan; regla del responsable aplicada en ambos; alertas privadas por empezar en Senior; reabrir el archivo no gasta cupo; anular el enlace; el panel no responde fuera de la dirección local | 33 de 33 comprobaciones correctas |
| 24 nov | Enlace con dominio propio a través de un túnel real de Cloudflare (subdominio con HTTPS), con datos temporales: página de instalación y descarga por internet, equipo vinculado por el dominio, visto como conectado, páginas de prueba, regla del responsable aplicada y bloqueo registrado; el dominio no entrega el panel; al cerrar Guardian el túnel se cierra | 20 de 20 comprobaciones correctas |
| 25 nov | Ensayo de la demostración (`scripts/ensayo-demo.mjs`) con la clave real y un navegador de verdad: en Kids se detienen el casino por HTTP y HTTPS y la página que intenta manipular al analizador, se advierte el engaño dibujado con JavaScript y pasan salud, probabilidad y noticias; en Senior se advierte la tienda engañosa y pasan las noticias; el dominio público responde y no entrega el panel | 19 de 19 comprobaciones correctas |
| 25 nov | Recorrido de las siete secciones del panel con los datos reales, y enlace de instalación creado y anulado desde la interfaz, comprobado por el dominio | Sin errores de JavaScript; enlace y descarga correctos |

## 5. Correcciones

| Fecha | Caso | Impacto | Corrección | Repetición de la prueba |
|---|---|---|---|---|
| 17 nov | Los intentos sin clave contaban para el límite diario de consultas | El límite se agotaba sin consumo real | El límite cuenta solo análisis de páginas con proveedor configurado | Correcto |
| 24 nov | El mensaje de error de un proveedor citaba parte de la clave y quedaba en el historial | Fragmento de clave visible en el panel | El detalle va al registro del servidor; el historial guarda solo el código de error | Correcto |
| 24 nov | Un aviso de phishing del alojamiento llegaba como error 403 y no se analizaba | El responsable no recibía la alerta | Las páginas de error con HTML también se analizan | Advertido en la repetición |
| 24 nov | Una suplantación real dibujada con JavaScript pasó sin detectarse | Riesgo omitido en un caso real | Se envían metadatos y datos pedidos, se añadió el vigía y se ampliaron las instrucciones de fraude | Advertido en la repetición; evaluación completa repetida |
| 24 nov | En sitios HTTPS el agente rechazaba el análisis del vigía porque comparaba el origen con el puerto `:443` | El contenido dibujado con JavaScript no se analizaba en sitios reales | El origen se compara sin el puerto por defecto | Un sitio falso de apuestas que antes pasaba queda detenido |
| 24 nov | Una página que se reescribe entera al cargar dejaba al vigía sin observar nada | Contenido sin analizar | El vigía vuelve a engancharse al documento nuevo | Correcto en la repetición |
| 24 nov | Páginas con solo un título breve ("Instagram" en un dominio ajeno) no se enviaban a analizar | Suplantaciones sin detectar | Un título basta para analizar | Cuatro páginas reales que pasaban quedan advertidas |
| 24 nov | Un resultado guardado seguía valiendo después de cambiar las instrucciones | Veredictos desactualizados | Las instrucciones forman parte de la clave de reutilización | Correcto en la repetición |
| 24 nov | Al cerrar Guardian, el proceso del túnel seguía abierto y el dominio quedaba apuntando a un programa cerrado | Procesos acumulados y un dominio que no responde | El túnel queda atado a Guardian con un objeto de trabajo de Windows y termina con él | Sin procesos del túnel tras cerrar Guardian |

## 6. Pendiente

- Instalación por enlace en un segundo equipo físico (aviso de SmartScreen incluido). Hasta ahora el equipo que instala y el principal fueron la misma máquina, aunque la comunicación pasó por internet.
- Evaluación con OpenAI y Google, cuando el equipo tenga las claves y defina los modelos.
- Acuerdo de dos integrantes sobre las etiquetas de los 40 casos.
- Entrevistas y prueba de uso con seis participantes.
- Comparación de los tiempos medidos con un cronómetro en sesiones controladas.
