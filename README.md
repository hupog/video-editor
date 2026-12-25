# Editor de vídeo

Editor de escritorio en Rust para vídeos verticales cortos. La IA prepara un borrador y después se edita a mano en un timeline profesional.

## Abrir la aplicación
En Windows: `C:\Users\hugog\dev\video-editor-app\iniciar.cmd`. Se actualiza con `tools/package.sh`.

## Desarrollo
El código vive en WSL y se compila en Windows.

| Tarea | Orden |
|---|---|
| Lint del núcleo | `mise exec -- cargo clippy --all-targets -- -D warnings` |
| Pruebas del núcleo | `mise exec -- cargo test` |
| Reglas de arquitectura | `mise exec -- cargo xtask arch` |
| Pruebas de vídeo, GPU y audio | `VE_TARGET=ve-target-ai tools/windows.sh 'cargo test --release -p media-io -p media-analysis -p render -p audio -p pipeline'` |
| Línea de órdenes | `tools/app.sh --help` |

## Configuración
Todo son variables de entorno; `.env.example` las lista.

| Variable | Uso | Por defecto |
|---|---|---|
| `VIDEO_EDITOR_DATA_DIR` | Proyectos y modelos | carpeta de datos locales del usuario |
| `VIDEO_EDITOR_SPEECH_MODEL` | Modelo de Whisper | `models/ggml-large-v3-turbo-q5_0.bin` en la carpeta de datos |
| `VIDEO_EDITOR_ASSISTANT` | IA inicial, hasta que se elige otra en la app: `claude`, `ollama` o `none` | `none` |
| `VIDEO_EDITOR_ASSISTANT_MODEL` | Modelo de IA | `claude-opus-5-6` o `gemma4:12b` |
| `VIDEO_EDITOR_OLLAMA_URL` | Servidor de Ollama | `http://127.0.0.1:11434` |
| `ANTHROPIC_API_KEY` | Clave, solo con `claude` | |
| `VIDEO_EDITOR_LOG` | Nivel de registro; el escritorio lo guarda en `editor.log`, en la carpeta de datos | `error` (órdenes), `warn` (escritorio) |

### Elegir la IA

En la app, pestaña **Ajustes de IA** o botón **Cambiar IA** del editor. Por línea de comandos: `ai show`, `ai set drafts claude-plan sonnet`, `ai test claude-plan sonnet`.

| Conexión | Necesita |
|---|---|
| `local` | Ollama con el modelo descargado |
| `claude-plan` | Claude Code con la sesión iniciada por el usuario (`claude auth login`) |
| `chatgpt-plan` | Codex con la sesión iniciada por el usuario (`codex login`) |
| `claude-key` | `ANTHROPIC_API_KEY` |

Las suscripciones usan el programa oficial instalado, en Windows o en WSL. El editor no lee ni guarda sus credenciales. Esos programas guardan las conversaciones en su propia carpeta.

## Atajos

| Tecla | Acción |
|---|---|
| Espacio, J, K, L | reproducir o pausar, retroceder 1 s, pausar, reproducir |
| ← → (con Mayús, 10) | un fotograma |
| ↑ ↓, Inicio, Fin | corte anterior y siguiente, principio, final |
| V, B, S | selección, cuchilla, imán |
| Ctrl+K, Ctrl+Mayús+K | cortar en el cabezal, cortar todas las pistas |
| Q, W | recortar principio o final hasta el cabezal, cerrando hueco |
| Supr, Mayús+Supr | borrar, borrar cerrando hueco |
| Ctrl+Z, Ctrl+Mayús+Z | deshacer, rehacer |
| Ctrl+C, Ctrl+X, Ctrl+V | copiar, cortar, pegar en el cabezal |
| Ctrl+D, Ctrl+A, Esc | duplicar, seleccionar todo, quitar la selección |
| M, D | marcador, activar o desactivar clip |
| +, −, Mayús+Z, Ctrl+rueda | zoom, ajustar a la ventana |

**Con el ratón:** el clic derecho abre opciones sobre un clip, un hueco, la cabecera de una pista o la regla. arrastrar un borde recorta; con Alt cierra el hueco y con Ctrl mueve el corte entre dos clips. Alt y arrastrar un clip cambia el contenido sin moverlo. Ctrl al soltar inserta en vez de sobrescribir.
