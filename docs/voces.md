# Voz en off

**Decisión (25-12-2026): el editor no genera voces.** La suscripción de Claude no produce audio, la de ChatGPT no documenta que lo haga y las voces locales se descartaron por sonar artificiales. No hay proveedor de voz, ni clave, ni pago aparte.

La voz llega siempre en un archivo de audio que adjunta el usuario. Hay dos maneras de conseguirlo:

1. **Grabarse** leyendo el guion.
2. **Usar su propia IA de voz**, pegándole el prompt que prepara el editor.

## Qué hace el editor
En el panel de la IA, sección **Voz en off**:

- **Escribir guion con IA** usa la petición, la duración, el perfil y lo que se dice en los vídeos analizados. También funciona sin vídeos. Emplea la IA elegida para los borradores, con el mismo permiso de envío.
- El guion se edita a mano y se guarda con el proyecto.
- **Copiar prompt para tu IA de voz** reúne el guion, las indicaciones de voz, la duración aproximada y las normas: leerlo tal cual, sin música, con naturalidad y en un solo WAV o MP3.
- **Adjuntar voz…** coloca el audio en el cabezal, en la pista **Voz**; crea los subtítulos de ese tramo y baja 12 dB el resto del sonido mientras se habla. Un vídeo con voz propia se corta alrededor de ese tramo para que lo demás suene igual. Se deshace en un paso. No hace falta guion.

Sin modelo de voz, o si no se reconoce ninguna palabra, el audio se adjunta igual y el editor avisa de que no hay subtítulos.

## Límites
- La duración se calcula a 2,5 palabras por segundo; la real depende de quien lo lea.
- Los subtítulos salen de lo que se oye, no del guion.
- Generar otro borrador rehace el montaje y quita la voz. Para conservarla, bloquea su pista.
