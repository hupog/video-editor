# Plan de interfaz

Estado: **propuesta**. No cambia todavía ninguna pantalla.

**Para quién:** alguien que hace vídeos cortos para vender o enseñar su trabajo y no domina un editor. Quiere pedir el vídeo, verlo y tocar dos o tres cosas.

**Idea:** pedir → ver → retocar. La IA lleva el proceso, y la imagen, las palabras y las escenas están siempre a la vista. El editor completo sigue entero, a un clic.

**Cómo se ha mirado:** 24 pantallas reales en español, clara y oscura, a 1280×720, 1440×900 y 1920×1080. Se repiten con la prueba `every_screen_is_painted`, con la variable `UI_PICTURES` apuntando a una carpeta. Datos inventados y letra Segoe UI. No se ha probado con personas.

## 1. Qué falla hoy

Un paso es un clic, un texto escrito o un diálogo del sistema. Están contados en el código, sin las esperas.

| Recorrido | Hoy | Objetivo |
|---|---|---|
| Primer vídeo, desde instalar hasta exportar | 17 pasos | 11 |
| Vídeos siguientes | 10 | 8 |
| Pedir un cambio solo en una escena | 6 | 3 |
| Quitar un trozo del centro | 8 | 6 |
| Cambiar la música | 6 o más | 3 |
| Mover un título | 3, con dos números | 1, arrastrando |
| Corregir un subtítulo | 3, buscándolo en la línea de tiempo | 3, en una lista legible |
| Repetir una petición que falló | Escribirla otra vez | 1 |

- **Primer vídeo hoy:** descargar el modelo, Empezar, conexión y modelo para borradores, conexión y modelo para cambios, nombre, Crear, Importar, elegir archivos, petición, Generar, Permitir, Reproducir, Exportar, Guardar como, carpeta.
- **Primer vídeo después:** Descargar y empezar, IA, petición, añadir, elegir archivos, Crear vídeo, Permitir, Reproducir, Exportar, Elegir dónde, carpeta.

Problemas, de más a menos grave. Las rutas son de `crates/ui/src`.

| # | Problema | Dónde |
|---|---|---|
| 1 | Poner en marcha la IA pide elegir conexión y modelo dos veces. Sin eso se llega hasta «Generar borrador» y falla | Capturas 01 y 20; `assistants.rs:335`, `editor.rs:3015` |
| 2 | Al elegir un clip desaparece la petición a la IA. «Solo aquí» existe, pero está escondido en el conjunto Básico | 14; `editor.rs:2993`, `menu/montage.rs:39` |
| 3 | Si un cambio falla, la petición se borra del campo. El aviso sale arriba, lejos, y sin botón que lo arregle | 20 y 21; `editor.rs:2013` y `2643` |
| 4 | «Generar borrador» se apaga sin decir por qué: falta escribir o falta analizar | 08; `editor.rs:3015` |
| 5 | Nada manda: el editor enseña unos 50 botones con el mismo peso, y el azul marca a la vez acción, pestaña y herramienta | 11 |
| 6 | No se ve qué ha cambiado la IA ni cómo estaba antes. La respuesta sale bajo la petición, fuera de la vista a 1280×720 | 12; `editor.rs:3083` |
| 7 | El inicio pide un nombre y da un tercio de la pantalla a ajustes. Los vídeos son una lista sin imagen | 02; `app.rs:560` |
| 8 | Un vídeo bien exportado se anuncia en rojo de error | 19; `editor.rs:2217` |
| 9 | Quitar lo anterior a un punto o borrar dejan hueco, y cambiar la música obliga a borrar, importar y colocar | 15 |
| 10 | Palabras de oficio: Origen, Programa, Sobrescribir, Multicámara, LUFS, V1, L, H, X, Y | 11, 14 y 18 |
| 11 | La primera ventana pide revisar carpeta, archivo `.bin`, dirección de Ollama y GB | 00; `setup.rs:206` |
| 12 | La barra de la IA no mide lo que falta: avanza por turnos de conversación | 10; `application/src/assistant.rs:215` |
| 13 | Letra de 11 px en 56 sitios, y botones de unos 20 px de alto: AA pide 24 o separación suficiente | `editor.rs:3328` |

## 2. Decisiones

### Dos vistas del mismo vídeo
Arriba, en el centro: **Sencillo | Completo**. Sencillo es lo normal y se recuerda la última elegida. El cambio conserva el punto, la elección, la conversación y el deshacer, porque es el mismo editor dibujado de otra forma.

| | Sencillo | Completo |
|---|---|---|
| Izquierda | Conversación con la IA | Archivos |
| Centro | Imagen | Imagen |
| Derecha | Lo que se lee y se dice, editable | Asistente y ajustes del clip, en dos pestañas |
| Debajo | Una fila de acciones | Herramientas |
| Abajo | Escenas, voz y música | Línea de tiempo con todas las pistas |

- Una escena es un clip de la pista de vídeo principal. Si hay más capas, la escena dice «+2 capas» y al pulsarlo se abre Completo en ese punto.
- Los conjuntos Básico, YouTube y TikTok, Cine y Todo siguen igual y mandan en Completo. **Más…** abre en las dos vistas la lista entera de opciones.

### Qué manda en cada pantalla

| Pantalla | Manda | Lo demás |
|---|---|---|
| Primera ventana | **Descargar y empezar** | Carpeta, Ollama y espacio, plegados y con su valor puesto |
| Elegir IA | Tres tarjetas: Claude, ChatGPT, En este ordenador | Una elección vale para todo, usa el primer modelo de la lista y se comprueba sola. Con Ollama y varios modelos, se elige uno. Debajo: Otras conexiones, Seguir sin IA |
| Inicio | «¿Qué vídeo hacemos?», con los archivos, la forma y la duración | Tus vídeos con imagen. Marca y Ajustes, arriba |
| Editor sencillo | La imagen | Conversación, palabras y escenas |
| Exportar | «¿Dónde lo vas a publicar?» | **Más ajustes** |

- **Crear vídeo** crea el proyecto con las primeras palabras de la petición, importa, analiza y pide el borrador sin más clics.
- La duración son tres opciones: 15 s (10–20), 30 s (20–40, lo de hoy) y 60 s (45–75). **Otra…** abre el mínimo y el máximo.
- El permiso de envío a la nube no cambia: una vez, con el texto exacto.

### Al elegir algo
La fila de acciones está siempre en el mismo sitio, así que nada se mueve. Elegir algo también limita la petición: aparece «Solo la escena 2 ✕» sobre el campo.

| Elegido | Acciones |
|---|---|
| Nada | Vídeo, Título, Subtítulos, Música, Voz, Tu marca |
| Escena | Acortar, Dividir, Cambiar vídeo, Velocidad, Sonido, Quitar |
| Título o subtítulo | Escribir, Estilo, Color, Tamaño, Quitar |
| Música o voz | Cambiar, Volumen, Bajar al hablar, Quitar |

- Cada acción abre opciones hechas (4 s, 3 s, 2 s), no un formulario.
- **Quitar** junta lo que queda. Si la voz es un archivo aparte, avisa de que sigue igual y ofrece cortarla también.
- El clic derecho da lo mismo, empezando por **Pedir un cambio aquí…**; copiar y pegar pasan a un submenú.
- Los títulos se arrastran sobre la imagen, con guía de centro, y con las flechas del teclado.

### El trabajo de la IA
- **Mientras trabaja:** pasos reales en la conversación (vídeos añadidos, lo que se dice escuchado, montando), tiempo transcurrido y **Cancelar**. Sin barra que finja medir. Los vídeos se pueden ver mientras tanto.
- **Al terminar:** una frase, **Antes | Ahora**, **Deshacer** y tres peticiones de un clic. Las escenas cambiadas llevan la marca «Cambiada» hasta el cambio siguiente.
- **Antes | Ahora** usa deshacer y rehacer, así que enseña el vídeo real. En «Antes» no se edita, y al salir vuelve a «Ahora». Solo vale para el último cambio; para guardar más están las versiones.
- **Si falla:** el aviso sale en la conversación, la petición se conserva y trae su botón: Conectar una IA, Reintentar, Usar otra IA o Descargar el modelo de voz.

### Pantallas vacías

| Dónde | Qué dice |
|---|---|
| Inicio sin vídeos | Solo la petición, sin lista |
| Editor sin archivos | «Añade tus vídeos para empezar» y el botón |
| Archivos sin petición | «Cuéntame qué vídeo quieres» |
| Vídeo sin nadie hablando | «No se dice nada. Puedes añadir un título» |

### Palabras

| Hoy | Después |
|---|---|
| Proyectos | Tus vídeos |
| Clip (en Sencillo) | Escena |
| Origen, Programa | Archivo, Montaje |
| Insertar, Sobrescribir | Añadir aquí, Poner encima |
| Multicámara | Varias cámaras |
| Analizado | Nada: solo se dice lo que falta |
| Generar borrador | Crear vídeo |
| Cuchilla | Cortar |
| X, Y, Escala | Horizontal, Vertical, Tamaño |
| Exposición, Saturación | Luz, Intensidad del color |
| Disolvencia, A negro | Fundido, Fundido a negro |
| Volumen para redes (−14 LUFS) | Volumen para redes |
| V1, A1, C1 | Vídeo 1, Voz o Sonido 1, Subtítulos |
| L, H, S, M | Candado, ojo, solo y silencio, con ayuda al pasar |

Los nombres técnicos se siguen encontrando en el buscador de **Más…**.

### Aspecto
La referencia es la mesa de montaje: grises cálidos muy poco saturados, para no engañar al ojo sobre el color del vídeo, y el amarillo del lápiz graso con el que se marca la película.

| Uso | Oscuro | Contraste | Claro | Contraste |
|---|---|---|---|---|
| Fondo, panel, alzado, hundido | `161513` `1E1D1A` `2A2825` `121110` | | `F1EEE8` `FCFBF8` `E8E4DB` `FFFFFF` | |
| Texto | `F1EEE7` | 12,7–16,3 | `23211D` | 12,7–16,1 |
| Texto tenue | `B3ADA1` | 6,6–8,5 | `5F5A50` | 5,4–6,9 |
| Borde de campos | `7A756B` | 3,2–4,1 | `857F73` | 3,1–4,0 |
| Acento, con texto `1E1D1A` encima | `FFC53D` | 10,7 | `FFC53D` | 10,7 |
| Acento como línea o texto | `FFC53D` | 9,3–12,0 | `7A5200` | 5,5–6,9 |
| Bien | `7CCB92` | 7,6–9,7 | `1F6B3A` | 5,1–6,5 |
| Aviso | `FF9F5A` | 7,3–9,3 | `9A4300` | 5,2–6,6 |
| Error | `FF8A80` | 6,4–8,3 | `B3261E` | 5,2–6,5 |

Clips, con texto blanco: vídeo `3F5F8A` 6,5; voz `2F6B57` 6,2; música `4A6B2E` 6,1; título `7A4E86` 6,4; subtítulo `8A5A1F` 5,9. El borde de hoy da 1,4 en oscuro y 1,5 en claro.

- **Amarillo relleno:** un solo botón por pantalla. Lo elegido lleva borde y negrita, no relleno. Todo estado lleva además icono o palabra.
- **Letra:** Atkinson Hyperlegible Next, hecha para leerse bien en pequeño, y su versión Mono para los tiempos. Licencia OFL, dentro de la aplicación. Hoy no se incluye ninguna y cada sistema pone la suya. Tamaños: 12, 13, 15, 18, 22 y 30.
- **Espacios:** 4, 8, 12, 16, 24 y 32. **Esquinas:** 6 en controles, 10 en paneles y 14 en ventanas. **Alto de los botones:** 32, y 44 el principal; nunca menos de 24.
- **Iconos:** unos 40 de Lucide (licencia ISC), como letra incluida. Siempre con texto, salvo reproducir, deshacer, rehacer, cerrar y los de pista, que llevan ayuda.
- **Sombra** solo en lo que flota: menús, opciones y ventanas.
- **Movimiento:** cambios de color y transparencia de 120 a 180 ms, y solo tras una acción. Nada se desplaza ni se repite, salvo el giro mientras la IA trabaja.

### Qué permite Iced 0.14

| Se puede | No se puede |
|---|---|
| Letras e iconos incluidos, sombras, esquinas, ayudas al pasar | Desenfocar el fondo |
| Animar colores y transparencias, uno a uno | Fundir un panel entero o animar entre dos vistas |
| Dibujar y arrastrar sobre la imagen, como ya hace el cuentagotas | Conocer el rectángulo exacto de un título: lo calcula `render`. Se usa su centro y un asa |
| Saber que un archivo está sobre la ventana | Saber sobre qué punto |
| Teclado completo | Lectores de pantalla: no hay árbol de accesibilidad |

**Coste por fotograma (límite, 16,6 ms).** La línea de tiempo de 500 clips ya gasta 11 ms. Sencillo no la dibuja: pinta solo las escenas visibles, con la misma caché. Animar obliga a redibujar cada fotograma, así que se corta al acabar y no se anima durante la reproducción. El giro redibuja a 10 por segundo. Son previsiones: cada etapa lo mide.

## 3. Etapas
Cada una se puede publicar sola. Tamaño: S, hasta 300 líneas; M, hasta 900; L, más.

| Etapa | Qué | Archivos | Tamaño y riesgo | Antes |
|---|---|---|---|---|
| **0. Partir el editor** | Mover sin cambiar: `editor.rs` (3.398 líneas) en vista, asistente, archivos, visor, herramientas y exportación | `editor.rs`, `editor/*` | M, bajo | Unir las ramas abiertas: cuatro tocan `editor.rs` |
| **1. Aspecto** | Colores, letra, iconos, tamaños, avisos por tipo | `style.rs`, `lib.rs`, `app.rs`, `focus/widgets.rs`, retoques en todos los paneles | M, medio | 0 |
| **2. Entrada** | Primera ventana, elegir IA, inicio, ajustes en su pantalla | `setup.rs`, `assistants.rs`, `app.rs`, `home.rs` nuevo | M, medio | 1 |
| **3. Conversación** | Pasos, resultado, Antes y Ahora, fallos con botón, petición limitada | `editor/assistant.rs`, `conversation.rs` nuevo, `texts.rs` | M, medio | 1 |
| **4. Exportar** | La pregunta y el final | `editor/exporting.rs`, `delivery.rs`, `posts.rs` | S, bajo | 1 |
| **5. Vista sencilla** | Escenas, palabras, fila de acciones, cambio de vista | `scenes.rs`, `editor/simple.rs` y `actions.rs` nuevos, `captions.rs` | L, alto | 1 |
| **6. Editor completo** | Pestañas a la derecha, archivos limpios, menú por orden de uso, nombres de pista, palabras | `editor/media.rs`, `editor/side.rs`, `menu.rs`, `timeline.rs`, `inspector.rs` | M, medio | 3 y 5 |
| **7. Tocar la imagen** | Arrastrar y mover títulos sobre el vídeo | `monitor.rs`, `editor/viewer.rs` | M, medio | 5 |

**A la vez:** 2, 3, 4 y 5, con un agente cada una. Se cruzan solo en `texts.rs` y en la lista de mensajes de `editor.rs`, que la etapa 0 deja preparada con un grupo por etapa. Después, 6 y 7 a la vez.

**Se da por buena cuando:**

| Etapa | Comprobación |
|---|---|
| 0 | Las capturas son idénticas punto por punto y pasan las mismas pruebas |
| 1 | Pruebas de contraste con la tabla de arriba, ningún texto por debajo de 12 px, ningún botón por debajo de 24 px, un éxito nunca sale con el aspecto de error |
| 2 | Primer vídeo en 11 pasos y siguientes en 8, contados por una prueba. Elegir Claude deja listas las tres tareas con un clic. Sin IA se puede montar a mano |
| 3 | Tras un fallo la petición sigue en el campo y se repite con un clic. Antes y Ahora dejan el vídeo igual que estaba. Elegir una escena no oculta la petición. Cambio en una escena: 3 pasos |
| 4 | Exportar sin tocar ajustes: 3 pasos. Las opciones de hoy siguen en **Más ajustes** |
| 5 | Cambiar de vista conserva punto, elección y conversación. Quitar un trozo: 6 pasos. Cambiar la música: 3, y conserva el volumen. Todo con teclado. p95 ≤ 16,6 ms con 60 escenas |
| 6 | Cada opción del catálogo sigue alcanzable. Con un clip elegido se puede pedir un cambio. p95 ≤ 16,6 ms con 500 clips |
| 7 | Mover un título es un solo paso de deshacer y también va con las flechas. El vídeo exportado lo pone en el mismo sitio |

Todas: los dos idiomas, los dos temas, 1280×720 sin cortes y las capturas revisadas a mano.

## 4. Fuera de la interfaz
Ni el dominio, ni los proyectos guardados, ni las órdenes de edición cambian. Hacen falta dos añadidos pequeños:

1. **Recordar la vista:** un campo nuevo en los ajustes de la aplicación (`SetupDto`), con valor por defecto.
2. **Abrir la carpeta del vídeo exportado:** un método nuevo en un servicio, que `bootstrap` resuelve como ya hace con el navegador.

Aparte, si se aprueba: **cambiar el nombre y borrar un vídeo** no existe hoy en ninguna capa y afecta a `ProjectService` y al almacén.

**Se queda fuera:** guardar la conversación al cerrar, arrastrar archivos a la línea de tiempo, versiones automáticas antes de cada cambio y lectores de pantalla.

## 5. Preguntas

| Pregunta | Recomendación |
|---|---|
| ¿Va antes o después de la 0.1.0? | Después: toca casi todas las pantallas. En la 0.1.0 solo cabría arreglar los problemas 3 y 8 |
| ¿Se abren también en Sencillo los vídeos que ya tienes? | Sí, con Completo a un clic y recordando la última elección |
| ¿Te vale el amarillo con grises cálidos? | Sí; si ya tienes color de marca, se cambia un solo valor |
| ¿Añadimos cambiar nombre y borrar vídeos? | Sí, en una etapa aparte; borrar quita el proyecto, nunca los archivos originales |
| ¿Puedes conseguir a 3 o 5 personas que no editen? | Sí, tras la etapa 5. Prueba: hacer y exportar un vídeo sin ayuda |
