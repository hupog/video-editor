# Plan del spike

Estado: **propuesta, pendiente de aprobación**. El código vive en `spikes/`, es desechable y no pasa al producto.

## A. Interfaz con Iced

**Pregunta:** ¿puede Iced 0.14 mover un timeline grande y reproducir vídeo a la vez, usando el dispositivo que él mismo crea?

| Prueba | Método | Aprueba si |
|---|---|---|
| A1. Timeline | 500 clips en 6 pistas; desplazamiento y zoom automáticos, 20 s | p95 ≤ 16,6 ms y p99 ≤ 25 ms |
| A2. Margen | Igual con 2000 clips | Informativa |
| A3. Vídeo | Proxy 1080p30 con audio, 60 s, por `VideoSurface` | < 1 % perdidos; desfase p95 ≤ 40 ms |
| A4. Todo a la vez | A1 y A3 simultáneas, 30 s | Cumple ambos umbrales |
| A5. Compositor | 3 capas, color y texto con 2 bind groups | Funciona sin copias por CPU |
| A6. Robustez | Redimensionar, minimizar, cambiar de monitor, 20 saltos | Sin cierres; se recupera en < 500 ms |
| A8. Varias pistas | 3 vídeos 1080p30 distintos a la vez, 30 s | < 1 % perdidos en cada uno |
| A9. Interacción | Arrastrar clips con imán sobre 2000 clips | p95 ≤ 16,6 ms |
| A7. Básicos | Tildes y ñ, arrastrar ficheros, diálogo nativo, escala 150 % | Todo funciona |

**Mediciones:** intervalo entre fotogramas y tiempo de `prepare` con `tracing`; desfase calculado entre el tiempo del fotograma presentado y el reloj de audio. Un clip con destello y pitido permite que confirmes a simple vista que el cálculo es correcto. Las pruebas se ejecutan en Windows con compilación optimizada.

**Si falla:**
1. Se identifica la causa y se prueba una corrección acotada.
2. Si el problema es el dispositivo de Iced, se prueba el bucle de ventana propio.
3. Si sigue fallando, se repiten A1, A3 y A4 con Slint 1.19 y te traigo la comparación. Slint es GPL, comercial o gratuita con atribución, así que el cambio también es una decisión de licencia.

**Fuera de alcance:** diseño visual, contratos, persistencia e IA. El MacBook queda para la iteración 4.

## B. LLM local en este PC

**Pregunta:** ¿puede un modelo local en 16 GB de VRAM generar borradores útiles?

- **Montaje:** Ollama y 2 modelos con soporte de herramientas que quepan en memoria, elegidos al empezar entre los disponibles.
- **Prueba:** 5 briefs en español con transcripciones reales de 5 min y las herramientas de `arquitectura.md`. Los mismos casos con Claude sirven de referencia.

| Criterio | Aprueba si |
|---|---|
| Timeline válido con 2 correcciones como máximo | ≥ 4 de 5 |
| Tiempo por borrador | ≤ 60 s |
| Calidad, evaluada por ti sin saber qué modelo es | ≥ 3 de 5 "utilizable" |

Si falla un criterio, se descarta el LLM local, como pediste. Whisper no se ve afectado: la transcripción sigue siendo local.

Claude necesita una clave de API y tiene un coste pequeño por ejecución. Solo se usa material propio, sin fotos ni datos de otras personas.

## Preparación

| Requisito | Estado |
|---|---|
| Rust 1.101 en Windows, con Visual C++ | Listo, compila y enlaza |
| FFmpeg 9.1 LGPL en Windows | Listo, arranca |
| Rust 1.100.1 en WSL | Instalado; falta compilador de C |
| LLVM en Windows (`libclang`) | Falta; lo necesitan los enlaces de FFmpeg |
| Ollama y modelos | Falta; solo para la parte B |

Las dos plataformas se fijarán a la misma versión de Rust al crear el workspace.

## Entregables
Tabla de resultados, decisión sobre cada pregunta y límites medidos que afecten a la arquitectura.
