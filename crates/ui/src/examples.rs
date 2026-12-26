use crate::SharedServices;
use crate::focus::button;
use crate::style;
use crate::texts::Language;
use contracts::{
    ExampleChoiceDto, ExampleDto, JobId, JobOutcome, JobState, JobStatusDto, RatingDto, Result,
    ServiceError,
};
use iced::widget::{Column, column, container, progress_bar, row, scrollable, text};
use iced::{Center, Element, Fill, Task};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

const LIST_HEIGHT: f32 = 260.0;
const LONGEST_REQUEST: usize = 90;

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<Vec<ExampleDto>>),
    ListToggled,
    Chosen(ExampleChoiceDto),
    ChooseFile,
    FileChosen(Option<PathBuf>),
    Adding(Result<JobId>),
    Advanced(JobStatusDto),
    Stop(JobId),
    Forget(Uuid),
    Rated(Uuid, Option<RatingDto>),
    RatingClosed,
}

#[derive(Default)]
pub(crate) struct Examples {
    known: Vec<ExampleDto>,
    choice: ExampleChoiceDto,
    is_open: bool,
    adding: Option<(JobId, f32)>,
    failure: Option<ServiceError>,
    is_asking: bool,
}

impl Examples {
    pub(crate) fn load(services: &SharedServices) -> Task<Message> {
        let services = Arc::clone(services);
        Task::perform(async move { services.examples().await }, Message::Loaded)
    }

    pub(crate) const fn choice(&self) -> ExampleChoiceDto {
        self.choice
    }

    fn show(&mut self, known: Vec<ExampleDto>) {
        if let ExampleChoiceDto::Like(chosen) = self.choice
            && !known
                .iter()
                .any(|example| example.id == chosen && is_model(example))
        {
            self.choice = ExampleChoiceDto::Similar;
        }
        self.known = known;
    }

    pub(crate) fn update(&mut self, services: &SharedServices, message: Message) -> Task<Message> {
        let services = Arc::clone(services);
        match message {
            Message::Loaded(Ok(known)) => self.show(known),
            Message::ListToggled => self.is_open = !self.is_open,
            Message::Chosen(choice) => self.choice = choice,
            Message::ChooseFile => {
                self.failure = None;
                return Task::perform(choose_video(), Message::FileChosen);
            }
            Message::FileChosen(Some(path)) => {
                let path = path.to_string_lossy().into_owned();
                return Task::perform(
                    async move { services.add_example(path).await },
                    Message::Adding,
                );
            }
            Message::FileChosen(None) => {}
            Message::Adding(Ok(job)) => {
                self.adding = Some((job, 0.0));
                return Task::future(async move { services.watch(job).await }).then(|updates| {
                    match updates {
                        Ok(updates) => Task::stream(updates).map(Message::Advanced),
                        Err(error) => Task::done(Message::Adding(Err(error))),
                    }
                });
            }
            Message::Advanced(status) => return self.advanced(status, &services),
            Message::Stop(job) => {
                return Task::future(async move { services.cancel(job).await }).discard();
            }
            Message::Forget(example) => {
                self.failure = None;
                let change = async move {
                    services.forget_example(example).await?;
                    services.examples().await
                };
                return Task::perform(change, Message::Loaded);
            }
            Message::RatingClosed => self.is_asking = false,
            Message::Rated(example, rating) => {
                self.failure = None;
                let change = async move {
                    services.rate_example(example, rating).await?;
                    services.examples().await
                };
                return Task::perform(change, Message::Loaded);
            }
            Message::Loaded(Err(error)) | Message::Adding(Err(error)) => self.failed(error),
        }
        Task::none()
    }

    pub(crate) const fn ask_rating(&mut self) {
        self.is_asking = true;
    }

    pub(crate) fn question(
        &self,
        project: Uuid,
        language: Language,
    ) -> Option<Element<'_, Message>> {
        let exported = self.known.iter().find(|example| example.id == project)?;
        let told = match exported.rating {
            None => language.pick(
                "¿Te gusta cómo ha quedado? Es opcional y enseña a la IA.",
                "Do you like the result? It is optional and teaches the assistant.",
            ),
            Some(RatingDto::Liked) => language.pick(
                "Contará más en los próximos borradores. Pulsa otra vez para quitarlo.",
                "It will count more in the next drafts. Press again to remove it.",
            ),
            Some(RatingDto::Disliked) => language.pick(
                "No servirá de ejemplo para otros borradores. Pulsa otra vez para quitarlo.",
                "It will not be an example for other drafts. Press again to remove it.",
            ),
        };
        self.is_asking.then(|| {
            row![
                text(told).size(12).style(style::muted),
                thumbs(exported, language),
                action("✕", Message::RatingClosed),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        })
    }

    fn failed(&mut self, error: ServiceError) {
        self.adding = None;
        self.failure = Some(error);
    }

    fn advanced(&mut self, status: JobStatusDto, services: &SharedServices) -> Task<Message> {
        match status.state {
            JobState::Queued => {}
            JobState::Running { progress } => self.adding = Some((status.id, progress)),
            JobState::Failed { error } => self.failed(error),
            JobState::Cancelled => self.adding = None,
            JobState::Succeeded { outcome } => {
                self.adding = None;
                if let JobOutcome::ExampleAdded { .. } = outcome {
                    return Self::load(services);
                }
            }
        }
        Task::none()
    }

    pub(crate) fn page(&self, language: Language) -> Element<'_, Message> {
        let intro = note(language.pick(
            "Cada vídeo que exportas y los que añadas aquí enseñan tu estilo a la IA: ritmo, subtítulos, títulos y transiciones. De un vídeo añadido solo se mide lo que se puede comprobar: planos y palabras.",
            "Every video you export and the ones you add here teach your style to the assistant: pace, captions, titles and transitions. Only what can be checked is measured in an added video: shots and words.",
        ));
        column![
            intro,
            self.adder(language),
            scrollable(self.list(false, language).padding([0, 12])).height(Fill),
            note(privacy(language)),
        ]
        .spacing(12)
        .into()
    }

    pub(crate) fn picker(&self, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let option = |label: &'static str, choice| {
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(self.choice == choice))
                .on_press(Message::Chosen(choice))
        };
        let chosen = self.known.iter().find(|example| self.is_chosen(example));
        let label = chosen.map_or_else(
            || pick("Elegir un ejemplo…", "Choose an example…").to_owned(),
            |example| format!("{} «{}»", pick("Como", "Like"), example.name),
        );
        let choices = row![
            option(
                pick("Los más parecidos", "The most similar"),
                ExampleChoiceDto::Similar
            ),
            option(pick("Ninguno", "None"), ExampleChoiceDto::None),
            button(text(label).size(12))
                .padding([4, 10])
                .style(style::toggle(chosen.is_some()))
                .on_press(Message::ListToggled),
        ]
        .spacing(6)
        .wrap()
        .vertical_spacing(6);
        let mut content = column![
            text(pick("Vídeos de ejemplo", "Example videos"))
                .size(12)
                .style(style::muted),
            choices,
        ]
        .spacing(6);
        if self.is_open {
            let list = scrollable(self.list(true, language).padding([0, 12]).width(Fill));
            content = content
                .push(container(list).max_height(LIST_HEIGHT))
                .push(self.adder(language));
        }
        content.push(note(privacy(language))).into()
    }

    fn is_chosen(&self, example: &ExampleDto) -> bool {
        self.choice == ExampleChoiceDto::Like(example.id)
    }

    fn adder(&self, language: Language) -> Element<'_, Message> {
        let mut content = Column::new().spacing(6);
        content = match self.adding {
            Some((job, progress)) => content.push(
                row![
                    note(language.pick("Midiendo el vídeo…", "Measuring the video…")),
                    progress_bar(0.0..=1.0, progress).girth(6),
                    action(language.pick("Cancelar", "Cancel"), Message::Stop(job)),
                ]
                .spacing(8)
                .align_y(Center),
            ),
            None => content.push(action(
                language.pick(
                    "Añadir un vídeo que te guste…",
                    "Add a video that you like…",
                ),
                Message::ChooseFile,
            )),
        };
        if let Some(error) = &self.failure {
            content = content.push(text(language.error(error)).size(12));
        }
        content.into()
    }

    fn list(&self, can_choose: bool, language: Language) -> Column<'_, Message> {
        if self.known.is_empty() {
            return column![note(language.pick(
                "Todavía no hay ninguno. Se guardan al exportar.",
                "There are none yet. They are kept when you export.",
            ))];
        }
        self.known
            .iter()
            .fold(Column::new().spacing(12), |list, example| {
                list.push(self.entry(example, can_choose, language))
            })
    }

    fn entry<'a>(
        &'a self,
        example: &'a ExampleDto,
        can_choose: bool,
        language: Language,
    ) -> Element<'a, Message> {
        let origin = if example.is_project {
            language.pick("exportado", "exported")
        } else {
            language.pick("añadido", "added")
        };
        let mut actions = row![].spacing(6);
        if can_choose && is_model(example) {
            actions = actions.push(
                button(text(language.pick("Hazlo como este", "Make it like this")).size(12))
                    .padding([4, 10])
                    .style(style::toggle(self.is_chosen(example)))
                    .on_press(Message::Chosen(ExampleChoiceDto::Like(example.id))),
            );
        }
        actions = actions.push(action(
            language.pick("Borrar", "Delete"),
            Message::Forget(example.id),
        ));
        if example.is_project {
            actions = actions.push(thumbs(example, language));
        }
        let mut content = column![
            text(format!("{} ({origin})", example.name)).size(13),
            text(example.measures(language.into()))
                .size(11)
                .style(style::muted),
        ]
        .spacing(4);
        if !example.brief.trim().is_empty() {
            content = content.push(
                text(format!("«{}»", shortened(example.brief.trim())))
                    .size(11)
                    .style(style::muted),
            );
        }
        content.push(actions).into()
    }
}

fn is_model(example: &ExampleDto) -> bool {
    example.rating != Some(RatingDto::Disliked)
}

fn thumbs<'a>(example: &ExampleDto, language: Language) -> Element<'a, Message> {
    let thumb = |label: &'static str, rating| {
        let is_given = example.rating == Some(rating);
        button(text(label).size(12))
            .padding([4, 10])
            .style(style::toggle(is_given))
            .on_press(Message::Rated(example.id, (!is_given).then_some(rating)))
    };
    row![
        thumb(language.pick("👍 Me gusta", "👍 Like"), RatingDto::Liked),
        thumb(
            language.pick("👎 No me gusta", "👎 Dislike"),
            RatingDto::Disliked
        ),
    ]
    .spacing(6)
    .into()
}

fn shortened(request: &str) -> String {
    let mut letters = request.chars();
    let mut start: String = letters.by_ref().take(LONGEST_REQUEST).collect();
    if letters.next().is_some() {
        start.push('…');
    }
    start
}

const fn privacy(language: Language) -> &'static str {
    language.pick(
        "Se guardan en tu equipo. Con una IA en la nube, de cada ejemplo usado salen sus medidas, la petición con la que se hizo y sus frases de inicio y final. Nunca el vídeo, el sonido ni el nombre.",
        "They are kept on your computer. With a cloud assistant, the measures of each example used, the request it was made with and its opening and closing lines are sent. Never the video, the sound or the name.",
    )
}

fn note(content: &str) -> Element<'_, Message> {
    text(content)
        .size(11)
        .style(style::muted)
        .width(Fill)
        .into()
}

fn action(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::quiet)
        .on_press(message)
        .into()
}

async fn choose_video() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .add_filter("Vídeo", &["mp4", "mov", "mkv", "webm", "avi", "m4v"])
        .pick_file()
        .await
        .map(|file| file.path().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn example(name: &str, is_project: bool) -> ExampleDto {
        ExampleDto {
            id: Uuid::now_v7(),
            name: name.into(),
            brief: "Un anuncio corto".into(),
            is_project,
            seconds: 30.0,
            shots: 10,
            shot_seconds: 3.0,
            cuts_per_minute: 18.0,
            captions: None,
            titles: None,
            transitions: None,
            words_per_minute: None,
            rating: None,
        }
    }

    fn clicked(view: Element<'_, Message>, label: &str) -> Vec<Message> {
        let mut screen = simulator(view);
        screen.click(label).unwrap();
        screen.into_messages().collect()
    }

    fn known(names: &[ExampleDto]) -> Examples {
        let mut examples = Examples::default();
        examples.show(names.to_vec());
        examples
    }

    #[test]
    fn every_stored_example_is_shown_and_can_be_deleted() {
        let video = example("reel.mp4", false);
        let examples = known(std::slice::from_ref(&video));
        let mut screen = simulator(examples.page(Language::Spanish));
        assert!(screen.find("reel.mp4 (añadido)").is_ok());
        assert!(screen.find("«Un anuncio corto»").is_ok());
        assert!(
            screen
                .find("30 s · 10 planos de 3,0 s · 18 cortes por minuto")
                .is_ok()
        );
        assert!(screen.find("Hazlo como este").is_err());
        drop(screen);
        let messages = clicked(examples.page(Language::Spanish), "Borrar");
        assert!(matches!(messages[..], [Message::Forget(id)] if id == video.id));
    }

    #[test]
    fn an_example_can_be_picked_for_a_draft_until_it_is_deleted() {
        let project = example("Demo", true);
        let mut examples = known(std::slice::from_ref(&project));
        let messages = clicked(examples.picker(Language::Spanish), "Elegir un ejemplo…");
        assert!(matches!(messages[..], [Message::ListToggled]));
        examples.is_open = true;
        let messages = clicked(examples.picker(Language::Spanish), "Hazlo como este");
        let [Message::Chosen(choice)] = messages[..] else {
            panic!("{messages:?}");
        };
        examples.choice = choice;
        assert_eq!(examples.choice(), ExampleChoiceDto::Like(project.id));
        let mut screen = simulator(examples.picker(Language::Spanish));
        assert!(screen.find("Como «Demo»").is_ok());
        drop(screen);
        examples.show(Vec::new());
        assert_eq!(examples.choice(), ExampleChoiceDto::Similar);
    }

    #[test]
    fn an_exported_video_is_asked_once_and_its_rating_can_be_changed_or_removed() {
        let mut project = example("Demo", true);
        let mut examples = known(std::slice::from_ref(&project));
        assert!(examples.question(project.id, Language::Spanish).is_none());
        examples.ask_rating();
        let press = |examples: &Examples, label| {
            let bar = examples.question(project.id, Language::Spanish).unwrap();
            clicked(bar, label)
        };
        assert!(matches!(
            press(&examples, "👍 Me gusta")[..],
            [Message::Rated(id, Some(RatingDto::Liked))] if id == project.id
        ));
        project.rating = Some(RatingDto::Liked);
        examples.show(vec![project.clone()]);
        assert!(matches!(
            press(&examples, "👍 Me gusta")[..],
            [Message::Rated(_, None)]
        ));
        assert!(matches!(
            press(&examples, "👎 No me gusta")[..],
            [Message::Rated(_, Some(RatingDto::Disliked))]
        ));
        assert!(matches!(press(&examples, "✕")[..], [Message::RatingClosed]));
    }

    #[test]
    fn a_disliked_video_cannot_be_chosen_as_an_example() {
        let mut project = example("Demo", true);
        let mut examples = known(std::slice::from_ref(&project));
        examples.choice = ExampleChoiceDto::Like(project.id);
        examples.is_open = true;
        project.rating = Some(RatingDto::Disliked);
        examples.show(vec![project]);
        assert_eq!(examples.choice(), ExampleChoiceDto::Similar);
        let mut screen = simulator(examples.picker(Language::Spanish));
        assert!(screen.find("Hazlo como este").is_err());
        assert!(screen.find("👎 No me gusta").is_ok());
    }

    #[test]
    fn a_failed_video_explains_why_and_another_can_be_added() {
        let mut examples = known(&[]);
        examples.adding = Some((JobId(Uuid::now_v7()), 0.4));
        let messages = clicked(examples.page(Language::Spanish), "Cancelar");
        assert!(matches!(messages[..], [Message::Stop(_)]));
        examples.failed(ServiceError::Invalid {
            reason: "the example must be a video".into(),
        });
        let mut screen = simulator(examples.page(Language::Spanish));
        assert!(screen.find("El ejemplo tiene que ser un vídeo.").is_ok());
        assert!(screen.find("Añadir un vídeo que te guste…").is_ok());
    }
}
