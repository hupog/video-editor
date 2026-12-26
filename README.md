# Editor de vídeo

Editor de escritorio en Rust para vídeos verticales cortos. La IA prepara un borrador y después se edita a mano en un timeline profesional.

## Abrir la aplicación
`tools/package.sh` crea la carpeta con `video-editor-desktop.exe`. La primera vez, la aplicación pregunta la carpeta de los proyectos, el modelo de voz y la dirección de Ollama; después se cambian en la pestaña **Ajustes**. La IA de cada tarea se elige en **Ajustes de IA**.

## Desarrollo
La aplicación es nativa de Windows y no necesita WSL. WSL solo es el entorno de desarrollo actual: el código se edita ahí y se compila en Windows. Las carpetas de cada equipo se detectan solas; hace falta el SDK de Vulkan 1.4.328.1, porque Whisper no enlaza con versiones más nuevas. Lo que no se encuentre se indica en `tools/local.env` (plantilla: `tools/local.env.example`), que no se guarda en git. No se admiten rutas de un equipo concreto en el repositorio: `cargo xtask arch` falla si encuentra alguna.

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
| `VIDEO_EDITOR_LOG` | Nivel de registro; el escritorio lo guarda en `editor.log`, en la carpeta de los proyectos | `error` (órdenes), `warn` (escritorio) |

### Elegir la IA

En la app, pestaña **Ajustes de IA** o botón **Cambiar IA** del editor. Por línea de comandos: `ai show`, `ai set drafts claude-plan sonnet`, `ai test claude-plan sonnet`.

| Conexión | Necesita |
|---|---|
| `local` | Ollama con un modelo que use herramientas; el medido es `gemma4:12b` |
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
| I, O | entrada y salida en el visor de origen |
| , . | insertar o sobrescribir en el cabezal el tramo del visor de origen |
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

## Exportar
Desde la aplicación o con `export`: `--format 9x16`, `1x1` o `16x9` (se puede repetir) genera un archivo por formato. El sonido sale a −14 LUFS; `--keep-loudness` lo deja como está. Si se piden varios y ya existe un archivo con ese nombre, el nuevo lleva un número detrás: no se borra nada.

## Vídeos de ejemplo
Cada vídeo que exportas guarda un resumen de su estilo: duración, planos y su ritmo, subtítulos, títulos, transiciones y palabras por minuto. Los borradores nuevos reciben como guía los tres más parecidos, según la petición y tu perfil. Exportar otra vez el mismo proyecto actualiza su resumen.

- **Añadir un vídeo que te guste:** pestaña **Ejemplos** de la pantalla inicial o panel de la IA. Se mide en tu equipo y no se copia. Solo se rellena lo que se puede comprobar: planos, duración y lo que se dice (si hay modelo de voz). Los subtítulos, títulos y transiciones ya grabados en la imagen no se reconocen, y el tempo de la música no se mide.
- **Hazlo como este:** en el panel de la IA, **Elegir un ejemplo…**. Si es un proyecto exportado, el borrador toma además su tipo de subtítulos y su transición habitual, por delante de las preferencias aprendidas. Con **Ninguno**, la IA no recibe ejemplos.
- **Ver y borrar:** todos salen en la pestaña **Ejemplos**. Un proyecto borrado de la lista vuelve si lo exportas otra vez.

Por línea de comandos: `examples list`, `examples add <vídeo>`, `examples remove <ejemplo>`, y `draft` con `--like <ejemplo>` o `--no-examples`.

## Voz en off
El editor no genera voces: la IA escribe el guion y un prompt para tu IA de voz, y tú adjuntas el audio, grabado por ti o hecho fuera. Está en la sección **Voz en off** del panel de la IA o en las órdenes `script <proyecto> "<petición>" --min 20 --max 40` y `voice <proyecto> <audio> --at <ms>`. Detalles en [docs/voces.md](docs/voces.md).

## Color
El inspector tiene ruedas por zonas, curva, archivos LUT `.cube` 3D, máscaras y medidores de luz y color. Una capa de ajuste (clic derecho en la línea de tiempo) aplica todo eso a lo que tiene debajo. Los LUT se leen desde donde estén: si el archivo se mueve, el clip se ve sin él.

**Aclarar o tapar una cara:** pon una capa de ajuste encima del vídeo y pulsa **Seguir la cara con la máscara** en su inspector. Crea una elipse alrededor de la cara y la mueve con ella; aguanta pérdidas cortas. Después sube **Exposición** para aclararla o **Pixelado** para taparla. La posición y el tamaño son fotogramas clave: se corrigen con los controles de la máscara. **Dejar de seguir** la deja fija donde está. En un clip de vídeo la máscara recorta la imagen.

Si la persona sale del plano, la máscara se queda en el último sitio. La máscara de un clip se adapta a los cambios de velocidad y las capas de ajuste, a los de formato. Si cambias el encuadre, la velocidad o la posición del vídeo de debajo de una capa, vuelve a pulsar el botón. Buscar la cara tarda algo menos que la duración del vídeo; en clips de más de 80 segundos mira menos fotogramas por segundo, así que para tapar una cara conviene cortarlos. Revisa el vídeo entero antes de publicar una cara tapada.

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
- **Desanidar pierde los cambios del conjunto:** color, máscara, tamaño, volumen, transición y velocidad del clip anidado no se reparten entre los clips. El recorte y la posición sí se respetan.
- **Transiciones con el exterior:** una transición entre un clip de dentro y uno de fuera solo se conserva si el anidado se queda en la misma pista.
- **Capas de ajuste y subtítulos de dentro:** al cambiar el color, la máscara, el tamaño o la opacidad del conjunto, dejan de actuar sobre las pistas de fuera: la capa de ajuste solo afecta a lo de dentro y los subtítulos quedan a la altura del clip.
- **Música que baja con la voz:** con otra velocidad, o si es el propio conjunto el que baja, la música de dentro solo atiende a las voces de dentro.
- **Ampliar:** un conjunto ampliado se ve menos nítido que ampliar cada clip.
- **Otras pistas:** si había un clip sin elegir entre las pistas elegidas, puede quedar por encima o por debajo del conjunto.
- **Seguir la cara** y **Crear subtítulos** trabajan con los clips abiertos: para usarlos dentro, abre el clip anidado. La máscara de una capa de ajuste puesta encima de un anidado no se adapta al cambio de formato.

El cambio de formato reencuadra también lo de dentro. La IA puede anidar, abrir y desanidar cuando se lo pides; con un clip anidado abierto, **Pedir un cambio** actúa dentro, y **Generar borrador** rehace siempre el montaje entero. Por línea de comandos: `nest <proyecto> <clip> <clip>…`, `unnest <proyecto> <clip>` y `--inside <anidado>` para cambiar lo de dentro; `show` enseña los identificadores.

## Edición profesional
Todo lo de esta sección es un solo paso de deshacer, lo puede hacer también la IA y funciona dentro de los clips anidados. Las opciones están en el clic derecho, en el inspector y en los atajos, que se pueden cambiar.

**Huecos y marcas**
- **Cerrar huecos:** clic derecho en una pista vacía, de esa pista o de todo el montaje. Si al cerrar uno se chocaría con otro clip, ese hueco se queda.
- **Marcas:** `I` y `O` señalan un tramo del montaje. `;` lo **levanta** (deja el hueco) y `'` lo **extrae** (cierra el hueco). Las pistas bloqueadas no cambian.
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
- **Pegar ajustes** (`Ctrl+Alt+V`) y **Quitar ajustes**: eliges cuáles (imagen, color, máscara, sonido, velocidad, transición) y en qué clips.
- **Agrupar** (`Ctrl+G`): los clips se eligen y se mueven juntos.
- **Nombre y color** del clip en el inspector. Los **marcadores** tienen nombre, color y nota, y una lista para saltar a ellos.

**Cambios de la IA solo en una parte**
- Clic derecho en los clips elegidos y **Pedir un cambio a la IA solo aquí…**, o pon marcas y elige **Cambiar solo entre las marcas**.
- Lo que está fuera no cambia: lo que viene después puede desplazarse, nada más. Los subtítulos y títulos que caen encima de un clip elegido cuentan como suyos.
- Con marcas, los clips que cruzan una marca se cortan en ella.

**Versiones y copias**
- **Versiones** guarda el montaje con un nombre. Al abrir una se puede deshacer, así que no pierdes lo que tenías.
- **Duplicar**, en la lista de proyectos, copia un proyecto entero. Lleva el montaje y los medios, pero no las versiones ni el historial de deshacer.

Un clip anidado con velocidad variable o al revés no se puede desanidar hasta que vuelva a su velocidad normal.

Por línea de comandos: `montage <proyecto> …` (`montage --help` muestra la lista).

## Vídeos grandes
Los vídeos de más de 1920 píxeles de lado se ven a través de una copia ligera, guardada en `light-copies`, dentro de la carpeta de los proyectos. La exportación usa siempre el original. Esa carpeta se puede borrar: la aplicación la rehace.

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
Con la IA local no sale nada del equipo. Con una IA en la nube salen solo textos y números: la petición, el perfil, los nombres de los archivos del proyecto, lo que se dice en ellos, el montaje actual y, de cada vídeo de ejemplo usado, sus medidas, la petición con la que se hizo y sus frases de inicio y final. Nunca imágenes, vídeos ni sonido. La aplicación enseña el texto exacto antes del primer envío; `preview` lo enseña siempre.

Al abrir, la aplicación pregunta a GitHub si hay una versión nueva; se desactiva en **Ajustes**. Al pulsar **Buscar** en «Buscar en internet», el texto escrito se envía a la fuente elegida (`commons.wikimedia.org` o `api.openverse.org`) y se piden las miniaturas a `*.wikimedia.org` o `api.openverse.org`. Al pulsar **Añadir**, el archivo se descarga de la web que lo guarda, por ejemplo Flickr o Freesound. Si no se busca, no se contacta con ninguna.
