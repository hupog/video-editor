use crate::SharedServices;
use crate::focus::{button, choices, control};
use crate::style;
use crate::texts::Language;
use contracts::{AiConnectionDto, AiModelDto, AiSettingsDto, Result, ServiceError};
use iced::widget::{Column, Row, checkbox, column, container, row, scrollable, text, text_input};
use iced::{Center, Element, Fill, Task};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Job {
    Drafts,
    Changes,
    Posts,
}

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Loaded(Result<AiSettingsDto>),
    ModelsLoaded(AiConnectionDto, Result<Vec<String>>),
    ConsentLoaded(Result<bool>),
    ConsentChanged(bool),
    ConnectionChosen(Job, Option<AiConnectionDto>),
    ModelChosen(Job, String),
    OtherOpened(Job),
    OtherTyped(Job, String),
    Saved(Result<()>),
    Test(AiModelDto),
    Tested(AiModelDto, Result<u64>),
}

enum Check {
    Running,
    Passed(u64),
    Failed(ServiceError),
}

#[derive(Default)]
pub(crate) struct Assistants {
    settings: AiSettingsDto,
    models: HashMap<AiConnectionDto, Result<Vec<String>>>,
    pending: HashMap<Job, AiConnectionDto>,
    typing: HashMap<Job, String>,
    consent: bool,
    check: Option<(AiModelDto, Check)>,
    failure: Option<ServiceError>,
}

const CONNECTIONS: [AiConnectionDto; 4] = [
    AiConnectionDto::Local,
    AiConnectionDto::ClaudePlan,
    AiConnectionDto::ChatGptPlan,
    AiConnectionDto::ClaudeKey,
];

const fn label(connection: AiConnectionDto, language: Language) -> &'static str {
    match connection {
        AiConnectionDto::Local => language.pick("En este equipo", "On this computer"),
        AiConnectionDto::ClaudePlan => language.pick("Claude · suscripción", "Claude · plan"),
        AiConnectionDto::ChatGptPlan => language.pick("ChatGPT · suscripción", "ChatGPT · plan"),
        AiConnectionDto::ClaudeKey => language.pick("Claude · clave API", "Claude · API key"),
    }
}

const fn hint(connection: AiConnectionDto, language: Language) -> &'static str {
    match connection {
        AiConnectionDto::Local => language.pick(
            "Usa Ollama. No sale nada de tu equipo.",
            "Uses Ollama. Nothing leaves your computer.",
        ),
        AiConnectionDto::ClaudePlan => language.pick(
            "Usa Claude Code con tu sesión iniciada y gasta el cupo de tu plan. Envía a Anthropic lo que se dice en los vídeos, sus títulos y subtítulos, tu petición, tu perfil y las medidas y frases de tus vídeos de ejemplo.",
            "Uses Claude Code with your own sign-in and your plan's allowance. Sends what is said in the videos, their titles and captions, your request, your profile and the measures and lines of your example videos to Anthropic.",
        ),
        AiConnectionDto::ChatGptPlan => language.pick(
            "Usa Codex con tu sesión iniciada y gasta el cupo de tu plan. Envía a OpenAI lo que se dice en los vídeos, sus títulos y subtítulos, tu petición, tu perfil y las medidas y frases de tus vídeos de ejemplo.",
            "Uses Codex with your own sign-in and your plan's allowance. Sends what is said in the videos, their titles and captions, your request, your profile and the measures and lines of your example videos to OpenAI.",
        ),
        AiConnectionDto::ClaudeKey => language.pick(
            "Se paga por uso con la clave de ANTHROPIC_API_KEY. Envía a Anthropic lo que se dice en los vídeos, sus títulos y subtítulos, tu petición, tu perfil y las medidas y frases de tus vídeos de ejemplo.",
            "Pay per use with the key in ANTHROPIC_API_KEY. Sends what is said in the videos, their titles and captions, your request, your profile and the measures and lines of your example videos to Anthropic.",
        ),
    }
}

fn remedy(connection: AiConnectionDto, error: &ServiceError, language: Language) -> String {
    let text = match (connection, error) {
        (AiConnectionDto::Local, ServiceError::Unavailable { .. }) => language.pick(
            "Ollama no responde. Ábrelo y vuelve a probar.",
            "Ollama does not answer. Open it and try again.",
        ),
        (AiConnectionDto::ClaudePlan, ServiceError::Unauthorized) => language.pick(
            "La sesión no está iniciada o ha caducado. Abre una terminal, escribe «claude auth login» y vuelve a probar.",
            "You are signed out or the sign-in expired. Run “claude auth login” in a terminal and try again.",
        ),
        (AiConnectionDto::ChatGptPlan, ServiceError::Unauthorized) => language.pick(
            "La sesión no está iniciada o ha caducado. Abre una terminal, escribe «codex login» y vuelve a probar.",
            "You are signed out or the sign-in expired. Run “codex login” in a terminal and try again.",
        ),
        (AiConnectionDto::ClaudeKey, ServiceError::Unauthorized) => language.pick(
            "Falta la clave ANTHROPIC_API_KEY o no es válida.",
            "The ANTHROPIC_API_KEY key is missing or not valid.",
        ),
        (
            AiConnectionDto::ClaudePlan | AiConnectionDto::ChatGptPlan,
            ServiceError::Unavailable { .. },
        ) => language.pick(
            "El programa no está instalado o has agotado el cupo de tu plan por ahora.",
            "The program is not installed or your plan's allowance is used up for now.",
        ),
        (_, ServiceError::NotFound { .. }) => language.pick(
            "Ese modelo no existe o no lo tienes disponible. Elige otro.",
            "That model does not exist or is not available to you. Pick another one.",
        ),
        _ => return language.error(error),
    };
    text.into()
}

impl Assistants {
    pub(crate) fn load(services: &SharedServices) -> Task<Message> {
        let chosen = Arc::clone(services);
        let consent = Arc::clone(services);
        let models = CONNECTIONS.map(|connection| {
            let services = Arc::clone(services);
            Task::perform(
                async move { services.ai_models(connection).await },
                move |models| Message::ModelsLoaded(connection, models),
            )
        });
        Task::batch(models.into_iter().chain([
            Task::perform(async move { chosen.ai_settings().await }, Message::Loaded),
            Task::perform(
                async move { consent.cloud_consent().await },
                Message::ConsentLoaded,
            ),
        ]))
    }

    const fn chosen(&self, job: Job) -> Option<&AiModelDto> {
        match job {
            Job::Drafts => self.settings.drafts.as_ref(),
            Job::Changes => self.settings.changes.as_ref(),
            Job::Posts => self.settings.posts.as_ref(),
        }
    }

    fn connection(&self, job: Job) -> Option<AiConnectionDto> {
        let saved = || self.chosen(job).map(|chosen| chosen.connection);
        self.pending.get(&job).copied().or_else(saved)
    }

    pub(crate) fn summary(&self, job: Job, language: Language) -> String {
        self.chosen(job).map_or_else(
            || self.without_choice(job, language).into(),
            |chosen| format!("{} · {}", label(chosen.connection, language), chosen.model),
        )
    }

    const fn without_choice(&self, job: Job, language: Language) -> &'static str {
        if matches!(job, Job::Posts) && !self.settings.is_off() {
            language.pick(
                "La de los borradores, con un modelo más ligero si lo hay",
                "The one for drafts, with a lighter model if there is one",
            )
        } else {
            language.pick("Sin IA", "No AI")
        }
    }

    fn choose(
        &mut self,
        services: &SharedServices,
        job: Job,
        chosen: Option<AiModelDto>,
    ) -> Task<Message> {
        self.typing.remove(&job);
        self.pending.remove(&job);
        match job {
            Job::Drafts => self.settings.drafts = chosen,
            Job::Changes => self.settings.changes = chosen,
            Job::Posts => self.settings.posts = chosen,
        }
        let services = Arc::clone(services);
        let settings = self.settings.clone();
        Task::perform(
            async move { services.save_ai_settings(settings).await },
            Message::Saved,
        )
    }

    pub(crate) fn update(&mut self, services: &SharedServices, message: Message) -> Task<Message> {
        match message {
            Message::Loaded(Ok(settings)) => self.settings = settings,
            Message::ModelsLoaded(connection, models) => {
                self.models.insert(connection, models);
            }
            Message::ConsentLoaded(Ok(consent)) => self.consent = consent,
            Message::ConsentChanged(granted) => {
                let services = Arc::clone(services);
                return Task::perform(
                    async move {
                        services.set_cloud_consent(granted).await?;
                        services.cloud_consent().await
                    },
                    Message::ConsentLoaded,
                );
            }
            Message::ConnectionChosen(job, None) => return self.choose(services, job, None),
            Message::ConnectionChosen(job, Some(connection)) => {
                self.typing.remove(&job);
                self.pending.insert(job, connection);
                let services = Arc::clone(services);
                return Task::perform(
                    async move { services.ai_models(connection).await },
                    move |models| Message::ModelsLoaded(connection, models),
                );
            }
            Message::ModelChosen(job, model) => {
                let model = model.trim().to_owned();
                let connection = self.connection(job);
                if let Some(connection) = connection.filter(|_| !model.is_empty()) {
                    return self.choose(services, job, Some(AiModelDto { connection, model }));
                }
            }
            Message::OtherOpened(job) => {
                if self.typing.remove(&job).is_none() {
                    self.typing.insert(job, String::new());
                }
            }
            Message::OtherTyped(job, value) => {
                self.typing.insert(job, value);
            }
            Message::Saved(Ok(())) => self.failure = None,
            Message::Saved(Err(error))
            | Message::Loaded(Err(error))
            | Message::ConsentLoaded(Err(error)) => self.failure = Some(error),
            Message::Test(model) => {
                self.check = Some((model.clone(), Check::Running));
                let services = Arc::clone(services);
                let tested = model.clone();
                return Task::perform(
                    async move { services.test_ai(model).await },
                    move |result| Message::Tested(tested.clone(), result),
                );
            }
            Message::Tested(model, result) => {
                if self
                    .check
                    .as_ref()
                    .is_some_and(|(current, _)| *current == model)
                {
                    let check = match result {
                        Ok(elapsed) => Check::Passed(elapsed),
                        Err(error) => Check::Failed(error),
                    };
                    self.check = Some((model, check));
                }
            }
        }
        Task::none()
    }

    pub(crate) fn view(&self, language: Language) -> Element<'_, Message> {
        let pick = |spanish, english| language.pick(spanish, english);
        let mut content = column![
            text(pick(
                "Elige qué IA hace cada cosa. Los cambios se guardan solos.",
                "Choose which AI does each thing. Changes are saved automatically.",
            ))
            .size(12)
            .style(style::muted),
        ]
        .spacing(18);
        if let Some(error) = &self.failure {
            content = content.push(
                container(text(language.error(error)).size(12))
                    .padding(8)
                    .style(style::notice),
            );
        }
        content = content
            .push(self.job(
                Job::Drafts,
                pick("Crear borradores", "Create drafts"),
                language,
            ))
            .push(self.job(
                Job::Changes,
                pick(
                    "Aplicar los cambios que pides",
                    "Apply the changes you ask for",
                ),
                language,
            ))
            .push(self.job(
                Job::Posts,
                pick(
                    "Escribir el título, la descripción y los hashtags",
                    "Write the title, the description and the hashtags",
                ),
                language,
            ))
            .push(fixed(
                pick("Transcribir lo que se dice", "Transcribe speech"),
                pick(
                    "Whisper, siempre en este equipo. El audio no sale de aquí.",
                    "Whisper, always on this computer. The audio stays here.",
                ),
            ))
            .push(fixed(
                pick("Generar voces", "Generate voices"),
                pick(
                    "Todavía no está disponible. Se hará con un servicio online que elegirás aquí.",
                    "Not available yet. It will use an online service that you will choose here.",
                ),
            ))
            .push(
                control(
                    checkbox(self.consent)
                        .label(pick(
                            "Permitir enviar textos y números a la IA en la nube. Nunca imágenes, vídeos ni sonido",
                            "Allow sending text and numbers to the cloud assistant. Never pictures, videos or sound",
                        ))
                        .on_toggle(Message::ConsentChanged)
                        .size(16)
                        .text_size(12),
                )
                .press(Some(Message::ConsentChanged(!self.consent))),
            );
        scrollable(content.padding([0, 12])).height(Fill).into()
    }

    fn job(&self, job: Job, title: &'static str, language: Language) -> Element<'_, Message> {
        let connection = self.connection(job);
        let off = chip(
            self.without_choice(job, language).into(),
            connection.is_none(),
            Message::ConnectionChosen(job, None),
        );
        let connections = CONNECTIONS
            .iter()
            .fold(Row::new().spacing(6), |list, option| {
                list.push(chip(
                    label(*option, language).into(),
                    connection == Some(*option),
                    Message::ConnectionChosen(job, Some(*option)),
                ))
            });
        let view = Column::new()
            .spacing(8)
            .push(text(title).size(14))
            .push(choices(connections.push(off).wrap().vertical_spacing(6)));
        let Some(connection) = connection else {
            return view.into();
        };
        let chosen = self
            .chosen(job)
            .filter(|chosen| chosen.connection == connection);
        let view = view
            .push(
                text(hint(connection, language))
                    .size(12)
                    .style(style::muted),
            )
            .push(self.models(job, connection, chosen, language));
        match chosen {
            Some(chosen) => view.push(self.test(chosen, language)).into(),
            None => view.into(),
        }
    }

    fn models(
        &self,
        job: Job,
        connection: AiConnectionDto,
        chosen: Option<&AiModelDto>,
        language: Language,
    ) -> Element<'_, Message> {
        let found = self.models.get(&connection);
        let known = match found {
            Some(Ok(models)) => models.as_slice(),
            _ => &[],
        };
        let current = chosen.map(|chosen| &chosen.model);
        let own = current.filter(|model| !known.contains(model)).cloned();
        let models = known
            .iter()
            .cloned()
            .chain(own)
            .fold(Row::new().spacing(6), |list, model| {
                let active = current == Some(&model);
                list.push(chip(
                    model.clone(),
                    active,
                    Message::ModelChosen(job, model),
                ))
            })
            .push(chip(
                language.pick("Otro…", "Other…").into(),
                self.typing.contains_key(&job),
                Message::OtherOpened(job),
            ));
        let title = if chosen.is_some() {
            text(language.pick("Modelo", "Model")).style(style::muted)
        } else {
            text(language.pick("Elige un modelo para terminar", "Choose a model to finish"))
                .style(text::primary)
        };
        let mut view = Column::new().spacing(8).push(title.size(12));
        if let Some(Err(error)) = found {
            view = view.push(
                text(remedy(connection, error, language))
                    .size(12)
                    .style(text::danger),
            );
        }
        view = view.push(models.wrap().vertical_spacing(6));
        if let Some(value) = self.typing.get(&job) {
            view = view.push(
                text_input(
                    language.pick(
                        "Nombre del modelo, y pulsa Intro",
                        "Model name, then press Enter",
                    ),
                    value,
                )
                .on_input(move |value| Message::OtherTyped(job, value))
                .on_submit(Message::ModelChosen(job, value.clone()))
                .size(13),
            );
        }
        view.into()
    }

    fn test(&self, chosen: &AiModelDto, language: Language) -> Element<'_, Message> {
        let check = self
            .check
            .as_ref()
            .filter(|(model, _)| model == chosen)
            .map(|(_, check)| check);
        let running = matches!(check, Some(Check::Running));
        let (result, tone): (_, fn(&iced::Theme) -> text::Style) = match check {
            None => (String::new(), style::muted),
            Some(Check::Running) => (language.pick("Probando…", "Testing…").into(), style::muted),
            Some(Check::Passed(elapsed)) => (
                format!(
                    "{} ({}.{} s)",
                    language.pick("Funciona", "It works"),
                    elapsed / 1000,
                    elapsed % 1000 / 100
                ),
                text::success,
            ),
            Some(Check::Failed(error)) => {
                (remedy(chosen.connection, error, language), text::danger)
            }
        };
        row![
            button(text(language.pick("Probar", "Test")).size(12))
                .style(style::quiet)
                .on_press_maybe((!running).then(|| Message::Test(chosen.clone()))),
            text(result).size(12).style(tone).width(Fill),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    }
}

fn fixed<'a>(title: &'static str, detail: &'static str) -> Element<'a, Message> {
    column![
        text(title).size(14),
        text(detail).size(12).style(style::muted),
    ]
    .spacing(6)
    .into()
}

fn chip<'a>(label: String, active: bool, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn model(connection: AiConnectionDto, model: &str) -> AiModelDto {
        AiModelDto {
            connection,
            model: model.into(),
        }
    }

    fn assistants() -> Assistants {
        let plan = model(AiConnectionDto::ClaudePlan, "sonnet");
        Assistants {
            settings: AiSettingsDto {
                drafts: Some(plan.clone()),
                changes: Some(model(AiConnectionDto::ChatGptPlan, "gpt-5.6-terra")),
                posts: None,
            },
            models: HashMap::from([
                (
                    AiConnectionDto::ClaudePlan,
                    Ok(vec!["sonnet".into(), "opus".into()]),
                ),
                (
                    AiConnectionDto::ChatGptPlan,
                    Ok(vec!["gpt-5.6-terra".into()]),
                ),
            ]),
            check: Some((plan, Check::Passed(2216))),
            ..Assistants::default()
        }
    }

    fn clicked(assistants: &Assistants, label: &str) -> Vec<Message> {
        let mut screen = simulator(assistants.view(Language::Spanish));
        screen.click(label).unwrap();
        screen.into_messages().collect()
    }

    #[test]
    fn connections_and_models_are_chosen_with_a_click() {
        let assistants = assistants();
        assert!(matches!(
            clicked(&assistants, "En este equipo")[..],
            [Message::ConnectionChosen(
                Job::Drafts,
                Some(AiConnectionDto::Local)
            )]
        ));
        assert!(matches!(
            &clicked(&assistants, "opus")[..],
            [Message::ModelChosen(Job::Drafts, model)] if model == "opus"
        ));
        assert!(matches!(
            &clicked(&assistants, "Probar")[..],
            [Message::Test(model)] if model.model == "sonnet"
        ));
        let mut screen = simulator(assistants.view(Language::Spanish));
        assert!(screen.find("Funciona (2.2 s)").is_ok());
    }

    #[test]
    fn an_expired_sign_in_explains_how_to_fix_it() {
        let mut assistants = assistants();
        let codex = model(AiConnectionDto::ChatGptPlan, "gpt-5.6-terra");
        assistants.check = Some((codex, Check::Failed(ServiceError::Unauthorized)));
        let help = remedy(
            AiConnectionDto::ChatGptPlan,
            &ServiceError::Unauthorized,
            Language::Spanish,
        );
        assert!(help.contains("codex login"));
        let mut screen = simulator(assistants.view(Language::Spanish));
        assert!(screen.find(help.as_str()).is_ok());
    }

    #[test]
    fn a_connection_is_saved_only_after_choosing_a_model() {
        let mut assistants = assistants();
        assistants
            .pending
            .insert(Job::Drafts, AiConnectionDto::ChatGptPlan);
        assert_eq!(
            assistants.chosen(Job::Drafts).unwrap().connection,
            AiConnectionDto::ClaudePlan
        );
        let mut screen = simulator(assistants.view(Language::Spanish));
        assert!(screen.find("Elige un modelo para terminar").is_ok());
        assert!(matches!(
            &clicked(&assistants, "gpt-5.6-terra")[..],
            [Message::ModelChosen(Job::Drafts, _)]
        ));
    }
}
