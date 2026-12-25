# Voces generadas: comparación y propuesta

Consultado el 25-12-2026. No se ha escuchado ningún audio: la elección final necesita una prueba a ciegas con un guion real.

| Servicio | Voces de España | Tiempos para subtítulos | Precio |
|---|---|---|---|
| ElevenLabs `eleven_v4` | Sí, voces castellanas en su biblioteca | Por carácter, en la misma petición | 0,08 $ por 1.000 caracteres; plan desde 6 $ al mes |
| Azure (Marta, Ximena, Tristán) | Sí, `es-ES` | Con su SDK o por lotes | 22 $ por millón de caracteres |
| Google Chirp 3 HD | Sí, 30 voces `es-ES` | No documentados | 30 $ por millón; el primer millón al mes, gratis |
| Google Gemini TTS | Se filtran por acento | No documentados | unos 0,0135 $ por minuto; se dobla el 1-1-2027 |
| Cartesia `sonic-3.6` | Según la voz | Solo en streaming | 5 $ al mes, 100.000 caracteres |
| OpenAI | Voces pensadas para inglés | No documentados | sin comprobar |

**Descartado OpenAI:** retira sus modelos de voz el 6-1-2027.

**Suscripciones:** la de Claude no genera audio. La de ChatGPT permite algunos usos en aplicaciones de terceros, pero su documentación no menciona la voz.

## Propuesta
1. **ElevenLabs** con una voz castellana: devuelve audio y tiempos en una sola petición y tiene cuota mensual fija. Un guion de 900 caracteres cuesta unos 0,07 $.
2. **Azure** si pesa más la privacidad: no guarda el texto ni el audio en tiempo real y procesa en la región europea elegida.

## Antes de pagar
- Confirmar si el plan de 6 $ de ElevenLabs incluye la API: sus páginas se contradicen.
- ElevenLabs puede entrenar con el contenido si no se desactiva en la cuenta.
- Comparar a ciegas el mismo guion con las voces de ambos.

## Al construirlo
- Puerto `VoiceProvider` en `domain` y adaptador en `ai-providers`, elegido en Ajustes de IA y con el mismo permiso de envío.
- La clave, en el almacén de credenciales del sistema.
- Etiqueta opcional «voz generada con IA»: Azure obliga a avisar y la ley europea puede exigirlo si la voz pasa por la de una persona real.

## Fuentes
Páginas oficiales: [modelos](https://elevenlabs.io/docs/overview/models), [precios](https://elevenlabs.io/pricing/api) y [tiempos](https://elevenlabs.io/docs/api-reference/text-to-speech/convert-with-timestamps) de ElevenLabs; [voces](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/high-definition-voices), [precios](https://azure.microsoft.com/en-us/pricing/details/speech/) y [privacidad](https://learn.microsoft.com/en-us/azure/foundry/responsible-ai/speech-service/text-to-speech/data-privacy-security) de Azure; [Chirp 3 HD](https://docs.cloud.google.com/text-to-speech/docs/chirp3-hd) y [precios de Gemini](https://aistudio.google.com/docs/pricing); [Cartesia](https://cartesia.ai/pricing); [OpenAI](https://developers.openai.com/api/docs/guides/text-to-speech) y [plan de ChatGPT en otras aplicaciones](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites).
