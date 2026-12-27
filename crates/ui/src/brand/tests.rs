use super::*;
use contract_tests::FakeServices;
use iced_test::simulator;

fn click<T: Clone + 'static>(view: Element<'_, T>, label: &str) -> Vec<T> {
    let mut screen = simulator(view);
    screen.click(label).unwrap();
    screen.into_messages().collect()
}

fn told(brand: &mut Brand, message: Message) {
    let services: SharedServices = Arc::new(FakeServices::default());
    drop(brand.update(&services, message));
}

fn file(name: &str) -> BrandFileDto {
    BrandFileDto {
        name: name.into(),
        file: format!("{name}.ttf"),
    }
}

fn press(brand: &mut Brand, label: &str) {
    for message in click(brand.page(Language::Spanish), label) {
        told(brand, message);
    }
}

fn shows(brand: &Brand, words: &str) -> bool {
    simulator(brand.page(Language::Spanish)).find(words).is_ok()
}

#[test]
fn a_kit_is_made_by_hand() {
    let mut brand = Brand::default();
    press(&mut brand, "Añadir color");
    told(&mut brand, Message::ColorTyped(0, "#0a1B2".into()));
    assert_eq!(brand.kit.colors[0].value, [255; 3]);
    told(&mut brand, Message::ColorTyped(0, "0a1B2c".into()));
    assert_eq!(brand.kit.colors[0].value, [10, 27, 44]);
    for _ in 0..2 {
        told(&mut brand, Message::FileAdded(Slot::Font, Ok(file("Mía"))));
    }
    assert_eq!(brand.kit.fonts.len(), 1);
    told(&mut brand, Message::TemplateAdded("Plantilla"));
    told(&mut brand, Message::CaptionsChosen(0, CaptionLook::Karaoke));
    assert_eq!(brand.kit.templates[0].name, "Plantilla 1");
    assert_eq!(brand.kit.templates[0].captions, CaptionLook::Karaoke);
    assert!(shows(&brand, "Hay cambios sin guardar."));
    told(&mut brand, Message::Saved(Ok(())));
    assert!(shows(&brand, "Kit guardado."));
}

#[test]
fn removing_a_font_leaves_no_template_that_needs_it() {
    let mut brand = Brand::default();
    told(&mut brand, Message::FileAdded(Slot::Font, Ok(file("Mía"))));
    told(&mut brand, Message::TemplateAdded("Plantilla"));
    let choice = font_choice(
        &brand.kit,
        &brand.kit.templates[0].style,
        Language::Spanish,
        |style| Message::TemplateChanged(0, style),
    );
    for message in click(choice, "Mía") {
        told(&mut brand, message);
    }
    assert_eq!(brand.kit.templates[0].style.font, Some(file("Mía")));
    told(&mut brand, Message::Removed(Part::Font(0)));
    assert_eq!(brand.kit.templates[0].style.font, None);
}

#[test]
fn importing_over_a_kit_asks_first() {
    let mut brand = Brand::default();
    told(&mut brand, Message::Named("Mía".into()));
    let chosen = Message::PackageChosen(Some("otra.vebrand".into()));
    told(&mut brand, chosen);
    press(&mut brand, "Cancelar");
    assert!(brand.package.is_none() && !brand.busy);
    assert_eq!(brand.kit.name, "Mía");
}

#[test]
fn a_failed_import_explains_why() {
    let mut brand = Brand::default();
    let reason = "the brand package is damaged".into();
    let failed = Message::Imported(Err(ServiceError::Invalid { reason }));
    told(&mut brand, failed);
    assert!(shows(
        &brand,
        "El archivo del kit está dañado. Pide que te lo envíen otra vez."
    ));
}

#[test]
fn a_project_switches_its_brand_and_uses_a_template() {
    let branded = crate::nested::tests::nested_timeline();
    let mut kit = BrandKitDto::default();
    let mut screen = simulator(switch(&kit, Some(&branded), Language::Spanish));
    assert!(screen.find("Quitar").is_err());
    drop(screen);
    kit.templates.push(BrandTemplateDto {
        name: "Titular".into(),
        style: TextStyleDto::default(),
        captions: CaptionLook::Word,
    });
    let removed = click(switch(&kit, Some(&branded), Language::Spanish), "Quitar");
    assert!(matches!(removed[..], [editor::Message::Branded(false)]));
    let used = click(template_choice(&kit, Language::Spanish).unwrap(), "Titular");
    assert!(matches!(
        used[..],
        [editor::Message::Edit(TimelineCommandDto::UseTextTemplate {
            captions: CaptionLook::Word,
            ..
        })]
    ));
}
