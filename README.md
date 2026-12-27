# Editor de vídeo

Editor de escritorio en Rust para vídeos verticales cortos. La IA prepara un borrador y después se edita a mano en un timeline profesional.

## Instalar
Descarga el programa de la [última versión publicada](https://github.com/hupog/video-editor/releases/latest). Aún no está firmado, así que el sistema avisa la primera vez.

- **Windows 10 (1809 o posterior) y Windows 11, de 64 bits:** abre el archivo `…-setup.exe`. Si sale «Windows protegió su PC», pulsa **Más información** y **Ejecutar de todas formas**. No pide permisos de administrador. El `.zip` lleva lo mismo sin instalar: descomprímelo y abre `video-editor-desktop.exe`.
- **macOS 13 o posterior, con chip de Apple:** abre el `.dmg` y arrastra **Video Editor** a Aplicaciones. Si no se deja abrir, ve a **Ajustes del Sistema → Privacidad y seguridad** y pulsa **Abrir igualmente**.

La primera vez, la aplicación pregunta tres cosas, que después se cambian en la pestaña **Ajustes**:

1. **Carpeta de los proyectos.**
2. **Modelo de voz,** para los subtítulos y para que la IA sepa qué se dice. Se descarga desde esa pantalla (574 MB) o se deja vacío; sin él, un vídeo con sonido no se analiza: no hay subtítulos automáticos, corte por escenas ni búsqueda de silencios.
3. **Dirección de Ollama,** solo si vas a usar la IA en tu equipo.

Para editar a mano no hace falta ninguna IA. Si la quieres, elígela en **Ajustes de IA** ([opciones](#elegir-la-ia)).

**Si mueves o cambias de nombre un vídeo,** el editor lo marca con «No se encuentra el archivo». Devuélvelo a su sitio o impórtalo desde la carpeta nueva: el montaje sigue igual.

**Desinstalar** no borra la carpeta de los proyectos.

## Desarrollo
`tools/package.sh` crea la carpeta con `video-editor-desktop.exe`. La aplicación es nativa de Windows y no necesita WSL. WSL solo es el entorno de desarrollo actual: el código se edita ahí y se compila en Windows. Las carpetas de cada equipo se detectan solas; hace falta el SDK de Vulkan 1.4.328.1, porque Whisper no enlaza con versiones más nuevas. Lo que no se encuentre se indica en `tools/local.env` (plantilla: `tools/local.env.example`), que no se guarda en git. No se admiten rutas de un equipo concreto en el repositorio: `cargo xtask arch` falla si encuentra alguna.

| Tarea | Orden |
|---|---|
| Lint del núcleo | `mise exec -- cargo clippy --all-targets -- -D warnings` |
| Pruebas del núcleo | `mise exec -- cargo test` |
| Reglas de arquitectura | `mise exec -- cargo xtask arch` |
| Pruebas de vídeo, GPU y audio | `tools/windows.sh 'cargo test --release -p media-io -p media-analysis -p render -p audio -p pipeline'` |
| Línea de órdenes | `tools/app.sh --help` |

## Versiones

- `master` es la rama principal: cada estado es una versión publicada.
- `development` recibe todo el trabajo.
- Las versiones siguen SemVer y se guardan en `version`, en `[workspace.package]` de `Cargo.toml`.

En macOS la publicación añade un `.dmg` para Apple Silicon, también sin firmar.

Para publicar: subir la versión en `development`, abrir una PR a `master` y fusionarla. La PR falla si la versión no es nueva. Al fusionar, `.github/workflows/release.yml` compila en un Windows limpio, crea la etiqueta `vX.Y.Z` y publica un instalador y un zip listo para usar. El instalador no pide permisos de administrador y lleva todas las DLL; aún no está firmado, así que Windows avisa al abrirlo. Si falla, las líneas del error salen como anotaciones en la página de la ejecución. Para probar esa compilación desde `development` sin publicar, el mensaje del commit lleva `[build]`.

## Configuración
Los valores elegidos en la aplicación se guardan en `settings.json`, en la carpeta de configuración del usuario. Las variables de entorno solo proponen valores antes de guardar los primeros ajustes.

| Variable | Uso | Si falta |
|---|---|---|
| `VIDEO_EDITOR_CONFIG_DIR` | Carpeta de `settings.json` | carpeta de configuración del usuario |
| `VIDEO_EDITOR_DATA_DIR` | Carpeta propuesta para los proyectos | carpeta de datos locales del usuario |
| `VIDEO_EDITOR_SPEECH_MODEL` | Modelo de Whisper propuesto | se pide |
| `VIDEO_EDITOR_OLLAMA_URL` | Dirección de Ollama propuesta | la que usa Ollama al instalarse |
| `ANTHROPIC_API_KEY` | Clave para la conexión `claude-key` | |
| `VIDEO_EDITOR_LOG` | Nivel de registro (ver [Espacio y diagnóstico](#espacio-y-diagnóstico)) | `warn` en el archivo, `error` en la pantalla de las órdenes |

### Elegir la IA

En la app, pestaña **Ajustes de IA** o botón **Cambiar IA** del editor. Por línea de comandos: `ai show`, `ai set drafts claude-plan sonnet`, `ai test claude-plan sonnet`.

| Conexión | Necesita |
|---|---|
| `local` | Ollama con un modelo que use herramientas; el medido es `gemma4:12b` |
| `claude-plan` | Claude Code con la sesión iniciada por el usuario (`claude auth login`) |
| `chatgpt-plan` | Codex con la sesión iniciada por el usuario (`codex login`) |
| `claude-key` | `ANTHROPIC_API_KEY` |

Las suscripciones usan el programa oficial instalado, en Windows o en WSL. El editor no lee ni guarda sus credenciales. Esos programas guardan las conversaciones en su propia carpeta.

**Qué se envía:** antes del primer envío a la nube, el editor enseña el texto que saldrá y pide permiso. Con él van las instrucciones fijas del editor y, mientras la IA trabaja, el resultado de cada cambio: textos, tiempos y nombres de archivos, pistas, estilos, efectos e imágenes guardados. Nunca vídeos, imágenes ni sonido. Claude Code y Codex pueden añadir datos técnicos, como el sistema y la carpeta temporal. Los modelos de Ollama que acaban en `cloud` y un Ollama en otro equipo también piden permiso.

**Sin internet** funciona todo menos la IA en la nube, la búsqueda de medios y el aviso de versión nueva. La petición y el montaje se conservan.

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
| I, O | entrada y salida, en el visor de origen o en el montaje |
| , . | insertar o sobrescribir en el cabezal el tramo del visor de origen |
| ; ' | levantar o extraer lo que hay entre las marcas del montaje |
| F, Mayús+F | buscar el clip en su origen, congelar la imagen del cabezal |
| Ctrl+G, Ctrl+Alt+V | agrupar o desagrupar, pegar ajustes |
| M, D | marcador, activar o desactivar clip |
| 1 a 9 | cámara que se ve desde el cabezal, en una multicámara |
| +, −, Mayús+Z, Ctrl+rueda | zoom, ajustar a la ventana |
| Intro | elegir el clip del cabezal; otra vez, el de la pista siguiente |
| Alt+← →, Alt+↑ ↓ | clip anterior o siguiente, clip de la pista de arriba o de abajo |

Estos son los atajos habituales. Se cambian en la pestaña **Atajos** de la pantalla inicial.

**Sin ratón:** la aplicación entera se recorre con el teclado, y un marco indica dónde estás.

| Tecla | Acción |
|---|---|
| Tab, Mayús+Tab | ir al control siguiente o al anterior |
| Intro o Espacio | pulsar el botón del marco |
| Flechas | cambiar el control deslizante (con Mayús, 10 pasos) o la opción de un grupo; moverse por un menú |
| Tecla Menú o Mayús+F10 | abrir en la línea de tiempo las opciones del clip elegido o, si no hay ninguno, las del cabezal; sobre los botones de una pista, las de la pista |
| Esc | cerrar el menú o la ventana y volver a donde estabas |

Espacio reproduce salvo si el marco está en un botón o escribes en un campo de texto. Al pulsar un botón con el ratón, Espacio sigue reproduciendo. Mientras escribes no funciona ningún atajo. Sin ratón, los clips se mueven cortando y pegando en el cabezal; el tamaño de los paneles solo se cambia con el ratón.

**Dictar:** el botón **Dictar** escribe lo que dices en la petición, para revisarlo antes de enviarlo. Se transcribe en tu equipo.

**Con el ratón:** **Ver** abre un medio en el visor de origen. Las separaciones entre paneles se arrastran. El clic derecho abre opciones sobre un clip, un hueco, la cabecera de una pista o la regla. Arrastrar un borde recorta; con Alt cierra el hueco y con Ctrl mueve el corte entre dos clips. Alt y arrastrar un clip cambia el contenido sin moverlo; con Alt+Mayús se desliza entre sus vecinos. Ctrl al soltar inserta en vez de sobrescribir.

## Opciones a la vista
El clic derecho, el inspector y los botones de la línea de tiempo enseñan solo las opciones elegidas para cada proyecto. **Más opciones…** está siempre al final: abre la lista completa por zonas, con buscador, y desde ahí se usa cualquiera al momento o se deja a la vista. Lo que un clip ya usa se sigue viendo en ese clip, y los atajos de teclado funcionan aunque la opción esté oculta.

- **Conjuntos:** Básico, YouTube y TikTok, Cine y Todo. **Guardar como mi conjunto** guarda lo que se ve ahora. El conjunto de los proyectos nuevos se elige aparte y al principio es Básico. Los proyectos anteriores se abren con todo a la vista.
- **La IA elige por ti:** después de guardar un borrador, y sin hacerte esperar, escoge las opciones que encajan con la petición y tu perfil, y lo explica en una línea. Si la IA no está o falla, decide una regla sencilla. Lo que eliges tú no se cambia nunca; **Restaurar** vuelve al conjunto de los proyectos nuevos y, si no es el tuyo, deja que la IA elija otra vez.
- **La IA puede usarlas todas**, se vean o no.

Por línea de comandos: `options list`, `options show <proyecto>`, `options use <proyecto> basic|social|cinema|all`, `options pin|hide <proyecto> <opción>…`, `options restore <proyecto>`, `options suggest <proyecto>` (la IA elige según el último borrador) y `options default <conjunto>` o `--like <proyecto>`.

## Exportar
Desde la aplicación o con `export`: `--format 9x16`, `1x1` o `16x9` (se puede repetir) genera un archivo por formato. El sonido sale a −14 LUFS; `--keep-loudness` lo deja como está. Si se piden varios y ya existe un archivo con ese nombre, el nuevo lleva un número detrás: no se borra nada.

## Formatos de cine e intercambio
En **Exportar**, además del formato y la plataforma (si no ves algún ajuste, pulsa **Más ajustes**):

- **Tipo de archivo:** H.264, H.265 (de 8 o 10 bits), ProRes (Proxy, LT, 422, HQ, 4444) y DNxHR (LB, SQ, HQ, HQX, 444) en MOV con sonido PCM de 24 bits, solo sonido (WAV o AAC), secuencia de imágenes PNG o la imagen del punto en el que estás. Solo aparecen los que funcionan en tu ordenador: el programa abre cada codificador para comprobarlo. H.265 de 10 bits necesita una tarjeta gráfica que lo admita.
- **Tamaño, fotogramas, calidad y sonido:** de 720p a 4K; 23,976, 24, 25, 29,97, 30, 50, 59,94 o 60 fotogramas por segundo; calidad normal, alta o en kb/s; y 44,1, 48 o 96 kHz. Cambian solo el archivo, no el proyecto.
- **Parte:** exporta entre dos puntos del montaje. Los subtítulos en archivo se ajustan a esa parte.
- **Preparar otro después:** deja el panel abierto para poner varios archivos en cola. Arriba se ve el avance de cada uno.

Ningún archivo se reemplaza sin que lo confirmes: si ya existe, el nuevo lleva un número detrás. Lo mismo vale para el archivo de subtítulos: si junto al vídeo ya hay uno con ese nombre, se pregunta por él aparte.

**Qué se conserva de los 10 bits:** el programa lee, mezcla y escribe con 10 bits de verdad en ProRes, DNxHR HQX y 444 y H.265 de 10 bits. Al leer, el color se reduce a 4:2:0 aunque el original tenga más. ProRes 4444 sale sin transparencia.

**HDR:** en «Color» eliges **Normal (SDR)**, **HDR (HLG)** o **HDR10 (PQ)**. Funciona con H.265 de 10 bits y con cualquier ProRes; con los demás archivos y con los ajustes de una plataforma está desactivado y el panel dice por qué. Si tu tarjeta gráfica no crea H.265 de 10 bits, usa ProRes, que no la necesita. La pantalla del editor sigue en color normal: el brillo de más solo se ve al abrir el archivo en una pantalla HDR.
- **HLG** se ve bien también en pantallas normales y es lo que graban muchos móviles. **HDR10** guarda el brillo exacto y los datos de pantalla que piden los televisores.
- El vídeo normal, los títulos, los subtítulos y los gráficos quedan en el blanco de referencia, 203 nits. El vídeo HLG, PQ y log conserva las luces por encima de ese blanco, hasta 1000 nits. El vídeo PQ que pase de ahí se limita a 1000, y el log se suaviza al acercarse.
- Las curvas, los tintes, los archivos .cube, el grano y el bitono están pensados para el color normal. En las luces por encima del blanco se aplican como en el blanco y se conserva el brillo de más. Un .cube además deja el color dentro de Rec. 709.
- HDR10 no lleva el brillo medio máximo (MaxFALL): el dato va como «desconocido», y el máximo como 1000 nits.

**Lienzo y fotogramas:** en **Más opciones…**, *Lienzo y fotogramas* cambia el proyecto a 16:9, 9:16, 1:1, 4:5, 4:3, 1.85:1, 2.39:1 o las medidas que escribas, y sus fotogramas por segundo. Se deshace en un paso y cada clip sigue en su segundo exacto. La IA también puede hacerlo.

**Otros editores:** *Llevar a otro editor* guarda los cortes, velocidades, títulos y marcadores en FCPXML 1.9 (DaVinci Resolve, Final Cut y, convertido, Premiere) o los cortes en EDL CMX3600. *Traer un montaje* abre esos dos formatos, enseña antes qué falta y lo añade al final del montaje. En los dos sentidos se dice lo que no se ha podido llevar: color, efectos, formas, diseño de los títulos, animaciones, transiciones y subtítulos se quedan fuera.

- Los vídeos se buscan por su nombre entre los del proyecto y en las carpetas que elijas. Las rutas escritas dentro del archivo no se abren nunca. Si falta uno, sus clips quedan marcados y se arreglan al importar un vídeo con ese nombre.
- Un EDL no dice sus fotogramas por segundo: se usan los del proyecto, así que ajústalos antes.
- El FCPXML se ha validado con la definición de Apple y el EDL con las columnas de CMX3600, pero no se han abierto en esos programas.

Por línea de comandos: `export <proyecto> <archivo> --as prores-hq --as wav --size 4K --fps 23.976 --quality high --sample-rate 48000 --from 1000 --to 5000 --replace`, `export <proyecto> <archivo> --as h265-10 --hdr pq` (o `hlg`), `formats list`, `formats canvas <proyecto> 1920x804 --fps 24`, `formats send <proyecto> corte.fcpxml` y `formats bring <proyecto> corte.edl --media <carpeta> --fps 25 --check`.

## Publicar
La aplicación prepara el vídeo y su texto, pero no sube nada: lo publicas tú.

- **Ajustar a una plataforma:** al pulsar **Exportar**, elige TikTok, Instagram Reels, YouTube Shorts, LinkedIn o YouTube. Se ponen solos el formato, la resolución, 30 fotogramas por segundo, la calidad y el volumen; los formatos y el volumen se pueden cambiar después. Si el vídeo pasa de un límite de la plataforma, avisa y deja exportar. Si ya existe un archivo con ese nombre, el nuevo lleva un número detrás. Las opciones de cada plataforma están en `crates/contracts/src/platforms.rs`.
- **Me gusta o No me gusta:** aparecen tras exportar y también en la pestaña **Ejemplos**; son opcionales. Un vídeo que te gusta cuenta más como ejemplo y vale doble en lo que la aplicación aprende de tus correcciones; uno que no te gusta no se usa. Pulsa otra vez para quitarlo. Exportar de nuevo conserva la valoración.
- **Texto para publicar:** está al final del panel de la IA. **Escribir texto con IA** redacta el título, la descripción y los hashtags para la plataforma y el idioma elegidos (español o inglés). Se edita a mano y se guarda uno por plataforma. **Copiar texto** añade los créditos obligatorios del material de internet.

La IA de estos textos se elige en **Ajustes de IA**. Si no eliges ninguna, se usa la de los borradores; con Claude, en su modelo ligero (Haiku). Con una IA en la nube sale lo que se dice en el montaje, sus títulos y subtítulos, la última petición con la que se generó un borrador y tu perfil. No salen los nombres de los archivos ni la valoración.

Por línea de comandos: `export <proyecto> <archivo> --platform reels`, `rate <proyecto> like` (o `dislike`, `none`), `post write <proyecto> tiktok --language en`, `post preview` con los mismos datos para ver lo que se enviaría, `post show <proyecto>` y `ai set posts claude-plan haiku`.

## Vídeos de ejemplo
Cada vídeo que exportas guarda un resumen de su estilo: duración, planos y su ritmo, subtítulos, títulos, transiciones, palabras por minuto y tempo de la música. Los borradores nuevos reciben como guía los tres más parecidos, según la petición y tu perfil. Exportar otra vez el mismo proyecto actualiza su resumen.

- **Añadir un vídeo que te guste:** pestaña **Ejemplos** de la pantalla inicial o panel de la IA. Se mide en tu equipo y no se copia. Solo se rellena lo que se puede comprobar: planos, duración y lo que se dice (si hay modelo de voz). Los subtítulos, títulos y transiciones ya grabados en la imagen no se reconocen. El tempo solo se da si la música se oye con claridad.
- **Hazlo como este:** en el panel de la IA, **Elegir un ejemplo…**. Si es un proyecto exportado, el borrador toma además su tipo de subtítulos y su transición habitual, por delante de las preferencias aprendidas. Con **Ninguno**, la IA no recibe ejemplos.
- **Ver y borrar:** todos salen en la pestaña **Ejemplos**. Un proyecto borrado de la lista vuelve si lo exportas otra vez.

Por línea de comandos: `examples list`, `examples add <vídeo>`, `examples remove <ejemplo>`, y `draft` con `--like <ejemplo>` o `--no-examples`.

## Ritmo, muletillas y silencios
**Ritmo de la música.** Al importar un archivo con sonido se miden sus golpes y su tempo en tu equipo. Los medios analizados antes se miden solos la primera vez que se usan.

- Una canción puesta en una pista de audio, sin vincular a un vídeo, enseña sus golpes como rayas amarillas. El **Imán (S)** se pega también a ellos.
- **Ajustar cortes al ritmo** (clic derecho sobre los clips elegidos) mueve cada corte que tenga un golpe a menos de 0,3 segundos hasta ese golpe. Solo mueve cortes entre clips que se tocan: no deja huecos ni cambia la duración, y no toca un corte si falta material o si quitaría o añadiría una palabra. Se deshace en un paso.
- La IA conoce el tempo de tus canciones: pone una bajo el vídeo, la baja con la voz, la acaba con él y ajusta los cortes al ritmo si se lo pides.

Límites: solo se miden los primeros 30 minutos; una canción sin percusión clara, o que cambia mucho de tempo, puede quedar sin golpes; y en canciones muy lentas o rápidas puede contar el doble o la mitad.

**Muletillas y silencios.** **Quitar muletillas y silencios** (clic derecho) busca en los clips elegidos y enseña cuántas hay antes de tocar nada. Puedes dejar solo unas u otros. Al aceptar, quita también su sonido y sus subtítulos y cierra los huecos, en un solo paso de deshacer.

- Muletillas en español: eh, em, ehm, um, uh y mmm. En inglés: uh, um, uhm, erm, ehm y mmm. En otros idiomas solo se buscan silencios.
- «Este…», «esto…», «bueno…» y «pues…» (y «well», «so» y «like») solo se quitan si quedan en el aire entre dos pausas. «¿Eh?» y «¡eh!» se respetan.
- Un silencio es largo a partir de un segundo; se deja una pausa de 0,3 segundos.

**Qué esperar:** el modelo de voz muchas veces no escribe las muletillas, y lo que no escribe no se puede encontrar. Los silencios sí se miden en el sonido y no dependen de él. Escucha el resultado antes de publicar: el final de una palabra pegada a una muletilla puede quedar recortado. Si otro clip de encima no deja cerrar el hueco, ese trozo no se quita ni se cuenta.

Por línea de comandos: `rhythm beats <proyecto>`, `rhythm cut <proyecto> [clips]` y `rhythm pauses <proyecto> [clips] [--only-fillers | --only-silences] [--apply]`. Sin clips, trabajan con todo el montaje.
## Kit de marca
Un kit guarda los colores, las letras, los logos, la entrada, el cierre y las plantillas de texto de una marca. El editor no trae ninguno: se crea en la pantalla inicial, pestaña **Marca**. La primera plantilla y el primer logo son los principales; **Hacer principal** los cambia.

- **Se aplica solo** a los proyectos nuevos y a los borradores de la IA: textos, logo en su esquina con márgenes para que no lo tapen los botones de las redes, entrada y cierre. Un proyecto nuevo se abre con el cabezal justo después de la entrada, listo para insertar tus vídeos. La duración que pides a la IA incluye la entrada y el cierre.
- **Son clips normales:** se mueven, se recortan y se borran. El logo se alarga y se acorta con el vídeo mientras lo cubra entero; si lo recortas a mano, se queda como lo dejes.
- **En cada vídeo**, en el panel de la IA (sin ningún clip elegido), **Aplicar mi marca** pone la marca del kit actual y **Quitar** la retira. Cada botón se deshace en un paso. Tus clips no se tocan, aunque usen los mismos archivos que el kit.
- **Colores, letra y plantillas** salen en el inspector de cualquier texto. La IA los conoce por su nombre: «pon los títulos en Rojo vivo», «usa la plantilla Titular», «quita la marca».
- **Letras:** archivos `.ttf` y `.otf` propios. La vista previa y la exportación usan el mismo archivo, aunque el equipo tenga instalada otra letra con el mismo nombre. Si falta, se usa la del editor y sale un aviso. Comprobar que la licencia permite usarla y compartirla es responsabilidad tuya.

**Exportar kit** lo guarda todo en un archivo `.vebrand`, e **Importar kit** lo carga en otro equipo y cambia el kit que hubiera. Límites: 20 MB por letra o logo (PNG, JPG o WebP), 500 MB y dos minutos por vídeo, 24 elementos de cada tipo y 1 GB en total. Un archivo dañado o manipulado se rechaza entero y tu kit no cambia.

Los archivos se guardan en `brand`, dentro de la carpeta de los proyectos. **No borres esa carpeta:** al cambiar o vaciar el kit, los vídeos ya hechos siguen usando sus archivos.

Por línea de comandos: `brand show`, `brand import <kit>`, `brand export <kit>`, `brand apply <proyecto>`, `brand remove <proyecto>`.

## Títulos, formas y subtítulos
**Títulos.** Un título usa el diseño de todo el vídeo hasta que eliges **Propio** en el inspector. A partir de ahí cambias solo ese: letra, color, tamaño, contorno, sombra, fondo, alineación y espacios. En el texto, Intro guarda y Mayús + Intro añade una línea. Win + punto abre los emojis de Windows, que salen en color con la letra del sistema.

**Entradas y salidas.** Fundido, deslizar en cuatro direcciones, máquina de escribir, por palabras, rebote y acercar, con su duración. Sirven para títulos, subtítulos y formas. En los subtítulos cambian todos los de la pista.

**Listos para usar.** Con el clic derecho en la línea de tiempo añades un rótulo con nombre y cargo, créditos que suben, una cuenta atrás, un contador, una barra de progreso o una forma (rectángulo, elipse, línea y flecha). Son clips normales: se mueven, se cortan y se editan como los demás. Una forma queda por encima o por debajo del vídeo según su pista, y admite máscara, fotogramas clave, efectos, modos de fusión, transiciones y movimientos listos.

**Pegatinas.** Con el clic derecho en la línea de tiempo, **Añadir pegatina aquí…** pide una imagen (mejor PNG o WebP sin fondo) y la pone encima del vídeo, pequeña y arriba a la derecha, durante 5 segundos. Las imágenes ya importadas tienen el botón **Pegatina** en Medios, que la pone en el cursor. Después se mueve y se cambia como un clip: los movimientos preparados la hacen entrar o salir, **Contorno** dibuja una línea que sigue su forma y **Sombra** la separa del fondo. Con más de 200 megapíxeles, una imagen se rechaza sin abrirla. Por comandos: `title sticker <proyecto> <imagen> --at <ms> --length <ms>`. La IA puede usar las imágenes del proyecto, no buscarlas en tu equipo.

**Subtítulos.** La pestaña **Subtítulos**, junto a Medios, los enseña en una lista para corregir textos y tiempos, dividir, unir y saltar a cada uno.
- **Importar** trae un archivo SRT o VTT (hasta 5 MB y 5000 subtítulos) y sustituye los que haya. Avisa de los que no se pueden usar.
- **Limitar las letras por línea** reparte en varios los subtítulos demasiado largos.
- Al exportar, los subtítulos van en el vídeo, en un archivo aparte con el mismo nombre o en los dos sitios.

En la línea de comandos: `video-editor title --help` y `video-editor export <proyecto> video.mp4 --subtitles srt`.

Límites: los créditos caben hasta unos 8000 píxeles de alto (unas 140 líneas); para más, usa dos clips seguidos.

## Voz en off
El editor no genera voces: la IA escribe el guion y un prompt para tu IA de voz, y tú adjuntas el audio, grabado por ti o hecho fuera. Está en la sección **Voz en off** del panel de la IA o en las órdenes `script <proyecto> "<petición>" --min 20 --max 40` y `voice <proyecto> <audio> --at <ms>`. Detalles en [docs/voces.md](docs/voces.md).

## Color
El inspector tiene ruedas por zonas, curva, archivos LUT `.cube` 3D, máscaras y medidores de luz y color. Una capa de ajuste (clic derecho en la línea de tiempo) aplica todo eso a lo que tiene debajo. Los LUT se leen desde donde estén: si el archivo se mueve, el clip se ve sin él.

**Aclarar o tapar una cara:** pon una capa de ajuste encima del vídeo y pulsa **Seguir la cara con la máscara** en su inspector. Crea una elipse alrededor de la cara y la mueve con ella; aguanta pérdidas cortas. Después sube **Exposición** para aclararla o **Pixelado** para taparla. La posición y el tamaño son fotogramas clave: se corrigen con los controles de la máscara. **Dejar de seguir** la deja fija donde está. En un clip de vídeo la máscara recorta la imagen.

Si la persona sale del plano, la máscara se queda en el último sitio. La máscara de un clip se adapta a los cambios de velocidad y las capas de ajuste, a los de formato. Si cambias el encuadre, la velocidad o la posición del vídeo de debajo de una capa, vuelve a pulsar el botón. Buscar la cara tarda algo menos que la duración del vídeo; en clips de más de 80 segundos mira menos fotogramas por segundo, así que para tapar una cara conviene cortarlos. Revisa el vídeo entero antes de publicar una cara tapada.

### Color de cine
Con un vídeo, un clip anidado o una capa de ajuste elegido, el bloque **Color de cine** del inspector añade correcciones encadenadas. Se aplican antes que la corrección básica y los efectos.

- **Pasos de color:** hasta 8 por clip, en orden. Cada uno tiene exposición, contraste, color, ruedas, curvas, fuerza y, si quieres, una zona o un tono al que se limita. ▲ y ▼ cambian el orden, el nombre lo apaga sin borrarlo y ✕ lo quita.
- **Curvas:** de luz, rojo, verde y azul, y otras cuatro que cambian unos colores y no otros: tono, saturación o luz según el tono, y saturación según la saturación. Hasta 16 puntos en cada una.
- **Solo un tono:** **+ Solo la piel** y **+ Solo el cielo** crean el paso ya preparado. Con **Cuentagotas** eliges el color en el visor. **Ver la selección** enseña en gris qué se va a cambiar y **Cambiar todo lo demás** lo invierte.
- **Equilibrar color y luz** e **Igualar color con…** otro clip o una imagen guardada: miden la imagen y crean un paso con valores que puedes corregir. Son un punto de partida; con luces de colores fuertes conviene revisarlos.
- **Estilos de color:** seis preparados y los que guardes con un nombre, con la fuerza que elijas. Con varios clips elegidos se ponen en todos a la vez. Un estilo sustituye al anterior y respeta tus pasos. Quedan disponibles en todos los proyectos.
- **Comparar:** divide el visor entre antes y después, o entre la imagen actual y una guardada. La línea se arrastra. Se guardan hasta 30 imágenes por proyecto. No afecta a la exportación.
- **Medidores:** forma de onda, rojo, verde y azul por separado, vectorscopio con la línea de la piel e histograma. Solo se calculan mientras están a la vista.

**Vídeos grabados en log:** si la imagen se ve gris y apagada, elige la cámara en **Grabación de cámara (log)**. Se convierte a Rec.709 con las fórmulas publicadas por cada fabricante:

| Opción | Gama de color que supone | Documento |
|---|---|---|
| Sony S-Log3 | S-Gamut3.Cine | *Technical Summary for S-Gamut3.Cine/S-Log3 and S-Gamut3/S-Log3* |
| Canon Log 3 | Cinema Gamut | *EOS C300 Mark II White Paper* y constantes de Canon Log 3 v1.2 (2020) |
| Panasonic V-Log | V-Gamut | *VARICAM V-Log/V-Gamut* |
| DJI D-Log | D-Gamut | *White Paper on D-Log and D-Gamut* |

El editor no adivina la cámara. Un vídeo grabado con otra gama, como S-Gamut3, o en D-Log M sale con los colores algo desviados. Los vídeos Rec.709, HLG y PQ y las imágenes sRGB se reconocen solos. La exportación es Rec.709, salvo que elijas HDR (consulta «Tipo de archivo»).

La IA puede usar todo menos **Comparar** y seguir una cara con un paso: por ejemplo, «iguala el color de todos los planos al primero y ponles un aire cálido». Por comandos, `color looks` lista los estilos y `color --help`, las órdenes.

## Efectos, transiciones y movimiento
Con un clip de vídeo, un título, un clip anidado o una capa de ajuste elegido, el panel de la derecha tiene:

- **Efectos:** **Añadir un efecto** ofrece fondo desenfocado (el vídeo horizontal entero en un formato vertical), desenfoques, enfocar, resplandor, viñeta, grano, aberración cromática, fallo digital, espejo, mosaico, recortar, esquinas redondeadas, borde, sombra, temblor, fuga de luz, destello, dos tintas y contorno. Se aplican de arriba abajo: ▲ y ▼ cambian el orden, el nombre los apaga sin borrarlos y ✕ los quita. En una capa de ajuste actúan sobre todo lo que hay debajo. Máximo, 12 por clip.
- **Fotogramas clave:** el rombo ◇ de cada valor lo anima, igual que en la imagen y la máscara. Los colores no se animan.
- **Curvas:** **Lineal**, **Suave**, **Acelera**, **Frena**, **Fija** y **A medida**, con dos puntos que se arrastran o se mueven con las flechas.
- **Efectos guardados:** guarda con un nombre los efectos de un clip para ponerlos en otros, también de otros proyectos. Sustituyen a los que tenga.
- **Movimientos preparados:** acercamiento y alejamiento lentos, acercamiento de golpe y sacudida desde el cursor, y entrar o salir por cualquier lado. Crean fotogramas clave que se cambian después a mano.
- **Modo de fusión:** cómo se mezcla el clip con lo de debajo. No está en las capas de ajuste.
- **Transición de entrada:** 22 estilos, con duración y curva. Entre una capa de ajuste y otro clip siempre es una disolvencia.

El panel enseña solo las opciones elegidas para el proyecto y las que el clip ya usa; el resto se añade desde **Más opciones…**. La IA dispone siempre de todo: por ejemplo, «pon el fondo desenfocado y un destello en cada cambio de plano». Por comandos, `effects kinds` lista los nombres y `effects --help`, las órdenes.

El blanco y negro se consigue con **Saturación** a 0.

### Estabilizar un vídeo movido
Con un clip de vídeo elegido, **Quitar el temblor** mide cómo se mueve la cámara y mueve la imagen al revés. Es un trabajo de fondo con progreso que se puede cancelar; un minuto en 1080p tarda menos de 10 segundos en el ordenador de pruebas. **Fuerza** cambia el resultado al soltar el control, sin medir otra vez, y **Dejar como estaba** lo quita. La IA lo hace si se lo pides («estabiliza el plano de la calle») y por comandos está `effects steady`.

- **Acerca la imagen lo justo** para que no se vean los bordes, como mucho al 130 %. Si el plano se mueve más, el panel lo avisa y conserva parte del temblor; con menos fuerza se acerca menos.
- Respeta tu posición, tamaño y giro, los paneos hechos a propósito y los cortes de dentro del vídeo.
- Sigue bien al cortar, recortar, cambiar la velocidad, reproducir al revés, congelar o anidar el clip. Si lo alargas más de un segundo por fuera de lo medido, el panel lo dice y aparece **Medir otra vez**.
- **Con una cara:** estabiliza primero y sigue la cara después. Si cambias la fuerza, vuelve a pulsar **Seguir la cara**, salvo en la máscara del propio clip, que se adapta sola.
- No arregla las ondulaciones que deja el sensor de algunos móviles, ni las distintas profundidades al andar entre objetos cercanos. Tampoco sirve para fotos ni clips anidados: abre el anidado y estabiliza los de dentro.
- Un proyecto guarda la medida de una hora de vídeo a 60 fotogramas por segundo, o dos a 30.

## Sonido
Con un clip de audio elegido, el panel de la derecha tiene, además del volumen, los fundidos y la limpieza de voz:

- **Ecualizador:** ajustes **Plano**, **Voz clara**, **Teléfono**, **Cálido** y **Brillante**, corte de graves y de agudos y, en **Bandas**, tres bandas con centro, ganancia y estrechez.
- **Compresor:** iguala el volumen de una voz irregular. **Puerta de ruido:** calla el clip mientras nadie habla. **Reducir las eses:** suaviza las que silban.
- **Reverberación:** suena como en una sala. El eco sigue después del corte hasta apagarse, pero no alarga el vídeo ni sale de un clip anidado.
- **Izq. – Der.:** baja el lado contrario. En un sonido que solo está en un lado, llevarlo al otro lo silencia.
- **Efectos de cada pista:** los mismos, para todo lo que suena en una pista. También con clic derecho en el nombre de la pista, **Efectos de sonido de la pista…**

Los efectos de un clip se aplican en este orden: limpieza de voz, velocidad, puerta, ecualizador, eses, compresor, reverberación y lado; después, volumen, fundidos y bajada con la voz. Los de la pista actúan sobre la suma de sus clips, y el volumen de la pista va al final.

**Medidores.** Mientras se reproduce, cada pista de audio enseña su volumen bajo el nombre, un lado encima del otro: amarillo desde −9 dB y rojo desde 0. Junto al zoom está el total, con el aviso **SATURA** si pasa de 0 dB; el aviso se queda hasta que vuelves a reproducir. La exportación suaviza esos picos, pero suenan peor: baja alguna pista. Los medidores se quitan de la vista desde **Más opciones…**

Ten en cuenta:

- La música que baja al hablar atiende a las voces con los efectos de su clip, no con los de su pista.
- Un clip anidado con efectos propios, o con efectos en alguna pista de dentro, se mezcla por separado: la música de dentro solo atiende a las voces de dentro.
- Al desanidar se pierden los efectos del conjunto. Si una pista de dentro y la de fuera tienen efectos, quedan los de dentro.

La IA los usa todos, por ejemplo «que la voz de la llamada suene a teléfono y comprime la entrevista». Por comandos: `sound kinds` lista efectos y valores, y `sound on|off|set|preset <proyecto> <clip o pista>…` los cambia.

## Multicámara
Para una escena grabada a la vez con varias cámaras o móviles y, si se quiere, una grabadora de sonido:

1. En **Medios**, pulsar **Multicámara** en cada grabación, en el orden en que se numerarán las cámaras, y después **Crear multicámara**. Se sincronizan por el sonido. Si alguna no coincide con las demás, no se crea nada y se indica cuál.
2. Cada cámara queda en su pista, al final del montaje. Suena la grabadora o, si no hay, la primera cámara; los demás sonidos quedan en pistas silenciadas.
3. Las teclas 1 a 9, o los botones bajo el visor, eligen qué cámara se ve desde el cabezal hasta el siguiente cambio. También durante la reproducción.
4. Ctrl y arrastrar el borde de un clip mueve ese cambio en todas las pistas a la vez. Son clips normales: se cortan, se borran y se deshacen como los demás.

Las grabaciones tienen que compartir al menos tres segundos de sonido. Por línea de comandos: `multicam <proyecto> <grabación> <grabación>…`.

## Anidar clips
Varios clips se pueden convertir en uno solo para moverlos, recortarlos, acelerarlos o darles color, máscara, transición y volumen a la vez:

1. Elegir los clips y, con el clic derecho, pulsar **Anidar**. Entran también el sonido y los clips vinculados. Queda un clip azul «Anidado» en la pista de vídeo y, si había sonido, otro vinculado en la de audio.
2. Doble clic, o **Abrir lo anidado** en el clic derecho, muestra lo de dentro. Se edita igual que el montaje, y **← Volver** regresa. Los cambios se ven fuera al momento. **Exportar** saca siempre el vídeo entero.
3. **Desanidar** devuelve los clips a sus pistas, o a pistas nuevas si ya no caben. Todo se deshace en un paso.

Mientras el clip anidado no tenga cambios propios, se ve y suena igual que sus clips sueltos. Ten en cuenta:

- **Copias:** al dividirlo, copiarlo o duplicarlo, todas las partes comparten lo de dentro: un cambio dentro se ve en todas. Solo se pega en el mismo proyecto.
- **Niveles:** un anidado puede contener otros, hasta cuatro niveles, y nunca a sí mismo. En total, 10.000 clips dentro de anidados, y se dibujan a la vez como mucho 32 anidados con cambios propios.
- **Duración:** no se puede estirar más allá de lo que contiene. Si dentro quitas material, ese trozo queda en negro y en silencio; si lo añades al final, alarga el clip de fuera para verlo.
- **Sonido añadido después:** si al anidar no había sonido, el que añadas dentro no se oye fuera. Desanida y vuelve a anidar.
- **Desanidar pierde los cambios del conjunto:** color, máscara, tamaño, volumen, transición y velocidad del clip anidado no se reparten entre los clips. El recorte y el momento en que empieza sí se respetan. Antes de hacerlo, el editor dice qué ajustes se pierden y pide confirmación.
- **Transiciones con el exterior:** una transición entre un clip de dentro y uno de fuera solo se conserva si el anidado se queda en la misma pista.
- **Capas de ajuste y subtítulos de dentro:** al cambiar el color, la máscara, el tamaño o la opacidad del conjunto, dejan de actuar sobre las pistas de fuera: la capa de ajuste solo afecta a lo de dentro y los subtítulos quedan a la altura del clip.
- **Música que baja con la voz:** con otra velocidad, o si es el propio conjunto el que baja, la música de dentro solo atiende a las voces de dentro.
- **Ampliar:** un conjunto ampliado se ve menos nítido que ampliar cada clip.
- **Otras pistas:** si había un clip sin elegir entre las pistas elegidas, puede quedar por encima o por debajo del conjunto.
- **Seguir la cara** y **Crear subtítulos** trabajan con los clips abiertos: para usarlos dentro, abre el clip anidado. La máscara de una capa de ajuste puesta encima de un anidado no se adapta al cambio de formato.

El cambio de formato reencuadra también lo de dentro. La IA puede anidar, abrir y desanidar cuando se lo pides; con un clip anidado abierto, **Pedir un cambio** actúa dentro, y **Generar borrador** rehace siempre el montaje entero. Por línea de comandos: `nest <proyecto> <clip> <clip>…`, `unnest <proyecto> <clip>` (con `--drop-changes` si el clip tiene ajustes propios) y `--inside <anidado>` para cambiar lo de dentro; `show` enseña los identificadores.

## Edición profesional
Cada cambio de esta sección es un solo paso de deshacer y funciona dentro de los clips anidados. La IA dispone de todos los que cambian el montaje. Las opciones están en el clic derecho, en el inspector y en la barra si se dejan a la vista, y siempre en **Más opciones…** y en los atajos.

**Huecos y marcas**
- **Cerrar huecos:** clic derecho en una pista vacía, de esa pista o de todo el montaje. Si al cerrar uno se chocaría con otro clip, ese hueco se queda.
- **Marcas:** `I` y `O` señalan un tramo del montaje. Al exportar, ese tramo queda elegido si la opción está a la vista; **Todo el montaje** vuelve al vídeo entero. `;` lo **levanta** (deja el hueco) y `'` lo **extrae** (cierra el hueco). Las pistas bloqueadas no cambian.
- **Tres puntos:** pon marcas en el origen y en el montaje, y pulsa `,` o `.`. Con tres se calcula la cuarta; con las cuatro, manda el tramo del montaje.
- **Sustituir un clip:** abre el medio en **Origen** y elige **Sustituir por lo abierto en Origen**. Conserva sitio, duración y ajustes, y rehace los subtítulos si es la pista principal.
- **Buscar en el origen:** `F` abre el medio en el mismo fotograma. Desde el origen, `F` te lleva a donde se usa en el montaje.
- **Cortar por escenas:** corta el clip en cada cambio de plano que encontró el análisis.

**Velocidad**
- **Congelar:** `Mayús+F` mantiene la imagen del cursor 2 segundos; estira el clip para cambiarlo. El sonido del clip se calla y continúa después.
- **Al revés:** imagen y sonido.
- **Velocidad variable:** añade puntos en el cursor y mueve su porcentaje. El sonido, los subtítulos, las máscaras y los fotogramas clave siguen a la imagen.
- **Que dure:** escribe los segundos y se ajusta la velocidad, entre 10 % y 1000 %.
- **Conservar el tono de voz:** la voz no suena aguda ni grave. Está pensado para voz: con música o fuera de 50 %-200 % se nota.
- Si el vídeo y su audio no empiezan y acaban a la vez, sepáralos antes de usar velocidad variable o al revés.

**Ajustes, grupos y nombres**
- **Pegar ajustes** (`Ctrl+Alt+V`) y **Quitar ajustes**: eliges cuáles (imagen, color, máscara, sonido, velocidad, transición, efectos con su modo de fusión, diseño del texto y estabilización) y en qué clips.
- **Agrupar** (`Ctrl+G`): los clips se eligen y se mueven juntos.
- **Nombre y color** del clip en el inspector. Los **marcadores** tienen nombre, color y nota, y una lista para saltar a ellos.

**Cambios de la IA solo en una parte**
- Clic derecho en los clips elegidos y **Pedir un cambio a la IA solo aquí…**, o pon marcas y elige **Cambiar solo entre las marcas**.
- Lo que está fuera no cambia: lo que viene después puede desplazarse, nada más. Los subtítulos, títulos y formas que caen encima de un clip elegido cuentan como suyos. La marca y el final de la música tampoco cambian.
- Con marcas, los clips que cruzan una marca se cortan en ella.

**Versiones y copias**
- **Versiones** guarda el montaje con un nombre. Al abrir una se puede deshacer, así que no pierdes lo que tenías.
- **Duplicar**, en la lista de proyectos, copia un proyecto entero. Lleva el montaje, los medios, las opciones elegidas, las imágenes fijas y las versiones, pero no el historial de deshacer.

Un clip anidado con velocidad variable o al revés no se puede desanidar hasta que vuelva a su velocidad normal.

Por línea de comandos: `montage <proyecto> …` (`montage --help` muestra la lista).

## Vídeos grandes
Los vídeos de más de 1920 píxeles de lado se ven a través de una copia ligera, guardada en `light-copies`, dentro de la carpeta de los proyectos. La exportación usa siempre el original. Esa carpeta se puede borrar: la aplicación la rehace.

## Espacio y diagnóstico
En **Ajustes → Espacio y diagnóstico** se ve lo que ocupa cada cosa, las últimas llamadas a la IA y el botón para exportar un diagnóstico.

- **Copias ligeras**: como mucho 20 GB; se cambia en **Ajustes → General**. Al pasar del límite se borran las que llevan más tiempo sin abrirse, nunca las del vídeo abierto. **Vaciar copias ligeras** las borra todas menos esas. Solo se borran archivos que la aplicación reconoce como suyos, sin seguir enlaces, y solo si no hay otra ventana ni otra orden en marcha.
- **Material de internet**: son originales y no se borra solo. **Ver los que no se usan** enseña los nombres de los que no están en ningún proyecto antes de preguntar si se borran.
- **Archivos a medias**: los que deje un cierre inesperado en `light-copies`, `web-media` y `models` se borran al abrir, pasados diez minutos. Un `.partial` junto a un vídeo exportado se borra a mano.
- **Registro**: está en `logs`, dentro de la carpeta de los proyectos: `editor.log` para la aplicación y `commands.log` para las órdenes, con cinco archivos de 1 MB cada uno. Puede llevar rutas de archivos; nunca claves, transcripciones, peticiones ni respuestas de la IA.
- **Llamadas a la IA**: de las últimas 200 se guarda la tarea, la conexión, el modelo, los tokens si se conocen, la duración y el resultado. Nunca el texto.
- **Diagnóstico**: versión, sistema, tarjeta gráfica, FFmpeg, ajustes, espacio, llamadas a la IA y avisos recientes, sin rutas ni nombres. Se enseña entero antes de guardarlo y no se envía a ningún sitio.

Sin una tarjeta gráfica que sirva, la aplicación lo dice en la pantalla de inicio y dibuja con el procesador, más despacio. Si la tarjeta deja de responder con la aplicación abierta, esta se cierra y se vuelve a abrir sola: los cambios ya están guardados, pero una exportación en marcha se pierde.

Por línea de comandos: `space show`, `space empty`, `space unused [--delete]`, `ai log`, `diagnostics [archivo]`.

## Material de internet
En el panel de medios, **Buscar en internet** encuentra imágenes, vídeos y audios libres y los añade al proyecto. Hay dos fuentes, ninguna pide cuenta:

| Fuente | Tiene | Límite |
|---|---|---|
| Wikimedia Commons | imagen, vídeo y audio | si está saturada, la aplicación lo intenta cuatro veces y avisa |
| Openverse | imagen y audio (Flickr, Freesound…) | unas 10 búsquedas al día por conexión |

Solo salen licencias que permiten vender y modificar: dominio público, CC0, CC BY y CC BY-SA. Las que prohíben el uso comercial o los cambios no aparecen. Cada resultado dice en palabras sencillas a qué obliga. Con CC BY-SA, el vídeo que la use se tiene que publicar con esa misma licencia. La licencia no cubre a las personas ni las marcas que se vean.

El título, el autor, la licencia y la página de origen se guardan con el archivo. **Copiar créditos** prepara el texto con lo que usa la línea de tiempo; al exportar, la aplicación avisa si es obligatorio ponerlo. Los archivos se guardan en `web-media`, dentro de la carpeta de los proyectos: no la borres, son los originales.

Por línea de comandos: `web-search video olas`, `web-add <proyecto> 2 video olas`, `credits <proyecto>`. Con `--source openverse` se cambia de fuente.

## Red
Con la IA local no sale nada del equipo. Con una IA en la nube salen solo textos y números: la petición, el perfil, los nombres de los archivos del proyecto, lo que se dice en ellos, el montaje actual, los nombres y colores del kit de marca y, de cada vídeo de ejemplo usado, sus medidas, la petición con la que se hizo y sus frases de inicio y final. Nunca imágenes, vídeos ni sonido. La aplicación enseña el texto exacto antes del primer envío; `preview` lo enseña siempre.

Al abrir, la aplicación pregunta a GitHub si hay una versión nueva; se desactiva en **Ajustes**. Al pulsar **Buscar** en «Buscar en internet», el texto escrito se envía a la fuente elegida (`commons.wikimedia.org` o `api.openverse.org`) y se piden las miniaturas a `*.wikimedia.org` o `api.openverse.org`. Al pulsar **Añadir**, el archivo se descarga de la web que lo guarda, por ejemplo Flickr o Freesound. Si no se busca, no se contacta con ninguna.
