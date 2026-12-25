use crate::SharedServices;
use crate::focus::button;
use crate::style;
use crate::texts::Language;
use crate::timeline::clock;
use contracts::{
    AssetDto, CreditDto, JobId, LicenseTermsDto, Result, WebItemDto, WebKindDto, WebPageDto,
    WebQueryDto, WebSourceDto,
};
use iced::widget::image::Handle;
use iced::widget::{Column, Space, column, row, scrollable, text, text_input};
use iced::{Element, Fill, Task};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

const PICTURE_WIDTH: u32 = 84;
const PICTURE_HEIGHT: u32 = 56;

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Shown(bool),
    Typed(String),
    KindChosen(WebKindDto),
    SourceChosen(WebSourceDto),
    Search,
    More,
    Found(u64, Result<WebPageDto>),
    Picture(String, Result<Vec<u8>>),
    Add(usize),
    Adding(Result<JobId>),
    CopyCredits,
    CreditsReady(Result<Vec<CreditDto>>),
    Exported(Result<Vec<CreditDto>>),
}

#[derive(Default)]
pub(crate) struct Search {
    pub(crate) shown: bool,
    text: String,
    kind: WebKindDto,
    source: WebSourceDto,
    asked: Option<WebQueryDto>,
    searching: bool,
    turn: u64,
    items: Vec<WebItemDto>,
    more: bool,
    pictures: HashMap<String, Handle>,
    error: Option<String>,
}

impl Search {
    pub(crate) fn update(
        &mut self,
        event: Event,
        services: &SharedServices,
        project: Uuid,
        language: Language,
    ) -> Task<Event> {
        match event {
            Event::Shown(shown) => self.shown = shown,
            Event::Typed(value) => self.text = value,
            Event::KindChosen(kind) => {
                self.kind = kind;
                if kind == WebKindDto::Video {
                    self.source = WebSourceDto::Commons;
                }
                self.forget();
            }
            Event::SourceChosen(source) => {
                self.source = source;
                self.forget();
            }
            Event::Search if !self.text.trim().is_empty() => {
                self.forget();
                let query = WebQueryDto {
                    text: self.text.clone(),
                    kind: self.kind,
                    source: self.source,
                    page: 1,
                };
                return self.ask(query, services);
            }
            Event::More if !self.searching => {
                if let Some(mut query) = self.asked.clone() {
                    query.page += 1;
                    return self.ask(query, services);
                }
            }
            Event::Found(turn, found) if turn == self.turn => {
                self.searching = false;
                match found {
                    Ok(page) => return self.show(page, services),
                    Err(error) => {
                        self.error = Some(language.error(&error));
                        if let Some(query) = &mut self.asked {
                            query.page -= 1;
                        }
                    }
                }
            }
            Event::Picture(address, Ok(content)) => {
                self.pictures.insert(address, Handle::from_bytes(content));
            }
            Event::Add(index) => {
                if let Some(item) = self.items.get(index).cloned() {
                    let services = Arc::clone(services);
                    return Task::perform(
                        async move { services.add_from_web(project, item).await },
                        Event::Adding,
                    );
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn forget(&mut self) {
        self.turn += 1;
        self.asked = None;
        self.searching = false;
        self.items.clear();
        self.pictures.clear();
        self.more = false;
        self.error = None;
    }

    fn ask(&mut self, query: WebQueryDto, services: &SharedServices) -> Task<Event> {
        self.searching = true;
        self.error = None;
        self.asked = Some(query.clone());
        let turn = self.turn;
        let services = Arc::clone(services);
        Task::perform(
            async move { services.search_web(query).await },
            move |found| Event::Found(turn, found),
        )
    }

    fn show(&mut self, page: WebPageDto, services: &SharedServices) -> Task<Event> {
        let pictures = page.items.iter().filter_map(|item| {
            let address = item.preview_url.clone()?;
            let services = Arc::clone(services);
            let asked = address.clone();
            Some(Task::perform(
                async move { services.web_picture(asked).await },
                move |found| Event::Picture(address.clone(), found),
            ))
        });
        let tasks = Task::batch(pictures.collect::<Vec<_>>());
        self.items.extend(page.items);
        self.more = page.more;
        tasks
    }

    pub(crate) fn view<'a>(
        &'a self,
        assets: &'a [AssetDto],
        language: Language,
    ) -> Element<'a, Event> {
        let ready = !self.text.trim().is_empty() && !self.searching;
        let kinds = [
            (WebKindDto::Image, language.pick("Imagen", "Image")),
            (WebKindDto::Video, language.pick("Vídeo", "Video")),
            (WebKindDto::Audio, language.pick("Audio", "Audio")),
        ];
        let kinds = kinds
            .into_iter()
            .fold(row![].spacing(4), |list, (kind, label)| {
                list.push(option(
                    label,
                    kind == self.kind,
                    Some(Event::KindChosen(kind)),
                ))
            });
        let openverse = (self.kind != WebKindDto::Video)
            .then_some(Event::SourceChosen(WebSourceDto::Openverse));
        let sources = row![
            option(
                "Wikimedia Commons",
                self.source == WebSourceDto::Commons,
                Some(Event::SourceChosen(WebSourceDto::Commons)),
            ),
            option(
                "Openverse",
                self.source == WebSourceDto::Openverse,
                openverse
            ),
        ]
        .spacing(4);
        column![
            text_input(
                language.pick("Olas, piano, ciudad…", "Waves, piano, city…"),
                &self.text
            )
            .on_input(Event::Typed)
            .on_submit_maybe(ready.then_some(Event::Search))
            .size(13),
            kinds.wrap().vertical_spacing(4),
            sources.wrap().vertical_spacing(4),
            text(about(self.source, language))
                .size(11)
                .style(style::muted),
            button(text(language.pick("Buscar", "Search")).size(12))
                .style(style::chosen)
                .on_press_maybe(ready.then_some(Event::Search)),
            scrollable(self.results(assets, language)).height(Fill),
        ]
        .spacing(8)
        .into()
    }

    fn results<'a>(&'a self, assets: &'a [AssetDto], language: Language) -> Element<'a, Event> {
        let mut list = Column::new().spacing(10);
        for (index, item) in self.items.iter().enumerate() {
            let picture = item
                .preview_url
                .as_ref()
                .and_then(|address| self.pictures.get(address));
            let is_added = assets.iter().any(|asset| {
                asset
                    .credit
                    .as_ref()
                    .is_some_and(|credit| credit.origin_url == item.credit.origin_url)
            });
            list = list.push(result(index, item, picture, is_added, language));
        }
        if let Some(error) = &self.error {
            list = list.push(text(error).size(12).style(text::danger));
        } else if self.searching {
            list = list.push(note(language.pick("Buscando…", "Searching…")));
        } else if self.asked.is_some() && self.items.is_empty() {
            list = list.push(note(language.pick(
                "No hay nada con una licencia que sirva. Prueba con otras palabras o en inglés.",
                "Nothing has a suitable license. Try other words.",
            )));
        }
        if self.more && !self.searching {
            list = list.push(
                button(text(language.pick("Más resultados", "More results")).size(12))
                    .style(style::quiet)
                    .on_press(Event::More),
            );
        }
        list.into()
    }
}

fn note(content: &str) -> Element<'_, Event> {
    text(content).size(12).style(style::muted).into()
}

fn option(label: &str, active: bool, event: Option<Event>) -> Element<'_, Event> {
    button(text(label).size(11))
        .padding([3, 8])
        .style(style::toggle(active))
        .on_press_maybe(event)
        .into()
}

const fn about(source: WebSourceDto, language: Language) -> &'static str {
    match source {
        WebSourceDto::Commons => language.pick(
            "Solo material que permite vender y modificar. La licencia no cubre a las personas ni las marcas que salgan.",
            "Only material you may sell and change. The license does not cover people or brands in it.",
        ),
        WebSourceDto::Openverse => language.pick(
            "Hecho con la API de Openverse, que no respalda ni certifica esta aplicación. Admite pocas búsquedas al día (unas 10). Solo material que permite vender y modificar; comprueba la licencia en su página.",
            "Made with the Openverse API, which does not endorse or certify this application. It allows few searches a day (about 10). Only material you may sell and change; check the license on its page.",
        ),
    }
}

const fn duty(terms: LicenseTermsDto, language: Language) -> &'static str {
    match terms {
        LicenseTermsDto::Free => {
            language.pick("Libre: no hace falta citar", "Free: no credit needed")
        }
        LicenseTermsDto::Attribution => {
            language.pick("Hay que citar al autor", "You must credit the author")
        }
        LicenseTermsDto::ShareAlike => language.pick(
            "Hay que citar al autor y publicar tu vídeo con esta misma licencia",
            "You must credit the author and publish your video under this same license",
        ),
    }
}

fn facts(item: &WebItemDto) -> String {
    let size = (item.width > 0).then(|| format!("{}×{}", item.width, item.height));
    let length = item.duration_ticks.map(clock);
    let weight = item.bytes.map(|bytes| match bytes >> 20 {
        0 => format!("{} KB", bytes.div_ceil(1024)),
        megabytes => format!("{megabytes} MB"),
    });
    [size, length, weight]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn result<'a>(
    index: usize,
    item: &'a WebItemDto,
    picture: Option<&Handle>,
    is_added: bool,
    language: Language,
) -> Element<'a, Event> {
    let picture: Element<'_, Event> = match picture {
        Some(handle) => iced::widget::image(handle.clone())
            .width(PICTURE_WIDTH)
            .height(PICTURE_HEIGHT)
            .into(),
        None => Space::new()
            .width(PICTURE_WIDTH)
            .height(PICTURE_HEIGHT)
            .into(),
    };
    let add = if is_added {
        language.pick("Ya está en Medios", "Already in Media")
    } else {
        language.pick("Añadir", "Add")
    };
    row![
        picture,
        column![
            text(&item.credit.title).size(12),
            text(credit_line(&item.credit)).size(11).style(style::muted),
            text(duty(item.credit.terms, language)).size(11),
            text(facts(item)).size(11).style(style::muted),
            button(text(add).size(11))
                .padding([3, 7])
                .style(style::quiet)
                .on_press_maybe((!is_added).then_some(Event::Add(index))),
        ]
        .width(Fill)
        .spacing(4),
    ]
    .spacing(8)
    .into()
}

pub(crate) fn credit_line(credit: &CreditDto) -> String {
    if credit.author.is_empty() {
        credit.license.clone()
    } else {
        format!("{} · {}", credit.license, credit.author)
    }
}

pub(crate) fn credits_text(credits: &[CreditDto], language: Language) -> Option<String> {
    let lines: Vec<_> = credits.iter().map(CreditDto::line).collect();
    let title = language.pick(
        "Material de otros autores, editado para este vídeo:",
        "Material by other authors, edited for this video:",
    );
    (!lines.is_empty()).then(|| format!("{title}\n{}", lines.join("\n")))
}

pub(crate) fn export_duty(credits: &[CreditDto], language: Language) -> Option<&'static str> {
    if !credits.iter().any(CreditDto::needs_attribution) {
        return None;
    }
    let same_license = credits
        .iter()
        .any(|credit| credit.terms == LicenseTermsDto::ShareAlike);
    Some(if same_license {
        language.pick(
            "Al publicarlo tienes que poner los créditos y usar la misma licencia que el material «SA» (compartir igual).",
            "When you publish it you must include the credits and use the same license as the «SA» (share alike) material.",
        )
    } else {
        language.pick(
            "Al publicarlo tienes que poner los créditos de los autores.",
            "When you publish it you must include the authors' credits.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    fn credit(terms: LicenseTermsDto) -> CreditDto {
        CreditDto {
            title: "Olas".into(),
            author: "Ana".into(),
            license: "CC BY 4.0".into(),
            license_url: "https://creativecommons.org/licenses/by/4.0".into(),
            origin_url: "https://example.org/olas".into(),
            terms,
        }
    }

    fn search() -> Search {
        Search {
            text: "olas".into(),
            items: vec![WebItemDto {
                credit: credit(LicenseTermsDto::ShareAlike),
                kind: WebKindDto::Video,
                file_url: "https://example.org/olas.webm".into(),
                preview_url: None,
                width: 1920,
                height: 1080,
                duration_ticks: None,
                bytes: Some(3 << 20),
            }],
            ..Search::default()
        }
    }

    #[test]
    fn each_result_tells_its_author_and_duties_and_can_be_added() {
        let search = search();
        let mut page = simulator(search.view(&[], Language::Spanish));
        for shown in [
            "CC BY 4.0 · Ana",
            "Hay que citar al autor y publicar tu vídeo con esta misma licencia",
            "1920×1080 · 3 MB",
        ] {
            assert!(page.find(shown).is_ok(), "{shown}");
        }
        page.click("Añadir").unwrap();
        assert!(matches!(
            page.into_messages().collect::<Vec<_>>()[..],
            [Event::Add(0)]
        ));
    }

    #[test]
    fn nothing_is_asked_until_the_button_is_pressed() {
        let search = search();
        let mut page = simulator(search.view(&[], Language::Spanish));
        page.click("Audio").unwrap();
        page.click("Buscar").unwrap();
        let events: Vec<_> = page.into_messages().collect();
        assert!(matches!(
            events[..],
            [Event::KindChosen(WebKindDto::Audio), Event::Search]
        ));
        let empty = Search::default();
        let mut page = simulator(empty.view(&[], Language::Spanish));
        page.click("Buscar").unwrap();
        assert_eq!(page.into_messages().count(), 0);
    }

    #[test]
    fn credits_are_only_demanded_when_a_license_needs_them() {
        let free = [credit(LicenseTermsDto::Free)];
        assert_eq!(export_duty(&free, Language::Spanish), None);
        let same = [free[0].clone(), credit(LicenseTermsDto::ShareAlike)];
        assert!(export_duty(&same, Language::Spanish).is_some_and(|duty| duty.contains("misma")));
        assert_eq!(credits_text(&[], Language::Spanish), None);
        let written = credits_text(&same, Language::Spanish).unwrap();
        assert_eq!(written.lines().count(), 3);
    }
}
