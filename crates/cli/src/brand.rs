use crate::{CliError, Services, show};
use clap::Subcommand;
use contracts::BrandKitDto;
use std::io::Write;
use uuid::Uuid;

#[derive(Debug, Subcommand)]
pub enum BrandAction {
    #[command(about = "Muestra el kit de marca")]
    Show,
    #[command(about = "Cambia tu kit por el de un archivo .vebrand")]
    Import { file: String },
    #[command(about = "Guarda tu kit en un archivo .vebrand")]
    Export { file: String },
    #[command(about = "Pone en un proyecto los textos, el logo, la entrada y el cierre")]
    Apply { project: Uuid },
    #[command(about = "Quita la marca de un proyecto")]
    Remove { project: Uuid },
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: BrandAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        BrandAction::Show => describe(&services.brand().await?, out),
        BrandAction::Import { file } => describe(&services.import_brand(file).await?, out),
        BrandAction::Export { file } => Ok(services.export_brand(file).await?),
        BrandAction::Apply { project } => show(&*services.set_branded(project, true).await?, out),
        BrandAction::Remove { project } => show(&*services.set_branded(project, false).await?, out),
    }
}

fn describe(kit: &BrandKitDto, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    if kit.is_empty() {
        writeln!(out, "No hay kit de marca")?;
        return Ok(());
    }
    writeln!(out, "Marca: {}", kit.name)?;
    for color in &kit.colors {
        let [red, green, blue] = color.value;
        writeln!(out, "Color {}: #{red:02X}{green:02X}{blue:02X}", color.name)?;
    }
    for template in &kit.templates {
        writeln!(out, "Plantilla: {}", template.name)?;
    }
    let fonts = kit.fonts.iter().map(|file| ("Letra", file));
    let logos = kit.logos.iter().map(|file| ("Logo", file));
    let intro = kit.intro.iter().map(|file| ("Entrada", file));
    let outro = kit.outro.iter().map(|file| ("Cierre", file));
    for (kind, file) in fonts.chain(logos).chain(intro).chain(outro) {
        writeln!(out, "{kind}: {}", file.name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::BrandColorDto;

    fn said(kit: &BrandKitDto) -> String {
        let mut out = Vec::new();
        describe(kit, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn a_kit_is_listed_and_an_empty_one_is_told() {
        assert_eq!(said(&BrandKitDto::default()), "No hay kit de marca\n");
        let kit = BrandKitDto {
            name: "Prueba".into(),
            colors: vec![BrandColorDto {
                name: "Rojo".into(),
                value: [200, 16, 2],
            }],
            ..BrandKitDto::default()
        };
        assert_eq!(said(&kit), "Marca: Prueba\nColor Rojo: #C81002\n");
    }
}
