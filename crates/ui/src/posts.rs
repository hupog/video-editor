use crate::SharedServices;
use crate::focus::{button, choices};
use crate::style;
use crate::texts::Language;
use contracts::{CreditDto, LanguageDto, PlatformDto, PostDto, Result, hashtags, letters};
use iced::widget::{Column, Row, column, row, text, text_editor, text_input};
use iced::{Element, Fill, Task};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<Vec<PostDto>>),
    PlatformChosen(PlatformDto),
    LanguageChosen(LanguageDto),
    Write,
    TitleTyped(String),
    Edited(text_editor::Action),
    HashtagsTyped(String),
    Saved(Result<()>),
    CopyTitle,
    CopyText,
    CreditsReady(Result<Vec<CreditDto>>),
}

pub(crate) struct Posts {
    stored: Vec<PostDto>,
    platform: PlatformDto,
    language: LanguageDto,
    title: String,
    description: text_editor::Content,
    hashtags: String,
    unsaved: Vec<PlatformDto>,
    saving: bool,
}

pub(crate) fn platforms<'a>(chosen: impl Fn(PlatformDto) -> bool) -> Row<'a, PlatformDto> {
    PlatformDto::ALL
        .into_iter()
        .fold(Row::new().spacing(6), |list, platform| {
            list.push(chip(platform.preset().name, chosen(platform), platform))
        })
}

fn chip<'a, Message: Clone + 'a>(
    label: &'static str,
    active: bool,
    message: Message,
) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

impl Posts {
    pub(crate) fn new(language: Language) -> Self {
        Self {
            stored: Vec::new(),
            platform: PlatformDto::TikTok,
            language: language.into(),
            title: String::new(),
            description: text_editor::Content::new(),
            hashtags: String::new(),
            unsaved: Vec::new(),
            saving: false,
        }
    }

    pub(crate) fn load(services: &SharedServices, project: Uuid) -> Task<Message> {
        let services = Arc::clone(services);
        Task::perform(
            async move { services.posts(project).await },
            Message::Loaded,
        )
    }

    pub(crate) const fn target(&self) -> (PlatformDto, LanguageDto) {
        (self.platform, self.language)
    }

    fn known(&self, platform: PlatformDto) -> Option<&PostDto> {
        self.stored.iter().find(|post| post.platform == platform)
    }

    pub(crate) const fn has_any(&self) -> bool {
        !self.stored.is_empty()
    }

    pub(crate) fn show_all(&mut self, posts: Vec<PostDto>) {
        self.stored = posts;
        let platform = if self.known(self.platform).is_some() {
            self.platform
        } else {
            let first = self.stored.first();
            first.map_or(self.platform, |post| post.platform)
        };
        self.choose(platform);
    }

    pub(crate) fn show(&mut self, post: PostDto) {
        let platform = post.platform;
        self.stored.retain(|known| known.platform != platform);
        self.stored.push(post);
        self.unsaved.retain(|unsaved| *unsaved != platform);
        if platform == self.platform {
            self.choose(platform);
        }
    }

    pub(crate) fn choose(&mut self, platform: PlatformDto) {
        self.platform = platform;
        let known = self.known(platform).cloned();
        let post = known.unwrap_or_else(|| PostDto::empty(platform, self.language));
        self.language = post.language;
        self.hashtags = post.hashtag_line();
        self.description = text_editor::Content::with_text(&post.description);
        self.title = post.title;
    }

    fn written(&self) -> PostDto {
        PostDto {
            platform: self.platform,
            language: self.language,
            title: self.title.trim().into(),
            description: self.description.text().trim_end().into(),
            hashtags: hashtags(self.hashtags.split_whitespace()),
        }
    }

    fn remember(&mut self) {
        let post = self.written();
        let platform = post.platform;
        self.stored.retain(|known| known.platform != platform);
        self.stored.push(post);
        if !self.unsaved.contains(&platform) {
            self.unsaved.push(platform);
        }
    }

    pub(crate) fn edit(&mut self, message: Message) {
        match message {
            Message::PlatformChosen(platform) => self.choose(platform),
            Message::LanguageChosen(language) => {
                self.language = language;
                if self.known(self.platform).is_some() {
                    self.remember();
                }
            }
            Message::TitleTyped(title) => {
                self.title = title;
                self.remember();
            }
            Message::HashtagsTyped(hashtags) => {
                self.hashtags = hashtags;
                self.remember();
            }
            Message::Edited(action) => {
                let changes = action.is_edit();
                self.description.perform(action);
                if changes {
                    self.remember();
                }
            }
            _ => {}
        }
    }

    pub(crate) fn save(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        if self.saving {
            return Task::none();
        }
        let Some(platform) = self.unsaved.pop() else {
            return Task::none();
        };
        self.saving = true;
        self.store(platform, services, project)
    }

    pub(crate) fn saved(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        self.saving = false;
        self.save(services, project)
    }

    pub(crate) fn flush(&mut self, services: &SharedServices, project: Uuid) -> Task<Message> {
        let unsaved = std::mem::take(&mut self.unsaved);
        let saves = unsaved
            .into_iter()
            .map(|platform| self.store(platform, services, project));
        Task::batch(saves.collect::<Vec<_>>())
    }

    fn store(
        &self,
        platform: PlatformDto,
        services: &SharedServices,
        project: Uuid,
    ) -> Task<Message> {
        let Some(post) = self.known(platform).cloned() else {
            return Task::none();
        };
        let services = Arc::clone(services);
        Task::perform(
            async move { services.save_post(project, post).await },
            Message::Saved,
        )
    }

    pub(crate) fn copied_title(&self) -> String {
        self.written().title
    }

    pub(crate) fn copied_text(
        &self,
        credits: &[CreditDto],
        language: Language,
    ) -> (String, String) {
        let post = self.written();
        let content = post.text(credits);
        let mut told: String = if post.owed(credits).is_some() {
            language.pick(
                "Texto copiado, con los créditos que hay que poner.",
                "Text copied, with the credits you must include.",
            )
        } else {
            language.pick("Texto copiado.", "Text copied.")
        }
        .into();
        if let Some(excess) = excess(&post, &content, language) {
            told.push(' ');
            told.push_str(&excess);
        }
        (content, told)
    }

    pub(crate) fn view(&self, can_write: bool, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let note = |content: &'static str| text(content).size(11).style(style::muted);
        let action = |label, message: Option<Message>| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::quiet)
                .on_press_maybe(message)
        };
        let post = self.written();
        let content = post.text(&[]);
        let has_own_title = self.platform.preset().title_letters.is_some();
        let platforms = platforms(|platform| platform == self.platform)
            .wrap()
            .vertical_spacing(6);
        let languages = [
            ("Español", LanguageDto::Spanish),
            ("English", LanguageDto::English),
        ]
        .into_iter()
        .fold(Row::new().spacing(6), |list, (label, option)| {
            let message = Message::LanguageChosen(option);
            list.push(chip(label, option == self.language, message))
        });
        let mut copies = Row::new().spacing(8);
        if has_own_title {
            copies = copies.push(action(
                pick("Copiar título", "Copy title"),
                (!post.title.is_empty()).then_some(Message::CopyTitle),
            ));
        }
        let copies = copies.push(action(
            pick("Copiar texto", "Copy text"),
            (!content.is_empty()).then_some(Message::CopyText),
        ));
        let mut view = column![
            text(pick("Texto para publicar", "Text to publish"))
                .size(13)
                .style(style::muted),
            choices(Element::from(platforms).map(Message::PlatformChosen)),
            choices(languages),
            action(
                pick("Escribir texto con IA", "Write text with AI"),
                can_write.then_some(Message::Write)
            ),
            note(pick(
                "Usa lo que se dice y se lee en el vídeo, tu última petición y tu perfil. Sustituye el texto actual de esta plataforma.",
                "Uses what is said and shown in the video, your last request and your profile. Replaces the current text of this platform.",
            )),
            text_input(pick("Título", "Title"), &self.title)
                .on_input(Message::TitleTyped)
                .size(13),
            text_editor(&self.description)
                .placeholder(pick("Descripción", "Description"))
                .on_action(Message::Edited)
                .height(140)
                .size(13),
            text_input(pick("#hashtags", "#hashtags"), &self.hashtags)
                .on_input(Message::HashtagsTyped)
                .size(13),
        ]
        .spacing(8);
        if let Some(excess) = excess(&post, &content, language) {
            view = view.push(text(excess).size(11).style(text::warning));
        }
        let view: Column<'_, Message> = view.push(row![copies]);
        view.push(note(if has_own_title {
            pick(
                "«Copiar texto» lleva la descripción, los hashtags y los créditos obligatorios. La aplicación no publica nada.",
                "“Copy text” has the description, the hashtags and the credits you must include. The application publishes nothing.",
            )
        } else {
            pick(
                "«Copiar texto» lleva el título como primera línea, la descripción, los hashtags y los créditos obligatorios. La aplicación no publica nada.",
                "“Copy text” has the title as the first line, the description, the hashtags and the credits you must include. The application publishes nothing.",
            )
        }))
        .width(Fill)
        .into()
    }
}

fn excess(post: &PostDto, content: &str, language: Language) -> Option<String> {
    let preset = post.platform.preset();
    let title = preset.title_letters.map(|most| (&post.title[..], most));
    let (length, most) = title
        .into_iter()
        .chain([(content, preset.text_letters)])
        .map(|(text, most)| (letters(text), most))
        .find(|(length, most)| length > most)?;
    Some(format!(
        "{} {length} {} {} {} {most}.",
        language.pick("Tiene", "It has"),
        language.pick("caracteres y", "characters and"),
        preset.name,
        language.pick("admite", "accepts"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::LicenseTermsDto;
    use iced_test::simulator;

    fn post(platform: PlatformDto, title: &str) -> PostDto {
        PostDto {
            title: title.into(),
            description: "Así lo hace Laura.".into(),
            hashtags: vec!["finanzas".into()],
            ..PostDto::empty(platform, LanguageDto::Spanish)
        }
    }

    fn clicked(posts: &Posts, label: &str) -> Vec<Message> {
        let mut screen = simulator(posts.view(true, Language::Spanish));
        screen.click(label).unwrap();
        screen.into_messages().collect()
    }

    #[test]
    fn each_platform_keeps_its_own_text() {
        let mut posts = Posts::new(Language::Spanish);
        posts.show_all(vec![post(PlatformDto::YouTube, "Uno")]);
        assert_eq!(posts.target().0, PlatformDto::YouTube);
        posts.edit(Message::TitleTyped("Dos".into()));
        let [message] = &clicked(&posts, "TikTok")[..] else {
            panic!("one message");
        };
        posts.edit(message.clone());
        assert_eq!(posts.title, "");
        posts.edit(Message::HashtagsTyped("#a b".into()));
        assert_eq!(posts.unsaved, [PlatformDto::YouTube, PlatformDto::TikTok]);
        posts.edit(Message::PlatformChosen(PlatformDto::YouTube));
        assert_eq!(
            (&posts.title[..], &posts.hashtags[..]),
            ("Dos", "#finanzas")
        );
    }

    #[test]
    fn a_text_written_for_another_platform_does_not_replace_the_one_on_screen() {
        let mut posts = Posts::new(Language::Spanish);
        posts.show(post(PlatformDto::TikTok, "Uno"));
        posts.show(post(PlatformDto::LinkedIn, "Dos"));
        assert_eq!(posts.title, "Uno");
        posts.show(post(PlatformDto::TikTok, "Tres"));
        assert_eq!(posts.title, "Tres");
    }

    #[test]
    fn the_copied_text_has_the_credits_and_tells_when_it_is_too_long() {
        let mut posts = Posts::new(Language::Spanish);
        assert!(clicked(&posts, "Copiar texto").is_empty());
        posts.show(post(PlatformDto::TikTok, "Uno"));
        assert!(matches!(
            clicked(&posts, "Copiar texto")[..],
            [Message::CopyText]
        ));
        let credit = CreditDto {
            title: "Olas".into(),
            author: "Ana".into(),
            license: "CC BY 4.0".into(),
            license_url: String::new(),
            origin_url: String::new(),
            terms: LicenseTermsDto::Attribution,
        };
        let (content, told) = posts.copied_text(&[credit], Language::Spanish);
        assert!(content.starts_with("Uno\n\n") && content.contains("Olas"));
        assert!(told.contains("créditos") && !told.contains("admite"));
        posts.edit(Message::TitleTyped("a".repeat(2300)));
        let (_, told) = posts.copied_text(&[], Language::Spanish);
        assert!(told.contains("TikTok admite 2200"));
    }
}
