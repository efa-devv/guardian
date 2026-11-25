# Inventario de proveedores y modelos

Actualizado el 24 de noviembre de 2026. El proveedor y el modelo de cada análisis quedan registrados en la alerta y en cada ejecución de la evaluación.

## Proveedores

| Proveedor | Modelo configurado | Interfaz | Estado | Tarifa usada para estimar (US$ por millón de tokens) |
|---|---|---|---|---|
| Anthropic | `claude-opus-5-5` | Messages API, `POST /v1/messages`, versión `2026-10-21` | Integrado y evaluado | 4 entrada, 20 salida |
| OpenAI | Por definir | Chat Completions, `POST /v1/chat/completions` | Adaptador escrito, sin probar con clave real | Por definir |
| Google | Por definir | Gemini API, `generateContent` | Adaptador escrito, sin probar con clave real | Por definir |

Los tres adaptadores comparten el mismo esquema de salida y la misma validación. En uso normal se consulta un solo proveedor por análisis.

## Para qué se usa cada llamada

| Uso | Entrada | Salida | Cuándo |
|---|---|---|---|
| Clasificación de página | Perfil, dominio, título y texto visible (hasta 6000 caracteres) | Categoría, hasta 5 señales, explicación breve, suficiencia de información | En cada página nueva del navegador protegido |
| Sugerencia de descanso | Cifras agregadas de actividad (minutos, sesiones, pausas) | Texto de 3 o 4 frases | Cuando el responsable pulsa "Ver sugerencia de descanso" |
| Evaluación | Los mismos campos de la clasificación, con casos ficticios | La misma salida | Cuando el equipo ejecuta la pestaña "Evaluación" |

## Parámetros

- Salida estructurada con un esquema JSON de cuatro categorías: `apuestas`, `sexual_explicito`, `posible_engano`, `ninguna`.
- Anthropic: esfuerzo bajo, máximo de 4000 tokens de salida, respaldo del servidor ante rechazos.
- Espera máxima de 25 segundos y un reintento ante fallos transitorios.
- Reutilización del resultado durante 24 horas si coinciden texto, perfil, proveedor y modelo.

## Resultados de la evaluación

| Fecha | Proveedor y modelo | Conjunto | Aciertos | Falsas alarmas | Riesgos omitidos | No evaluados | Latencia media | Costo |
|---|---|---|---|---|---|---|---|---|
| 24 nov 2026 | Anthropic `claude-opus-5-5`, instrucciones finales | Ajuste (20) | 20 de 20 | 0 | 0 | 0 | 2,7 s | US$0,25 |
| 24 nov 2026 | Anthropic `claude-opus-5-5`, instrucciones finales | Reservado (20) | 20 de 20 | 0 | 0 | 0 | 2,9 s | US$0,26 |
| Pendiente | OpenAI | Ajuste y reservado | | | | | | |
| Pendiente | Google | Ajuste y reservado | | | | | | |

La meta del proyecto es 18 aciertos de 20 en el reservado por modelo. El historial completo de ejecuciones y la prueba con fraudes reales están en el [registro de pruebas](registro-de-pruebas.md).

Los 40 casos están en `eval/casos.json`. Sus etiquetas son una propuesta: falta que dos integrantes las revisen y las acuerden, como indica la propuesta del proyecto.

## Condiciones de los proveedores

Antes de usar datos reales, el equipo debe revisar las condiciones de retención y uso de datos de cada proveedor. Borrar el historial en Guardian no borra lo que el proveedor conserve.
