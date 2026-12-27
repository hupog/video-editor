# Arquitectura

Estado: **en uso**. Escrita el 24-12-2026, antes del código; las secciones 2 a 16 mezclan lo construido y el diseño previsto.
Requisitos de origen: `../video-editor-prompt.md`. Plan: `plan-iteraciones.md`. Spike: `plan-spike.md`.

## 1. Decisiones ya tomadas

| Tema | Decisión |
|---|---|
| Equipos de referencia | Sobremesa: Ryzen 7 8700F, RTX 5060 Ti 16 GB, Windows 11. Portátil: MacBook Air M3 |
| Edición manual | Editor completo al estilo de Premiere o DaVinci. La IA solo crea el punto de partida |
| macOS | Hay `.dmg` para Apple Silicon, compilado y probado en GitHub; falta probar la ventana en un Mac |
| IA en portátiles | Principalmente en la nube |
| LLM local | Se evalúa en el sobremesa y se descarta si no cumple los criterios de `plan-spike.md` |
| Datos a la nube | Solo texto y números, con aviso antes del primer envío. Nunca vídeo ni audio completos |
| Claves | En la variable `ANTHROPIC_API_KEY`; el editor no guarda ninguna |
| Objetivo de 60 s | Desde "Generar", con el análisis terminado |
| Exportación sin GPU compatible | H.264 de Media Foundation. Sin x264 |
| YouTube, Instagram, TikTok | No se descarga de ellos |
| Entorno | Código en WSL; compilación y ejecución en Windows |
| Código | Sin comentarios ni rustdoc. `unsafe` solo en módulos de FFI y GPU, con `#[expect(unsafe_code, reason = "…")]` |
| Documentación | Contexto y decisiones en la memoria persistente. Estos documentos existen para tu revisión |

## 2. Cambios respecto al prompt

Todos nacen de comprobaciones en el código fuente o en las versiones publicadas.

### 2.1 El dispositivo `wgpu` lo crea Iced, no `bootstrap`
Iced 0.14 crea su propio `Device` dentro de su compositor y no acepta uno externo. Sí lo entrega al widget `Shader` en `Primitive::prepare`, y `wgpu::Device` se puede clonar.

**Propuesta:** la interfaz entrega ese dispositivo a través de `video-surface` cuando aparece el visor. El núcleo compone sobre él, sin copias entre dispositivos.

**Alternativa:** escribir nuestro propio bucle de ventana y usar solo `iced_wgpu::Engine`, que sí acepta un dispositivo externo. Perderíamos el runtime de Iced (tareas y suscripciones). Solo se usará si la propuesta falla en el spike.

### 2.2 Ese dispositivo tiene límites
- `wgpu` queda fijado a la versión 27, la de Iced 0.14. La última es la 31.
- Máximo de **2 bind groups** y ninguna característica opcional activada. Los shaders se diseñan con ese límite.
- YUV llega como planos separados (R8 y RG8), no como textura NV12 nativa.

### 2.3 La exportación usa otro dispositivo
Vista previa, exportación y CLI comparten el mismo motor y los mismos shaders. Exportación y CLI crean un dispositivo propio, para no competir con la interfaz. Pruebas de fotograma comprueban que el resultado coincide dentro de una tolerancia.

### 2.4 Crate `video-surface`
`contracts` debe poder viajar por red, así que no puede contener tipos de `wgpu`. `video-surface` los aísla. `ui` puede depender de `contracts`, `ui-kit` y `video-surface`.

### 2.5 `rusqlite` en lugar de `sqlx`
SQLite es síncrono. `rusqlite` en un hilo dedicado es más directo.

Los vídeos de ejemplo se comparan en Rust, sin `sqlite-vec`: son decenas o cientos de filas y se comparan palabras y perfil, no vectores de un modelo. Se evita una dependencia nativa en C en Windows y macOS. Si algún día hay un modelo de *embeddings* y miles de filas, el cambio queda detrás de `ExampleRepository`.

### 2.6 SDK oficial de Claude
Existe un SDK oficial de Rust, `anthropic`, en beta (0.1.x). Se usa con versión fijada, detrás de `AiProvider`. `reqwest` queda para proveedores compatibles con OpenAI y medios web.

## 3. Componentes

```mermaid
flowchart TB
  subgraph Clientes
    UI[ui] --> KIT[ui-kit]
    CLI[cli]
  end
  UI --> C[contracts]
  CLI --> C
  UI --> VS[video-surface]
  APP[application] -.implementa.-> C
  APP --> D[domain]
  subgraph Adaptadores
    AI[ai-providers]
    MA[media-analysis]
    MIO[media-io]
    R[render]
    AU[audio]
    ST[storage]
    WM[web-media]
  end
  AI & MA & MIO & R & AU & ST & WM -.implementan puertos.-> D
  R -.implementa.-> VS
  B[bootstrap] --> APP
  B --> Adaptadores
  AD[app-desktop] --> B
  AD --> UI
  AC[app-cli] --> B
  AC --> CLI
```

## 4. Workspace y dependencias

```
video-editor/
  Cargo.toml            versiones y lints comunes
  crates/{domain,contracts,video-surface,application}
  crates/{ai-providers,media-analysis,media-io,render,audio,storage,web-media}
  crates/pipeline       une FFmpeg, Whisper y GPU: analizar y exportar
  crates/{bootstrap,ui-kit,ui,cli,app-desktop,app-cli}
  crates/contract-tests conformidad y dobles de prueba
  xtask/                comprobación de arquitectura, esquemas, empaquetado
  spikes/               código desechable, fuera del workspace
```

| Crate | Dependencias internas permitidas |
|---|---|
| `domain`, `contracts`, `video-surface`, `ui-kit` | ninguna |
| `application` | `domain`, `contracts` |
| `render` | `domain`, `video-surface` |
| Resto de adaptadores | `domain` |
| `pipeline` | `domain`, `audio`, `media-io`, `media-analysis`, `render`, `video-surface` |
| `ui` | `contracts`, `ui-kit`, `video-surface` |
| `cli` | `contracts` |
| `bootstrap` | núcleo, adaptadores, `contracts`, `video-surface` |
| `app-desktop` / `app-cli` | `bootstrap` + `ui` / `cli` |
| `contract-tests` | `contracts`; solo se usa como dependencia de desarrollo |

`cargo xtask arch` lee `cargo metadata` y falla ante cualquier dependencia fuera de la tabla. Los crates se crean cuando hacen falta, no todos el primer día.

## 5. Contratos

Traits con `async-trait`, `Send + Sync`, usables como `Arc<dyn …>`.

| Trait | Operaciones principales |
|---|---|
| `ProjectService` | `create`, `open`, `list`, `rename`, `delete` |
| `MediaLibraryService` | `import(paths) -> JobId`, `list_assets`, `asset`, `remove`, `thumbnail` |
| `AnalysisService` | `analyze(asset) -> JobId`, `analysis(asset)`, `transcript(asset)` |
| `DictationService` | `start`, `stop -> JobId`, `result(job)` |
| `AiEditService` | `generate_draft(project, brief) -> JobId`, `refine(project, text) -> JobId`, `preview_outbound(project)` |
| `TimelineService` | `snapshot(project) -> Arc<TimelineDto>`, `apply(project, expected_revision, commands)`, `undo`, `redo` |
| `PlaybackService` | `open`, `play`, `pause`, `seek`, `set_rate`, `watch_state` |
| `ExportService` | `presets`, `export(project, preset, path) -> JobId` |
| `JobService` | `status(job)`, `cancel(job)`, `watch_progress(job)` |
| `SettingsService` | `profile`, `save_profile`, `providers`, `set_api_key`, `test_provider` |
| `LearningService` | `rate_export`, `preferences`, `forget` (iteración 2) |
| `WebMediaService` | `search`, `download -> JobId` (iteración 2) |
| `EventStream` | `subscribe(filter)` |

`preview_outbound` devuelve el texto exacto que se enviaría. Alimenta el aviso de privacidad.

**Reglas**
- `apply` es atómico: se aplican todos los comandos o ninguno. Si `expected_revision` no es la actual, devuelve `Conflict`.
- Una clave de API se puede escribir, nunca leer.
- Los identificadores son UUID v7. Los tiempos son enteros.

**DTO principales:** `ProjectSummary`, `AssetDto`, `AnalysisDto`, `TranscriptDto`, `TimelineDto { revision, … }`, `TimelineCommandDto`, `BriefDto`, `PlaybackStateDto`, `ExportPresetDto`, `EditorialProfileDto`, `JobStatusDto`.

**Errores**

```rust
pub enum ServiceError {
    NotFound { entity: EntityKind, id: String },
    Invalid { violations: Vec<Violation> },
    Conflict { current_revision: u64 },
    Cancelled,
    Unavailable { service: String, retry_after_ms: Option<u64> },
    Timeout,
    VersionMismatch { expected: u32, found: u32 },
    ConsentRequired,
    Internal { diagnostic_id: String },
}
```

La interfaz traduce cada variante. Los errores no llevan texto para el usuario.

## 6. Eventos

**De dominio** (internos): `ProjectCreated`, `AssetImported`, `AnalysisCompleted`, `TimelineCommitted { commands, origin }`, `DraftGenerated`, `ExportCompleted`.

**De integración:**

| Flujo | Contenido | Canal | Si el cliente se retrasa |
|---|---|---|---|
| `EventStream` | `JobFinished`, `JobFailed`, `TimelineChanged`, `AssetAnalyzed`, `AiDraftReady` | `broadcast` | Recibe `Lagged` y vuelve a consultar |
| Progreso por trabajo | fase y porcentaje, ≤ 10 Hz | `watch` | Solo ve el último valor |
| Reproducción | posición, buffer, fotogramas perdidos, ≤ 30 Hz | `watch` | Solo ve el último valor |
| Cola de trabajos | interna | `mpsc` acotado | Contrapresión |
| Resultado de CPU | interno | `oneshot` | No aplica |

Cada evento lleva `version`, `sequence`, `timestamp` y, si procede, `job_id`. `origin` distingue IA y usuario, imprescindible para aprender de las correcciones.

## 7. Puertos de salida

| Puerto (`domain::ports`) | Implementación | Después |
|---|---|---|
| `AiProvider`, `AiConnections` | `ai-providers`: API de Claude, Ollama, y Claude Code o Codex con la suscripción del usuario | otros proveedores |
| `MediaProbe` | `media-io` | |
| `MediaAnalyzer` | `pipeline`: Whisper, silencios, escenas y ritmo | caras, embeddings |
| `VideoExporter` | `pipeline`: decodificar, componer y codificar | proxies |
| `CameraMeter` | `pipeline`: recorrido de la cámara para estabilizar | |
| `ProjectRepository`, `SettingsRepository` | `storage` (SQLite) | sincronización opcional |

Decodificador, compositor, mezclador y transcriptor no son puertos: solo los usa `pipeline`, y se prueban por separado. Se añadirá un puerto cuando haya una segunda implementación.

## 8. Modelo de tiempo y timeline

**Tiempo:** `TimeCode` es un `i64` en *flicks* (1/705 600 000 s). Representa exactamente 24, 25, 30, 60, 23,976, 29,97 y 59,94 fps, y también 44,1 y 48 kHz. No hay errores de redondeo acumulados.

`domain` deriva `serde` y `schemars` para el timeline. Al leer JSON se repite la validación de los constructores, así que un fichero manipulado no crea estados inválidos.

**Modelo real** (`crates/domain/src/timeline.rs`):

- Un clip tiene `start`, `duration` y `content`. El contenido es un recurso, un título o un subtítulo.
- **Subtítulos y títulos son clips** como los demás, así que se mueven, cortan y recortan igual.
- `duration` se guarda exacta y el tramo de origen se calcula con la velocidad. Al revés, el redondeo provocaba solapes.
- Las transiciones no solapan clips: el anterior sigue reproduciéndose por debajo durante `transition_in`.
- `x` e `y` son fracciones del lienzo; 0 es el centro.

**Invariantes:** los clips de una pista no se solapan; el tramo de origen cabe en el recurso; la velocidad es mayor que cero; todo recurso existe.

**Comandos:** están en `edit.rs`. Cada uno es una función pura de timeline a timeline. IA y usuario usan los mismos.

**Deshacer:** no hay comandos inversos escritos a mano. Se guarda la diferencia (`Delta`) en ambos sentidos entre el timeline anterior y el nuevo, así que cualquier comando futuro se deshace sin código adicional.

### 8.1 Preparado para edición profesional

La interfaz lo mostrará por fases. Las filas marcadas con * aún no están en el modelo: se añaden sin cambiar lo existente.

| Concepto | Diseño |
|---|---|
| Pistas | Número libre de vídeo y audio; bloquear, silenciar, solo, ocultar y activar como destino |
| Vídeo y audio enlazados | Clips separados con un `link_id`; se editan juntos o se desenlazan |
| Propiedades animables | Posición, escala, rotación, opacidad, volumen y parámetros de efecto son `Animated<T>`: valor fijo o fotogramas clave con curva |
| Efectos | Lista ordenada por clip y capa de ajuste (`effects.rs`); cada uno se activa, se reordena y anima sus valores |
| Secuencias anidadas * | Un proyecto tiene varias; una secuencia puede ser un clip de otra (secuencias anidadas) |
| Marcadores | En la secuencia |
| Transiciones | En el clip entrante, con tipo, duración y curva. Cada lado se dibuja en su propio lienzo y un paso los une |

**Operaciones profesionales**, como comandos con inverso y disponibles también para la IA: insertar y sobrescribir, levantar y extraer, recorte *ripple*, *roll*, *slip* y *slide*, cuchilla en todas las pistas, cerrar huecos, selección múltiple, copiar y pegar atributos, y edición en tres puntos desde el monitor de origen.

**Gestos:** mientras se arrastra, la interfaz muestra una previsualización local. Solo al soltar se envía un comando, así que un gesto equivale a un paso de deshacer.

**IA sobre trabajo manual:** un refinado puede limitarse a la selección. Los clips y pistas bloqueados no se modifican nunca.

## 9. Contrato con el LLM

**Modelos por defecto (configurables):** `claude-opus-5-6` para planificar y `claude-haiku-5-5` para títulos y hashtags.

**Flujo**
1. Prefijo estable y en caché: instrucciones, herramientas, perfil y kit de marca.
2. Contenido variable: brief, transcripción con identificadores de segmento, resumen de análisis y miniaturas reducidas.
3. El modelo responde con llamadas a herramientas en streaming.
4. Se ejecutan sobre un borrador aislado, y solo cuando la respuesta termina con `tool_use`.
5. Cada error vuelve como `tool_result` con `is_error`. Máximo 2 rondas de corrección.
6. `finish_draft` valida y confirma todo como **un solo paso de deshacer**.

**Herramientas:** `set_plan`, `add_clip`, `trim_clip`, `split_clip`, `move_clip`, `remove_clip`, `add_caption`, `set_caption_style`, `add_title`, `set_transition`, `set_music`, `reframe`, `set_audio`, `finish_draft`.

```json
{
  "name": "add_clip",
  "description": "Adds a segment of an asset to a track. Times are milliseconds in the source asset.",
  "strict": true,
  "input_schema": {
    "type": "object",
    "additionalProperties": false,
    "required": ["ref", "asset_ref", "track", "source_in_ms", "source_out_ms"],
    "properties": {
      "ref": { "type": "string", "description": "New short name for this clip, such as c1." },
      "asset_ref": { "type": "string" },
      "track": { "type": "string", "enum": ["main", "overlay"] },
      "source_in_ms": { "type": "integer" },
      "source_out_ms": { "type": "integer" }
    }
  }
}
```

- El modelo usa nombres cortos y milisegundos. La aplicación los traduce a UUID y ajusta al fotograma.
- Refinar usa las mismas herramientas sobre el timeline actual. El resultado es una lista de comandos.
- Se controlan rechazos, cortes por longitud, fallos de esquema, límites de uso y falta de red. El proyecto nunca queda a medias.
- La transcripción es contenido no confiable. Las herramientas solo editan el borrador, así que una instrucción oculta en un vídeo no puede leer ficheros ni enviar nada.

**Retención:** `claude-opus-5-6` exige 30 días de retención de datos en Anthropic. Durante el desarrollo solo se usa material del propio desarrollador. Antes de probar con imágenes de otras personas, el usuario cambiará el modelo.

**Coste orientativo:** con 30 000 tokens de entrada y 8 000 de salida, unos 0,28 $ por borrador a la tarifa actual (4 $ y 20 $ por millón). Es un supuesto; se medirá en la iteración 1a.

## 10. Render y reproducción

```
Original o proxy → decodificación → cola acotada → textura GPU → compositor ┬→ VideoSurface → visor
                                                                            └→ NV12 → codificador
Audio → decodificación → mezcla por bloques de 0,25 s → bloques listos, sin bloqueos → cpal (reloj maestro)
```

- El reloj de audio manda. El vídeo repite o descarta fotogramas para seguirlo. Sin salida de audio se usa un reloj monotónico.
- El sonido se mezcla solo alrededor del cabezal (10 s por delante) y la exportación lo mezcla según lo escribe, así que la memoria no depende de la duración. Atenuación, limpieza de voz, cambios de velocidad y secuencias anidadas conservan su estado entre bloques.
- **Efectos de sonido:** filtros, envolventes y reverberación propios en `audio/src/rack.rs`, sin latencia, así que no mueven el sonido respecto a la imagen. Orden por clip: limpieza → velocidad → puerta → ecualizador → eses → compresor → reverberación → lado → volumen, fundidos y atenuación. Orden por pista: suma de clips → efectos → volumen de la pista. Trabajan muestra a muestra, así que el tamaño del bloque no cambia el resultado, y al saltar se procesa antes el tiempo que tarda en asentarse su estado. Con velocidad variable, al revés o conservando el tono, los efectos actúan sobre el sonido ya cambiado; al conservar el tono, un salto elige otros empalmes, así que suena igual pero las muestras no son las mismas. La cola de la reverberación se suma después del final del clip, hasta el final del montaje o del clip anidado.
- Solo tienen suma propia las pistas con efectos y, en la vista previa, las que se miden (`mixer/strip.rs`). Sin efectos, las muestras son las de siempre. La atenuación escucha las voces con los efectos de su clip y sin los de su pista.
- **Medidores:** picos por ventanas de 50 ms, calculados al mezclar y publicados con cada bloque. El hilo del reproductor lee los del instante que se oye; la función de audio no hace nada nuevo.
- Conversión de color y composición en shaders, en espacio lineal Rec. 709.
- Los pasos de color (`grades.rs`) van en pasadas propias antes de la corrección básica y los efectos, cada una con su textura de curvas; un clip sin pasos no tiene coste. La cámara log se convierte al leer el fotograma.
- **Material de móvil:** hay que admitir rotación, frecuencia variable y HDR (HLG, 10 bits), habituales en iPhone. HDR se convierte a SDR al componer, salvo al exportar en HDR.
- **Efectos:** pasos aparte del compositor (`render/src/passes.rs`), que solo se crean si algún clip tiene efectos, modo de fusión o transición. Los desenfoques grandes se calculan en copias de 1/2 a 1/16. Un plan en CPU (`render/src/effects.rs`) decide los pasos.
- **Estabilización:** `media-analysis/src/camera.rs` sigue esquinas entre fotogramas grises de 360 px como máximo y guarda desplazamiento, giro y tamaño de cada uno. El recorrido va en el timeline (`steady.rs`), una vez por tramo de recurso, así que cortar un clip no lo copia. El suavizado se calcula al dibujar, con el tiempo del fotograma que de verdad se enseña, y solo cambia de dónde se lee la imagen (`uv_*`): no hay pasada ni uniform nuevos, y máscaras, efectos y encuadre no se mueven.
- Textos con `cosmic-text`, el mismo motor en vista previa y exportación. Las fuentes se incluyen en la app.
- Proxy: H.264, 1080 px como máximo en el lado corto, fotogramas clave frecuentes y frecuencia constante.

```rust
pub struct GpuHandle { pub device: wgpu::Device, pub queue: wgpu::Queue }

pub struct SurfaceFrame { pub view: wgpu::TextureView, pub size: (u32, u32), pub sequence: u64 }

pub trait VideoSurface: Send + Sync {
    fn attach(&self, gpu: GpuHandle);
    fn detach(&self);
    fn latest_frame(&self) -> Option<SurfaceFrame>;
}
```

`attach` se repite si se pierde el dispositivo. Un anillo de 3 texturas evita escribir en la que se muestra.

**Alternativa evaluada:** grafos de filtros de FFmpeg para exportar. Se descarta porque obligaría a mantener dos motores y la vista previa dejaría de coincidir con el resultado.

**Codificadores H.264, por orden:** Windows, `h264_nvenc` → `h264_qsv` → `h264_amf` → `h264_mf`. macOS, `h264_videotoolbox`. Se prueba uno real al arrancar, no basta con que aparezca en la lista.

**Codificadores H.265, por orden:** Windows, `hevc_nvenc` → `hevc_qsv` → `hevc_amf` → `hevc_mf` → `libkvazaar` (procesador, 8 bits). macOS, `hevc_videotoolbox`. En 10 bits no hay alternativa por procesador. ProRes usa `prores_ks`; DNxHR, `dnxhd`. Todos están en la compilación LGPL.

**Salida de 10 bits:** el compositor trabaja en coma flotante de 16 bits. `render::Master` lee esa imagen con 10 bits y color 4:4:4, y `media-io` la reduce a lo que pide cada codificador. H.264 y H.265 de 8 bits siguen por NV12.

**Salida en HDR:** la imagen se mezcla igual que en SDR, en luz lineal con primarios Rec. 709 y 1,0 = 203 nits, para que el material SDR salga idéntico. `Compositor::in_hdr` compila los mismos sombreadores con `HDR = true`: no recorta por encima de 1 y admite valores negativos, que son los colores de BT.2020 fuera de Rec. 709. Los pasos que trabajan entre 0 y 1 (curvas, tintes, .cube, grano) reciben el color dividido por su canal más alto y devuelven ese brillo al final (`light.wgsl`). `render::Master` pasa a BT.2020, limita a 1000 nits y aplica HLG o PQ. La vista previa usa siempre el compositor SDR. `media-io::mastering` escribe los datos de HDR10 en el flujo H.265 (SEI) y en el archivo (`mdcv` y `clli`), sin depender del codificador.

**Licencia de FFmpeg:** compilación LGPL v3 con enlace dinámico. El instalador debe incluir la licencia, indicar cómo obtener el código fuente y permitir sustituir las DLL. Las patentes de H.264 y AAC son un asunto aparte que conviene consultar con legal. La versión se fija y se archiva con su hash, porque la descarga "latest" cambia a diario.

## 11. Concurrencia

| Hilo o grupo | Trabajo | Regla |
|---|---|---|
| Principal | Iced | Nunca espera |
| `tokio` | red, temporizadores, canales | Nada de CPU intensiva |
| `rayon` | análisis en CPU | Cancelable entre bloques |
| Decodificación | un hilo por flujo activo | Cola acotada |
| Composición | cadencia de vista previa | Descarta, no acumula |
| Exportación | hilo y dispositivo propios | Baja prioridad |
| Audio | callback de `cpal` | Sin bloqueos, reservas ni E/S |
| SQLite | un hilo escritor | WAL |

El planificador asigna cupos por recurso: GPU 1, CPU según núcleos menos 2, red 4. Prioridad: reproducción, acción del usuario, análisis. Reproducir pausa el análisis en GPU.

## 12. Análisis local

- **Transcripción:** Whisper large-v3-turbo como candidato en ambos equipos, con modelos menores como reserva. Vulkan en Windows, para no depender de NVIDIA, y Metal en macOS.
- **Caras:** `ort` con DirectML o CoreML. Solo detección, sin identificar personas. El modelo debe permitir uso comercial.
- **Silencios y escenas:** implementación propia en Rust.
- **Ritmo:** implementación propia en Rust: subidas de energía por bandas, tempo por autocorrelación y seguimiento de golpes. Un análisis antiguo se completa al usar la canción.
- Los modelos se descargan bajo demanda y se verifica su hash.

## 13. Datos y almacenamiento

| Tabla | Contenido |
|---|---|
| `example` | huella de estilo de cada proyecto exportado o vídeo de ejemplo, con su petición, su perfil y lo que se dice |
| `setting` | perfil editorial y permiso de nube |
| `project` | nombre, fechas, revisión actual |
| `asset` | ruta, hash, tipo, metadatos, licencia, origen |
| `project_asset` | relación entre ambos |
| `analysis` | tipo, versión del analizador, resultado |
| `project` (columna `timeline`) | JSON completo de la revisión actual |
| `history_step` | diferencia en ambos sentidos, origen y posición en el historial |
| `ai_draft` | brief, modelo, revisión inicial, tokens, coste, latencia |
| `export` | revisión, preset, ruta, valoración |

Las preferencias aprendidas se guardan en `setting`.

Cada edición es una transacción. Guarda el timeline completo y el paso de deshacer, así que tras un cierre inesperado se abre la última edición confirmada, con su historial. La diferencia entre `ai_draft` y `export` es la señal de aprendizaje, y se guarda desde el primer día.

```
<carpeta de los proyectos>          %LOCALAPPDATA%\video-editor si no se cambia
  projects.sqlite                   proyectos, historial, ajustes de la IA y versiones
  web-media/   brand/   models/     originales: no se borran solos
  light-copies/                     regenerable, 20 GB por defecto, borra lo menos usado
  logs/
<carpeta de configuración>/video-editor/settings.json
```

Los originales no se copian: se guarda ruta y hash, y se avisa si desaparecen. Se copian solo los medios descargados.

## 14. Seguridad y privacidad
- Primer envío a la nube bloqueado con `ConsentRequired` hasta aceptar el aviso.
- Con un modelo local seleccionado, el proveedor de nube ni se construye. Una prueba lo comprueba.
- Cada fichero importado se valida por contenido, tamaño y duración. FFmpeg procesa datos no confiables, así que se mantiene actualizado.
- Los registros no contienen claves, transcripciones ni briefs.

## 15. Objetivos de rendimiento

| Medida | Objetivo |
|---|---|
| Borrador desde "Generar", 5 min de material | < 60 s en p90 |
| Fotograma de interfaz | p95 ≤ 16,6 ms |
| Reproducción de proxy 1080p30 | < 1 % de fotogramas perdidos |
| Desfase de audio y vídeo | p95 ≤ 40 ms |
| Arranque hasta ventana usable | < 2 s |
| Análisis de 5 min | se mide en 1a y después se fija |

## 16. Riesgos

| Riesgo | Mitigación |
|---|---|
| Iced no rinde o su dispositivo limita el compositor | Spike antes de construir la interfaz |
| Iced 0.14 tiene un año y fija `wgpu` 27 | `wgpu` solo aparece en `render`, `video-surface` y `ui` |
| No hay Mac para probar | macOS se aborda en la iteración 4 |
| `ort` en versión candidata y SDK de Claude por debajo de 1.0 | Versiones fijadas y detrás de puertos |
| Alcance del editor: Premiere y DaVinci llevan décadas de desarrollo | Se construye por fases, empezando por las operaciones de uso diario |
| Varias pistas de vídeo simultáneas saturan la decodificación | Prueba A8 del spike; decodificación por hardware y proxies |
| Calidad de los borradores | Conjunto fijo de briefs y material para comparar cambios |
