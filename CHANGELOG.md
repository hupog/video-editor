# Cambios

Cada versión se publica desde `master`. Aquí se cuenta lo que nota quien usa el editor.

## Sin publicar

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
- **Uso completo con teclado.**

### Corregido
- La vista previa no se dibujaba en la ventana del editor desde que se añadieron los LUT.
- La IA local rechazaba todas las peticiones con versiones recientes de Ollama.
- Dos exportaciones a la vez podían quedarse bloqueadas.
- Los vídeos de 10 bits perdían matices al leerse.
- Un archivo de sonido manipulado cerraba el programa.
- Exportar a varios formatos podía sustituir vídeos anteriores.

### Ten en cuenta
- Una versión anterior no puede abrir los proyectos después de usar esta.
- Desde la línea de comandos, exportar ya no sustituye un archivo que existe si no se añade `--replace`.
- El permiso para la IA en la nube se vuelve a pedir una vez.

## 0.0.1
Primera versión: importar, transcribir, generar un borrador con IA, retocarlo a mano y exportar.
