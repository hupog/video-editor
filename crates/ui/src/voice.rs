use crate::SharedServices;
use crate::focus::button;
use crate::style;
use crate::texts::Language;
use contracts::{Result, ServiceError, VoiceScriptDto};
use iced::widget::{column, row, text, text_editor};
use iced::{Center, Element, Fill, Task};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<VoiceScriptDto>),
    Write,
    Edited(text_editor::Action),
    Saved(Result<()>),
    CopyScript,
    CopyPrompt,
    ChooseFile,
    FileChosen(Option<PathBuf>),
}

#[derive(Default)]
pub(crate) struct Voice {
    script: text_editor::Content,
    directions: String,
    saving: bool,
    unsaved: bool,
}

impl Voice {
    pub(crate) fn load(services: &SharedServices, project: Uuid) -> Task<Message> {
        let services = Arc::clone(services);
        Task::perform(
            async move { services.voice_script(project).await },
            Message::Loaded,
        )
    }

    pub(crate) fn show(&mut self, voice: &VoiceScriptDto) {
        self.script = text_editor::Content::with_text(&voice.script);
        self.directions.clone_from(&voice.directions);
        self.unsaved = false;
    }

    pub(crate) fn edit(&mut self, action: text_editor::Action) {
        self.unsaved |= action.is_edit();
        self.script.perform(action);
    }

    pub(crate) fn written(&self) -> VoiceScriptDto {
        VoiceScriptDto {
            script: self.script.text().trim_end().into(),
            directions: self.directions.clone(),
        }
    }

    pub(crate) fn save(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        if self.saving {
            return Task::none();
        }
        self.flush(services, project)
    }

    pub(crate) fn saved(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        self.saving = false;
        self.save(services, project)
    }

    pub(crate) fn flush(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        if !std::mem::take(&mut self.unsaved) {
            return Task::none();
        }
        self.saving = true;
        let (services, voice) = (Arc::clone(services), self.written());
        Task::perform(
            async move { services.save_voice_script(project, voice).await },
            Message::Saved,
        )
    }

    pub(crate) fn view(&self, can_write: bool, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let note = |content: &'static str| text(content).size(11).style(style::muted);
        let voice = self.written();
        let has_script = voice.words() > 0;
        let action = |label, message: Option<Message>| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::quiet)
                .on_press_maybe(message)
        };
        let mut content = column![
            text(pick("Voz en off", "Voice-over"))
                .size(13)
                .style(style::muted),
            note(pick(
                "Graba el guion con tu voz o pásale el prompt a tu IA de voz. Después adjunta el audio.",
                "Record the script yourself or give the prompt to your voice AI. Then attach the audio.",
            )),
            action(
                pick("Escribir guion con IA", "Write script with AI"),
                can_write.then_some(Message::Write)
            ),
            note(pick(
                "Usa la petición y la duración de arriba. Sustituye el guion actual.",
                "Uses the request and the length above. Replaces the current script.",
            )),
            text_editor(&self.script)
                .placeholder(pick("Escribe o pega aquí tu guion", "Write or paste your script here"))
                .on_action(Message::Edited)
                .height(120)
                .size(13),
        ]
        .spacing(8);
        if has_script {
            let length = format!(
                "{} {} · {} s",
                voice.words(),
                pick("palabras", "words"),
                voice.seconds()
            );
            content = content.push(text(length).size(11).style(style::muted));
        }
        if !self.directions.is_empty() {
            content = content.push(text(&self.directions).size(11).style(style::muted));
        }
        content
            .push(
                row![
                    action(
                        pick("Copiar guion", "Copy script"),
                        has_script.then_some(Message::CopyScript)
                    ),
                    action(
                        pick("Copiar prompt para tu IA de voz", "Copy prompt for your voice AI"),
                        has_script.then_some(Message::CopyPrompt)
                    ),
                ]
                .spacing(8)
                .align_y(Center)
                .wrap(),
            )
            .push(
                button(text(pick("Adjuntar voz…", "Attach voice…")).size(12))
                    .padding([4, 10])
                    .style(style::chosen)
                    .on_press(Message::ChooseFile),
            )
            .push(note(pick(
                "Se coloca en el cabezal, con subtítulos, y baja el resto del sonido mientras se oye.",
                "It goes at the playhead, with captions, and lowers the other sound while it plays.",
            )))
            .width(Fill)
            .into()
    }
}

pub(crate) fn attached(without_captions: Option<&ServiceError>, language: Language) -> String {
    without_captions.map_or_else(
        || language.pick("Voz añadida.", "Voice added.").into(),
        |reason| {
            let added = language.pick(
                "Voz añadida, pero sin subtítulos.",
                "Voice added, but without captions.",
            );
            format!("{added} {}", language.error(reason))
        },
    )
}

pub(crate) async fn choose_file() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .add_filter("Audio", &["wav", "mp3", "m4a", "aac", "flac"])
        .pick_file()
        .await
        .map(|file| file.path().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn clicked(voice: &Voice, can_write: bool, label: &str) -> Vec<Message> {
        let mut screen = simulator(voice.view(can_write, Language::Spanish));
        screen.click(label).unwrap();
        screen.into_messages().collect()
    }

    #[test]
    fn a_voice_can_be_attached_without_a_script() {
        let voice = Voice::default();
        assert!(matches!(
            clicked(&voice, false, "Adjuntar voz…")[..],
            [Message::ChooseFile]
        ));
        assert!(clicked(&voice, false, "Copiar guion").is_empty());
        assert!(clicked(&voice, false, "Escribir guion con IA").is_empty());
        assert!(matches!(
            clicked(&voice, true, "Escribir guion con IA")[..],
            [Message::Write]
        ));
    }

    #[test]
    fn a_script_is_shown_edited_and_copied_with_its_prompt() {
        let mut voice = Voice::default();
        voice.show(&VoiceScriptDto {
            script: "uno dos tres cuatro cinco".into(),
            directions: "Voz cercana".into(),
        });
        let mut screen = simulator(voice.view(true, Language::Spanish));
        assert!(screen.find("5 palabras · 2 s").is_ok());
        assert!(screen.find("Voz cercana").is_ok());
        drop(screen);
        assert!(matches!(
            clicked(&voice, true, "Copiar guion")[..],
            [Message::CopyScript]
        ));
        assert!(matches!(
            clicked(&voice, true, "Copiar prompt para tu IA de voz")[..],
            [Message::CopyPrompt]
        ));
        voice.edit(text_editor::Action::Edit(text_editor::Edit::Insert('Y')));
        assert!(voice.unsaved);
        assert_eq!(voice.written().script, "Yuno dos tres cuatro cinco");
        assert_eq!(voice.written().directions, "Voz cercana");
    }

    #[test]
    fn a_voice_without_captions_tells_why() {
        let missing = ServiceError::Unavailable {
            service: "speech".into(),
            retry_after_ms: None,
        };
        let notice = attached(Some(&missing), Language::Spanish);
        assert!(notice.contains("sin subtítulos") && notice.contains("modelo de voz"));
        assert_eq!(attached(None, Language::Spanish), "Voz añadida.");
    }
}
