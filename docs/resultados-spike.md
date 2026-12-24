# Resultados del spike

Medido el 24 de diciembre de 2026 en el sobremesa de referencia (Ryzen 7 8700F, RTX 5060 Ti de 16 GB, Windows 11), con Vulkan.

## A. Interfaz con Iced: aprobada, a falta de A7

| Prueba | Límite | Resultado |
|---|---|---|
| A1. Timeline de 500 clips | p95 ≤ 16,6 ms | 8,1 ms |
| A2. Timeline de 2000 clips | — | 9,2 ms |
| A3. Vídeo 1080p de 60 s | < 1 % perdidos, sincronía ≤ 40 ms | 0 %, p95 15,5 ms |
| A4. Vídeo y timeline a la vez | los dos anteriores | p95 7,4 ms, 0 % perdidos |
| A5. Tres capas con color y texto | se ve bien | correcto, tildes incluidas |
| A6. Redimensionar y 20 saltos | sin fallos | 20 de 20, p95 44 ms |
| A8. Tres vídeos 1080p simultáneos | < 1 % perdidos | 0 de 1800 |
| A9. Arrastrar con 2000 clips | p95 ≤ 16,6 ms | 10,0 ms |

A1 y A2 se midieron antes de los últimos arreglos de reproducción, que no afectan al timeline.

**No probado:** cambio de monitor (solo hay uno) y A7, que es manual: escribir ñ y tildes, arrastrar ficheros, diálogo nativo y escala del 150 %.

### Lecciones para el reproductor
- El audio no arranca hasta que el primer fotograma está listo; si no, hay cortes al empezar.
- Tras un salto, el decodificador pide vaciar el audio cuando ya ha parado. Si lo pide la interfaz, puede bloquearse.
- El decodificador usa 3 hilos: más hilos añaden retraso.
- El primer fotograma tras un salto se muestra al momento, sin esperar al reloj.

## B. LLM local: cumple los límites técnicos, falta tu valoración

Cinco briefs por modelo y 75 s como máximo. «Limpios» son los borradores que además cumplen todas las comprobaciones automáticas: contenido obligatorio y vetado, cortes limpios y sin repeticiones.

| Modelo | Válidos | Limpios | Segundos por borrador válido |
|---|---|---|---|
| `gemma4:12b` | 4 | 3 | 10–27 |
| `gemma4:26b` | 4 | 3 | 17–27 |
| `qwen3.6:35b-a3b` | 4 | 3 | 27–45 |
| `ornith-1.5:9b` | 5 | 2 | 19–35 |
| `gpt-oss:20b` | 4 | 2 | 18–72 |

- **Propuesta:** `gemma4:12b`, el más rápido con el mejor número de borradores limpios. Es el valor por defecto si se elige Ollama.
- Cinco casos por modelo son pocos: las diferencias de un caso no son concluyentes.
- Las transcripciones son inventadas y no se comparó con Claude porque no había clave.
- **Falta:** tu valoración en `valoracion-ciega.md`.
