use crate::error::Result;
use crate::model::LanguageDto;
use crate::platforms::PlatformDto;
use crate::web::{CreditDto, credits_block};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const LONGEST_HASHTAG: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostDto {
    pub platform: PlatformDto,
    pub language: LanguageDto,
    pub title: String,
    pub description: String,
    pub hashtags: Vec<String>,
}

pub fn letters(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn hashtags<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in words {
        let tag: String = word
            .chars()
            .filter(|letter| letter.is_alphanumeric() || *letter == '_')
            .take(LONGEST_HASHTAG)
            .collect();
        let is_known = found
            .iter()
            .any(|known| known.to_lowercase() == tag.to_lowercase());
        if !tag.is_empty() && !is_known {
            found.push(tag);
        }
    }
    found
}

impl PostDto {
    pub const fn empty(platform: PlatformDto, language: LanguageDto) -> Self {
        Self {
            platform,
            language,
            title: String::new(),
            description: String::new(),
            hashtags: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.trim().is_empty()
            && self.description.trim().is_empty()
            && self.hashtags.is_empty()
    }

    pub fn hashtag_line(&self) -> String {
        let tags: Vec<_> = self.hashtags.iter().map(|tag| format!("#{tag}")).collect();
        tags.join(" ")
    }

    pub fn owed(&self, credits: &[CreditDto]) -> Option<String> {
        let missing = credits
            .iter()
            .filter(|credit| credit.needs_attribution())
            .map(CreditDto::line)
            .filter(|line| !self.description.contains(line.as_str()));
        credits_block(missing, self.language)
    }

    pub fn text(&self, credits: &[CreditDto]) -> String {
        let has_own_title = self.platform.preset().title_letters.is_some();
        let title = if has_own_title { "" } else { self.title.trim() };
        let hashtags = self.hashtag_line();
        let owed = self.owed(credits).unwrap_or_default();
        [title, self.description.trim(), &hashtags, &owed]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[async_trait]
pub trait PostService: Send + Sync {
    async fn write_post(
        &self,
        project: Uuid,
        platform: PlatformDto,
        language: LanguageDto,
    ) -> Result<crate::model::JobId>;
    async fn posts(&self, project: Uuid) -> Result<Vec<PostDto>>;
    async fn save_post(&self, project: Uuid, post: PostDto) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::LicenseTermsDto;

    fn credit(title: &str, terms: LicenseTermsDto) -> CreditDto {
        CreditDto {
            title: title.into(),
            author: "Ana".into(),
            license: "CC BY 4.0".into(),
            license_url: String::new(),
            origin_url: String::new(),
            terms,
        }
    }

    fn post(platform: PlatformDto) -> PostDto {
        PostDto {
            platform,
            language: LanguageDto::Spanish,
            title: "Cierra antes".into(),
            description: "Así lo hace Laura.".into(),
            hashtags: hashtags(["#Finanzas", "cierre contable", "finanzas", "##"]),
        }
    }

    #[test]
    fn the_title_opens_the_text_only_where_there_is_no_field_for_it() {
        assert_eq!(
            post(PlatformDto::TikTok).text(&[]),
            "Cierra antes\n\nAsí lo hace Laura.\n\n#Finanzas #cierrecontable"
        );
        assert_eq!(
            post(PlatformDto::YouTube).text(&[]),
            "Así lo hace Laura.\n\n#Finanzas #cierrecontable"
        );
    }

    #[test]
    fn owed_credits_are_added_once_and_free_ones_are_left_out() {
        let owed = credit("olas", LicenseTermsDto::Attribution);
        let credits = [credit("libre", LicenseTermsDto::Free), owed.clone()];
        let mut post = post(PlatformDto::LinkedIn);
        let text = post.text(&credits);
        assert!(text.ends_with("«olas» · Ana · CC BY 4.0"));
        assert!(text.contains("Material de otros autores") && !text.contains("libre"));
        post.description = owed.line();
        assert_eq!(post.owed(&credits), None);
    }
}
