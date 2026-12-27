use super::*;
use contract_tests::FakeServices;
use iced_test::futures::futures::StreamExt;
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::{Action, task};
use iced_test::simulator;

struct Person {
    support: Support,
    services: SharedServices,
}

impl Person {
    fn new() -> Self {
        let services: SharedServices = Arc::new(FakeServices::default());
        let mut person = Self {
            support: Support::default(),
            services,
        };
        person.tell(Message::Shown(true));
        person
    }

    fn tell(&mut self, message: Message) {
        let task = self
            .support
            .update(&self.services, Language::Spanish, message);
        let Some(mut actions) = task::into_stream(task) else {
            return;
        };
        while let Some(action) = block_on(actions.next()) {
            if let Action::Output(message) = action {
                self.tell(message);
            }
        }
    }

    fn press(&mut self, label: &str) {
        let mut screen = simulator(self.support.view(Language::Spanish));
        screen.click(label).unwrap();
        let messages: Vec<_> = screen.into_messages().collect();
        for message in messages {
            self.tell(message);
        }
    }

    fn sees(&self, words: &str) -> bool {
        simulator(self.support.view(Language::Spanish))
            .find(words)
            .is_ok()
    }
}

#[test]
fn the_space_is_shown_and_the_light_copies_can_be_emptied() {
    let mut person = Person::new();
    assert!(person.sees("3.0 GB / 20.0 GB"));
    person.press("Vaciar copias ligeras");
    assert!(person.sees("Espacio liberado: 3.0 GB."));
    assert!(person.sees("0 KB / 20.0 GB"));
}

#[test]
fn web_media_is_removed_only_after_naming_it() {
    let mut person = Person::new();
    person.press("Ver los que no se usan…");
    assert!(person.sees("Mar-0a1b2c3d.webm (5.0 MB)"));
    person.press("No borrar nada");
    person.press("Ver los que no se usan…");
    person.press("Borrarlos");
    assert!(person.sees("Espacio liberado: 5.0 MB."));
    assert!(!person.sees("Ver los que no se usan…"));
}

#[test]
fn the_calls_to_the_ai_are_summed_up() {
    let person = Person::new();
    assert!(person.sees("Llamadas recientes: 1 · sin respuesta: 0 · tokens: 15"));
    assert!(person.sees("Borrador · en este equipo gemma · 1.5 s · 10 + 5 tokens · contestó"));
}

#[test]
fn the_diagnosis_is_seen_before_it_is_saved() {
    let mut person = Person::new();
    person.press("Exportar diagnóstico…");
    assert!(person.sees("== Demo =="));
    person.tell(Message::FileChosen(None));
    assert!(person.sees("== Demo =="));
    person.tell(Message::FileChosen(Some("report.txt".into())));
    assert!(person.sees("Diagnóstico guardado."));
}

#[test]
fn a_missing_graphics_card_is_explained() {
    let mut person = Person::new();
    assert_eq!(
        person.support.graphics_notices(Language::Spanish),
        [] as [&str; 0]
    );
    if let Some(found) = &mut person.support.found {
        found.graphics = Some(GraphicsDto {
            name: "Basic".into(),
            is_software: true,
        });
    }
    person.support.after_loss = true;
    let notices = person.support.graphics_notices(Language::Spanish);
    assert!(notices[0].contains("se ha abierto otra vez"));
    assert!(notices[1].contains("procesador"));
}
