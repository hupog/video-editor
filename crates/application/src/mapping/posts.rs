use contracts::{
    ContainerDto, LanguageDto, PlatformDto, PostDto, Preset, RatingDto, VideoCodecDto,
};
use domain::{Container, Encoding, Platform, Post, PostLanguage, Rating, VideoCodec};

pub(crate) const fn rating(rating: Rating) -> RatingDto {
    match rating {
        Rating::Liked => RatingDto::Liked,
        Rating::Disliked => RatingDto::Disliked,
    }
}

pub(crate) const fn rating_from(rating: RatingDto) -> Rating {
    match rating {
        RatingDto::Liked => Rating::Liked,
        RatingDto::Disliked => Rating::Disliked,
    }
}

const fn platform(platform: Platform) -> PlatformDto {
    match platform {
        Platform::TikTok => PlatformDto::TikTok,
        Platform::InstagramReels => PlatformDto::InstagramReels,
        Platform::YouTubeShorts => PlatformDto::YouTubeShorts,
        Platform::LinkedIn => PlatformDto::LinkedIn,
        Platform::YouTube => PlatformDto::YouTube,
    }
}

const fn platform_from(platform: PlatformDto) -> Platform {
    match platform {
        PlatformDto::TikTok => Platform::TikTok,
        PlatformDto::InstagramReels => Platform::InstagramReels,
        PlatformDto::YouTubeShorts => Platform::YouTubeShorts,
        PlatformDto::LinkedIn => Platform::LinkedIn,
        PlatformDto::YouTube => Platform::YouTube,
    }
}

pub(crate) fn post(post: Post) -> PostDto {
    PostDto {
        platform: platform(post.platform),
        language: match post.language {
            PostLanguage::Spanish => LanguageDto::Spanish,
            PostLanguage::English => LanguageDto::English,
        },
        title: post.title,
        description: post.description,
        hashtags: post.hashtags,
    }
}

pub(crate) fn post_from(post: PostDto) -> Post {
    Post {
        platform: platform_from(post.platform),
        language: match post.language {
            LanguageDto::Spanish => PostLanguage::Spanish,
            LanguageDto::English => PostLanguage::English,
        },
        title: post.title,
        description: post.description,
        hashtags: post.hashtags,
    }
}

pub(crate) const fn encoding(preset: &Preset) -> Encoding {
    Encoding {
        container: match preset.container {
            ContainerDto::Mp4 => Container::Mp4,
        },
        codec: match preset.codec {
            VideoCodecDto::H264 => VideoCodec::H264,
        },
        video_bit_rate: preset.video_bit_rate,
    }
}
