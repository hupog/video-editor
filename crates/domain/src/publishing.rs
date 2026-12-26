use crate::ids::ProjectId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    Liked,
    Disliked,
}

pub type Ratings = HashMap<ProjectId, Rating>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    TikTok,
    InstagramReels,
    YouTubeShorts,
    LinkedIn,
    YouTube,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostLanguage {
    Spanish,
    English,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    pub platform: Platform,
    pub language: PostLanguage,
    pub title: String,
    pub description: String,
    pub hashtags: Vec<String>,
}
