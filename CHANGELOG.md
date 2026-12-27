# Cambios

Cada versión se publica desde `master`. Aquí se cuenta lo que nota quien usa el editor.

## 0.1.0

### Nuevo
- **Pantalla a medida:** el clic derecho, el inspector y la barra enseñan solo las opciones del proyecto. **Más opciones…** da acceso a todas. La IA preselecciona según la petición y puede usar cualquiera.
- **Ritmo de la música:** los golpes se ven en la línea de tiempo y los cortes se ajustan a ellos.
- **Muletillas y silencios:** se cuentan antes de quitarlos, en un solo paso.
- **Kit de marca:** colores, tipografías, logos, intro, cierre y plantillas en un archivo que se lleva a otro equipo.
- **Publicar:** ajustes para TikTok, Reels, Shorts, LinkedIn y YouTube, texto con hashtags y valoración del resultado.
- **Espacio y diagnóstico:** límite para las copias ligeras, registros que se conservan y un informe sin datos personales.
- **Formatos de cine:** exportar en H.265, ProRes, DNxHR, solo sonido o imágenes, hasta 4K y de 23,976 a 60 fps. También solo una parte, y varios archivos en cola.
- **Lienzo y fotogramas del proyecto:** cualquier medida, como 2.39:1, sin perder la sincronía.
- **Otros editores:** llevar y traer montajes en FCPXML y EDL, con aviso de lo que no se ha podido pasar.
- **Secuencias anidadas, multicámara, voz en off con archivo adjunto y material de internet** con su licencia.
- **Máscaras que siguen una cara**, para aclararla o taparla.
- **Aprender de ejemplos:** los vídeos exportados y los que se añadan guían los borradores.
- **Color de cine:** varios pasos de color por clip con curvas, cuentagotas para cambiar solo un tono, equilibrio automático, igualar el color entre clips y comparación dividida en el visor.
- **Estilos de color:** seis preparados y los que guardes, para poner en varios clips a la vez.
- **Vídeos en S-Log3, Canon Log 3, V-Log y D-Log**, y medidores nuevos: rojo, verde y azul, vectorscopio e histograma.
- **Uso completo con teclado.**
- **Efectos de sonido por clip y por pista:** ecualizador con ajustes como voz clara o teléfono, compresor, puerta de ruido, reducción de eses, reverberación e izquierda y derecha.
- **Medidores de volumen** por pista y del total, con aviso cuando se satura.
- **Edición profesional:** velocidad variable con puntos, reproducir al revés, congelar una imagen, ajustar a una duración y conservar el tono de voz.
- **Pegar o quitar ajustes** por grupos, cerrar todos los huecos, levantar y extraer entre marcas, edición en tres puntos, sustituir un clip y cortar por escenas.
- **Grupos, nombres y colores** de clip, y marcadores con color, nota y lista.
- **Versiones del montaje** con nombre y duplicado de proyectos, con sus opciones elegidas, imágenes fijas y versiones.
- **Cambios de la IA solo en una parte:** en los clips elegidos o entre dos marcas, sin tocar el resto.
- **Títulos con diseño propio:** contorno, sombra, fondo, alineación y espacios, con entradas y salidas animadas. También en los subtítulos.
- **Gráficos listos:** rótulo con nombre y cargo, créditos, contador, cuenta atrás y barra de progreso.
- **Formas:** rectángulo, elipse, línea y flecha, con efectos, modos de fusión, transiciones y movimientos.
- **Pegatinas:** una imagen sin fondo encima del vídeo en un solo paso, con movimientos, contorno que sigue su forma y sombra. También para la IA.
- **Efectos:** 21 efectos animables, modos de fusión, 22 transiciones, movimientos preparados y curvas de velocidad para la animación.
- **Subtítulos en archivo:** se importan y exportan en SRT y VTT, y se corrigen, dividen y unen en una lista.
- **Estabilizar vídeos movidos:** quita el temblor de la cámara con una fuerza ajustable y acerca la imagen lo justo para tapar los bordes.
- **Exportar en HDR** (HLG o HDR10) con H.265 de 10 bits o ProRes. El vídeo HDR y log conserva las luces; el vídeo normal y los títulos quedan en el blanco de referencia.
- **Color y máscaras:** ruedas, archivos LUT, viñeta, máscaras, capas de ajuste y fondo verde o azul.
- **Sonido:** limpieza de voz, mezcla por pistas y volumen para redes (−14 LUFS).
- **Encuadre automático:** mantiene una cara dentro de la imagen.
- **Aprende de tus correcciones,** y puedes ver y borrar cada costumbre aprendida.
- **Vídeos 4K** con copias ligeras para editar; se exporta desde el original.
- **Aplicación:** tema claro, atajos que se pueden cambiar y aviso de versión nueva.
- **macOS:** programa para Mac con chip de Apple (macOS 13 o posterior), sin firmar.

### Corregido
- La IA cambia solo lo que pides, y todo el cambio se deshace en un paso.
- El aviso de privacidad dice todo lo que sale, y los modelos de Ollama que funcionan en la nube piden permiso.
- Sin conexión se explica el motivo y no se pierde la petición que habías escrito.
- Si falta un vídeo o no queda espacio en el disco, el editor lo explica en vez de dar un código. En la vista previa solo desaparece ese clip.
- Dos exportaciones a la vez, o exportar con la vista previa abierta, podían quedarse bloqueadas.
- La memoria crecía sin parar al leer vídeos y sonidos, y el sonido de un vídeo largo ocupaba varios GB.
- El sonido que no estaba a 48 kHz sonaba hasta 40 ms tarde y perdía fragmentos.
- El editor redibujaba la ventana sin parar con un proyecto abierto, aunque no se hiciera nada.
- Las miniaturas aparecen antes, y abrir un proyecto con un historial largo congela menos la ventana.
- Un archivo de sonido o un proyecto manipulados podían cerrar el programa o agotar la memoria. Las imágenes de más de 200 megapíxeles se rechazan.
- Los nombres propuestos al exportar valen en cualquier sistema.
- Una imagen con «%» en el nombre podía abrir otra distinta.
- Los instaladores incluyen todas las licencias de terceros.

### Ten en cuenta
- Una versión anterior no puede abrir los proyectos después de usar esta.
- Desde la línea de comandos, exportar ya no sustituye un archivo que existe si no se añade `--replace`.
- El permiso para la IA en la nube se vuelve a pedir una vez.
- Los textos y las velocidades variables tienen un máximo: un título o un subtítulo admite 8.000 letras, un nombre 200, la nota de un marcador 2.000 y una velocidad variable 200 puntos. Lo ya guardado se sigue abriendo y editando.
- Los instaladores no están firmados: Windows y macOS avisan al abrirlos.

## 0.0.1
Primera versión: importar, transcribir, generar un borrador con IA, retocarlo a mano y exportar.
