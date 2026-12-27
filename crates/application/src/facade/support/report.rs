use super::Shared;
use crate::mapping;
use contracts::{LanguageDto, Result, size_label};
use domain::{Graphics, LogLine, SettingsFacts};
use std::fmt::Write as _;

const SHOWN_CALLS: usize = 50;

fn yes(language: LanguageDto, value: bool) -> &'static str {
    if value {
        language.pick("sí", "yes")
    } else {
        "no"
    }
}

fn section(title: &str, lines: impl IntoIterator<Item = String>) -> String {
    let mut text = format!("== {title} ==\n");
    for line in lines {
        text.push_str(&line);
        text.push('\n');
    }
    text.push('\n');
    text
}

fn graphics(found: Option<Graphics>, language: LanguageDto) -> String {
    let Some(found) = found else {
        return language
            .pick("ninguna utilizable", "none that can be used")
            .into();
    };
    let mut text = format!("{} · {}", found.name, found.backend);
    if !found.driver.is_empty() {
        let _ = write!(text, " · {}", found.driver);
    }
    if found.is_software {
        text.push_str(language.pick(" · por procesador", " · by the processor"));
    }
    text
}

fn settings(found: &SettingsFacts, limit: u64, language: LanguageDto) -> Vec<String> {
    let pick = |spanish, english| language.pick(spanish, english);
    vec![
        format!(
            "{}: {}",
            pick("Modelo de voz disponible", "Speech model available"),
            yes(language, found.has_speech_model)
        ),
        format!(
            "{}: {}",
            pick("Ollama en este equipo", "Ollama on this computer"),
            yes(language, found.is_ollama_local)
        ),
        format!(
            "{}: {}",
            pick("Avisa de versiones nuevas", "Announces new versions"),
            yes(language, found.announces_versions)
        ),
        format!(
            "{}: {}",
            pick("Atajos cambiados", "Changed shortcuts"),
            found.custom_shortcuts
        ),
        format!(
            "{}: {}",
            pick("Límite de copias ligeras", "Limit of light copies"),
            size_label(limit)
        ),
    ]
}

fn event(line: LogLine) -> String {
    let LogLine {
        at,
        level,
        origin,
        message,
        place,
    } = line;
    format!("{at} {level} {origin} {message} {place}")
        .trim_end()
        .to_owned()
}

impl Shared {
    pub(super) fn report(&self, language: LanguageDto) -> Result<String> {
        let pick = |spanish, english| language.pick(spanish, english);
        let machine = self.ports.machine.as_ref();
        let space = self.space();
        let projects = self
            .ports
            .projects
            .list()
            .map_err(mapping::storage("project"))?;
        let facts = [
            format!("{}: {}", pick("Versión", "Version"), machine.version()),
            format!("{}: {}", pick("Sistema", "System"), machine.system()),
            format!(
                "{}: {}",
                pick("Gráficos", "Graphics"),
                graphics(machine.graphics(), language)
            ),
            format!("FFmpeg: {}", machine.media_library()),
            format!("{}: {}", pick("Proyectos", "Projects"), projects.len()),
        ];
        let sizes = [
            (pick("Copias ligeras", "Light copies"), space.light_copies),
            (pick("Material de internet", "Web media"), space.web_media),
            (pick("Modelos de voz", "Speech models"), space.speech_models),
            (pick("Proyectos", "Projects"), space.projects),
            (pick("Registros", "Logs"), space.logs),
        ]
        .map(|(name, bytes)| format!("{name}: {}", size_label(bytes)));
        let calls = self.calls()?;
        let calls = calls
            .iter()
            .take(SHOWN_CALLS)
            .map(|call| format!("{} {}", moment(call.at_ms), call.line(language)));
        let log = machine.recent_log().into_iter().map(event);
        Ok([
            section(pick("Aplicación", "Application"), facts),
            section(
                pick("Ajustes", "Settings"),
                settings(&machine.settings(), space.light_copies_limit, language),
            ),
            section(pick("Espacio", "Space"), sizes),
            section(pick("Llamadas a la IA", "Calls to the AI"), calls),
            section(pick("Registro reciente", "Recent log"), log),
        ]
        .concat())
    }
}

fn moment(at_ms: u64) -> String {
    let seconds = at_ms / 1000;
    let (year, month, day) = date(seconds / 86_400);
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

const fn date(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::moment;

    #[test]
    fn moments_are_written_in_universal_time() {
        assert_eq!(moment(0), "1970-01-01T00:00:00Z");
        assert_eq!(moment(951_782_400_000), "2000-02-29T00:00:00Z");
        assert_eq!(moment(1_798_243_199_000), "2026-12-25T23:59:59Z");
    }
}
