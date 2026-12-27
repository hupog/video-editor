use crate::model::LanguageDto;
use serde::{Deserialize, Serialize};

const SECONDS_PER_WORD: (usize, usize) = (2, 5);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceScriptDto {
    pub script: String,
    #[serde(default)]
    pub directions: String,
}

impl VoiceScriptDto {
    pub fn words(&self) -> usize {
        self.script
            .split_whitespace()
            .filter(|word| word.contains(char::is_alphanumeric))
            .count()
    }

    pub fn seconds(&self) -> usize {
        let (seconds, words) = SECONDS_PER_WORD;
        (self.words() * seconds).div_ceil(words)
    }

    pub fn prompt(&self, language: LanguageDto) -> String {
        let (script, directions, seconds) =
            (self.script.trim(), self.directions.trim(), self.seconds());
        match language {
            LanguageDto::Spanish => {
                let directions = titled("Indicaciones para la voz", directions);
                format!(
                    "\
Genera el audio de una voz en off con el guion que está entre las marcas <guion> y </guion>.

Normas:
- Lee el guion exactamente como está escrito, sin añadir, quitar ni cambiar palabras.
- No leas estas instrucciones ni las marcas.
- Habla con naturalidad, como una persona: entonación, ritmo y pausas humanas, sin tono robótico.
- Sin música, efectos ni otros sonidos.
- Duración aproximada: {seconds} segundos.
- Entrega un único archivo de audio en WAV o MP3.
{directions}
<guion>
{script}
</guion>"
                )
            }
            LanguageDto::English => {
                let directions = titled("Directions for the voice", directions);
                format!(
                    "\
Generate the audio of a voice-over with the script between the <script> and </script> marks.

Rules:
- Read the script exactly as written, without adding, removing or changing words.
- Do not read these instructions or the marks.
- Speak naturally, like a person: human intonation, pace and pauses, with no robotic tone.
- No music, effects or other sounds.
- Approximate length: {seconds} seconds.
- Deliver a single audio file in WAV or MP3.
{directions}
<script>
{script}
</script>"
                )
            }
        }
    }
}

fn titled(title: &str, content: &str) -> String {
    if content.is_empty() {
        String::new()
    } else {
        format!("\n{title}:\n{content}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_carries_the_script_the_directions_the_length_and_the_rules() {
        let voice = VoiceScriptDto {
            script: " ¿Cierras el mes tarde?\n— Hay otra forma de hacerlo hoy. ".into(),
            directions: "Voz cercana.".into(),
        };
        assert_eq!((voice.words(), voice.seconds()), (10, 4));
        let spanish = voice.prompt(LanguageDto::Spanish);
        for part in [
            "exactamente como está escrito",
            "No leas estas instrucciones",
            "Sin música",
            "4 segundos",
            "WAV o MP3",
            "Indicaciones para la voz:\nVoz cercana.",
            "<guion>\n¿Cierras el mes tarde?\n— Hay otra forma de hacerlo hoy.\n</guion>",
        ] {
            assert!(spanish.contains(part), "{part}");
        }
        assert_eq!(spanish, voice.prompt(LanguageDto::Spanish));

        let without_directions = VoiceScriptDto {
            directions: String::new(),
            ..voice
        };
        let english = without_directions.prompt(LanguageDto::English);
        assert!(english.contains("exactly as written"));
        assert!(!english.contains("Directions for the voice"));
    }
}
