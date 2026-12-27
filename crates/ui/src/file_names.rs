const REFUSED: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

pub(crate) fn suggested(name: &str) -> String {
    let is_refused = |letter: char| letter.is_control() || REFUSED.contains(&letter);
    let name = name.replace(is_refused, "-");
    name.trim_matches([' ', '.']).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_name_becomes_a_name_that_every_system_accepts() {
        assert_eq!(suggested("Boda de Ana"), "Boda de Ana");
        assert_eq!(suggested("Oferta 3/4: ¿qué?"), "Oferta 3-4- ¿qué-");
        assert_eq!(suggested("Roma\\Venecia\na|b"), "Roma-Venecia-a-b");
        assert_eq!(suggested("..\\.. fin... "), "-.. fin");
    }
}
