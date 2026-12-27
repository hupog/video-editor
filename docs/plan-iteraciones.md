# Plan de iteraciones

Estado: **en marcha**. Hechos fuera de las casillas: 1:1 y 16:9, fotogramas clave, *slip* y *slide*, transiciones, atenuación de música, mezcla de pistas, ruedas, curva, LUT y medidores, material de internet con su licencia, multicámara por sonido, secuencias anidadas, voz en off con archivo adjunto, máscaras fijas y con seguimiento de cara, croma, capas de ajuste, reducción de ruido, exportación múltiple, atajos personalizables, tema claro, copias ligeras para 4K, huellas de estilo con vídeos de ejemplo y compilación para macOS.

Pendiente: probar con vídeos reales la estabilización y el HDR, y las casillas sin marcar. Hecho el 26-12-2026: sonido de vídeos largos y todos los bloques de la iteración 5, salvo lo anterior.

Cada iteración termina con pruebas en verde, decisiones guardadas en memoria, limitaciones conocidas y propuesta para la siguiente. Hay instalador desde la 1c.

## 0. Spike
Detalle en `plan-spike.md`. **Salida:** decisión sobre Iced y sobre el LLM local, con mediciones.

## 1a. Flujo completo por CLI
Crear proyecto, importar, transcribir, detectar silencios y escenas, brief escrito, borrador con Claude y exportación 9:16 con subtítulos.

- [x] Un solo comando genera un MP4 1080×1920 reproducible a partir de 5 min de material.
- [x] De "Generar" a borrador: < 60 s en p90, con 10 ejecuciones en el sobremesa. (24-12-2026, gemma4:12b local: 11–18 s.)
- [x] Al menos 9 de 10 briefs del conjunto de prueba producen un timeline válido con 2 correcciones como máximo. (24-12-2026: 9 de 10.)
- [x] Desfase de audio y vídeo en el MP4 ≤ 40 ms.
- [ ] Material de iPhone con rotación, HDR y frecuencia variable se exporta bien. (Comprobado solo con vídeos sintéticos; falta material real.)
- [x] Aplicar y deshacer cualquier secuencia de comandos devuelve el estado inicial (`proptest`).
- [x] Matar el proceso durante una edición no pierde cambios confirmados.
- [x] Cancelar cualquier trabajo surte efecto en < 1 s y no deja ficheros parciales.
- [x] `cargo xtask arch` falla si se añade una dependencia prohibida.
- [x] La suite de conformidad pasa en el núcleo y en los dobles.

## 1b. Interfaz
Onboarding, proyectos, importación con diálogo y arrastre, progreso, brief, visor, refinado por chat, seguimiento de caras y exportación.

- [ ] Una persona de Marketing completa el flujo sin ayuda.
- [ ] Interfaz p95 ≤ 16,6 ms durante análisis y exportación. (27-12-2026: 5–10 ms con 500 clips, en simulador y con el avance de los trabajos simulado; falta la ventana real.)
- [x] Un refinado cambia solo lo pedido y se deshace en un paso. (Sin clips ni marcas elegidos, depende de que la IA siga la petición.)
- [x] Vista previa y exportación coinciden en las pruebas de fotograma.
- [x] El aviso de privacidad muestra exactamente lo que se envía. (El primer mensaje se enseña exacto; el resto se describe.)
- [x] Sin red, todo funciona menos la IA en la nube, con un mensaje claro.
- [x] Todos los textos existen en español e inglés.

## 1c. Editor manual, dictado e instalador
Primera versión del editor profesional, además de dictado local e instalador de Windows:

- **Disposición:** panel de medios, monitor de origen con entrada y salida, monitor de programa, inspector y timeline, con paneles redimensionables.
- **Timeline:** pistas libres de vídeo y audio, vídeo y audio enlazados, selección múltiple, imán, zoom, miniaturas, formas de onda y marcadores.
- **Edición:** cuchilla, recorte normal, *ripple* y *roll*, mover entre pistas, insertar y sobrescribir, copiar y pegar, borrar con ajuste.
- **Inspector:** posición, escala, rotación, opacidad, velocidad, volumen y fundidos.
- **Subtítulos** editables y **atajos** habituales: J/K/L, I/O, cuchilla, flechas por fotograma.

- [x] Un borrador de la IA se puede rehacer por completo a mano, sin elementos bloqueados o especiales.
- [x] Un vídeo se puede montar de principio a fin sin usar la IA.
- [x] Timeline de 500 clips con p95 ≤ 16,6 ms, también al arrastrar. (25-12-2026: dibujo 11 ms, edición 3,9 ms.)
- [x] Tres pistas de vídeo 1080p simultáneas se reproducen sin perder más del 1 % de fotogramas. (25-12-2026: ninguno perdido, con vídeo sintético fácil de decodificar; falta repetirlo con material real.)
- [x] Deshacer sin límite, también tras reiniciar.
- [ ] Dictado transcrito localmente y editable antes de enviarlo. (Hecho y con pruebas; falta probarlo con un micrófono.)
- [ ] El instalador funciona en un Windows limpio, sin herramientas de desarrollo. (Instala, arranca y desinstala en el sobremesa; falta un equipo limpio.)
- [x] El instalador incluye las licencias de terceros.

## 2. Aprendizaje y más fuentes
Huellas de estilo, preferencias aprendidas, otros proveedores, LLM local si superó el spike, medios web y segunda fase del editor: fotogramas clave con curvas, *slip* y *slide*, transiciones, mezclador de audio con atenuación de música, color con curvas, ruedas y LUT, vectorscopio y forma de onda, 1:1 y 16:9.

- [x] Tras 5 exportaciones con la misma corrección, el siguiente borrador la aplica.
- [x] El usuario puede ver y borrar cada preferencia aprendida.
- [x] Un borrador recibe el estilo de los trabajos más parecidos, o el del ejemplo elegido, y cada ejemplo se puede ver y borrar.
- [x] Todo medio descargado guarda licencia y origen.
- [x] Con modelo local no sale tráfico de red. (25-12-2026: las pruebas del núcleo pasan sin red externa y las peticiones a Ollama no usan el proxy del sistema. Falta observar el tráfico de la aplicación completa.)

## 3. Capa de diseño
Sistema de diseño, identidad visual, accesibilidad y temas. Plan de interfaz en `plan-interfaz.md`, pendiente de aprobar.

- [ ] Los cambios se limitan a `ui` y `ui-kit`.
- [x] Flujo principal completo con teclado y contraste AA. (Comprobado en los temas claro y oscuro, y con una prueba que crea, edita y exporta un vídeo solo con teclas.)

## 4. Profesional
Secuencias anidadas, máscaras con seguimiento, croma, capas de ajuste, multicámara, atajos personalizables, reducción de ruido, −14 LUFS, exportación múltiple, actualización automática, gestión del kit de marca y macOS.

- [x] Sonoridad exportada −14 LUFS ± 1.
- [ ] Actualización firmada y con vuelta atrás. (Hay aviso de versión nueva; firmar necesita certificados.)

## 5. Herramientas completas y pantalla a medida
Pedido el 26-12-2026: contar con lo que ofrecen Premiere y DaVinci para edición básica, de YouTube y TikTok y de cine, sin llenar la pantalla. Se hace por bloques.

**Pantalla a medida.** Cada opción de edición tiene un identificador en un catálogo único. El clic derecho y el inspector enseñan solo las elegidas para el proyecto, por la persona o por la IA a partir de la petición, y siempre se pueden añadir más. La IA dispone de todas, se vean o no.

- [x] En un proyecto nuevo, el clic derecho y el inspector enseñan solo las opciones elegidas, y **Más opciones** da acceso al resto.
- [x] La IA preselecciona opciones según la petición y la persona puede cambiarlas.
- [x] Una opción oculta que un clip ya usa sigue a la vista en ese clip.
- [x] Bloque **Montaje**: hecho el 26-12-2026, también para la IA y por comandos. Falta probar con voz real que se conserva el tono al cambiar la velocidad.

| Bloque | Contenido |
|---|---|
| Montaje | Pegar ajustes, cerrar todos los huecos, congelar imagen, invertir, velocidad variable, levantar y extraer entre marcas, edición en tres puntos, sustituir un clip, cortar por escenas, agrupar, colores de clip, varias versiones del montaje |
| Efectos y transiciones (hecho el 26-12-2026) | Pila ordenada de efectos por clip y capa de ajuste, modos de fusión, recorte, sombra y borde, estabilización, más transiciones y curvas de animación |
| Color de cine (hecho el 26-12-2026) | Pasos de color, corrección por tono concreto, curvas por canal y de tono, igualar color entre clips, estilos guardados, comparación con una imagen fija y vídeos en log y exportación en HDR (HLG y HDR10). Falta verla en una pantalla HDR |
| Sonido | Ecualizador, compresor, puerta de ruido, reducción de eses, reverberación, panorama, efectos por pista y medidores. **Hecho el 26-12-2026** |
| Títulos y gráficos | Títulos animados, rótulos, formas, créditos, pegatinas, e importar y exportar subtítulos SRT y VTT. **Hecho el 26-12-2026**, con pegatinas de imagen (PNG o WebP) |
| Formatos de cine | H.265, ProRes, secuencia de imágenes, solo sonido, 23,976 a 60 fps, 4K, e intercambio de montajes con otros editores |

**Formatos de cine:** hecho el 26-12-2026. Falta abrir los archivos en DaVinci Resolve, Final Cut y Premiere.

## Preguntas abiertas
1. **CI.** Hace falta un repositorio en GitHub. **Propuesta:** crearlo privado al empezar 1a.
2. **Firma de Windows.** ¿Hay certificado de empresa? Se necesita para 1c.
