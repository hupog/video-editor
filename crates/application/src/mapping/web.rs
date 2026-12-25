use super::{internal, invalid};
use contracts::{
    CreditDto, LicenseTermsDto, ServiceError, WebItemDto, WebKindDto, WebPageDto, WebQueryDto,
    WebSourceDto,
};
use domain::{
    Credit, LicenseTerms, MediaKind, TimeCode, WebError, WebItem, WebPage, WebQuery, WebSource,
};

pub(crate) fn credit(credit: &Credit) -> CreditDto {
    CreditDto {
        title: credit.title.clone(),
        author: credit.author.clone(),
        license: credit.license.clone(),
        license_url: credit.license_url.clone(),
        origin_url: credit.origin_url.clone(),
        terms: match credit.terms {
            LicenseTerms::Free => LicenseTermsDto::Free,
            LicenseTerms::Attribution => LicenseTermsDto::Attribution,
            LicenseTerms::ShareAlike => LicenseTermsDto::ShareAlike,
        },
    }
}

const fn kind_from(kind: WebKindDto) -> MediaKind {
    match kind {
        WebKindDto::Image => MediaKind::Image,
        WebKindDto::Video => MediaKind::Video,
        WebKindDto::Audio => MediaKind::Audio,
    }
}

pub(crate) fn query(query: WebQueryDto) -> WebQuery {
    WebQuery {
        text: query.text,
        kind: kind_from(query.kind),
        source: match query.source {
            WebSourceDto::Commons => WebSource::Commons,
            WebSourceDto::Openverse => WebSource::Openverse,
        },
        page: query.page.max(1),
    }
}

pub(crate) fn page(page: WebPage) -> WebPageDto {
    let item = |item: WebItem| WebItemDto {
        credit: credit(&item.credit),
        kind: match item.kind {
            MediaKind::Image => WebKindDto::Image,
            MediaKind::Video => WebKindDto::Video,
            MediaKind::Audio => WebKindDto::Audio,
        },
        file_url: item.file_url,
        preview_url: item.preview_url,
        width: item.width,
        height: item.height,
        duration_ticks: item.duration.map(TimeCode::ticks),
        bytes: item.bytes,
    };
    WebPageDto {
        items: page.items.into_iter().map(item).collect(),
        more: page.more,
    }
}

pub(crate) fn item_from(item: WebItemDto) -> WebItem {
    WebItem {
        credit: Credit {
            title: item.credit.title,
            author: item.credit.author,
            license: item.credit.license,
            license_url: item.credit.license_url,
            origin_url: item.credit.origin_url,
            terms: match item.credit.terms {
                LicenseTermsDto::Free => LicenseTerms::Free,
                LicenseTermsDto::Attribution => LicenseTerms::Attribution,
                LicenseTermsDto::ShareAlike => LicenseTerms::ShareAlike,
            },
        },
        kind: kind_from(item.kind),
        file_url: item.file_url,
        preview_url: item.preview_url,
        width: item.width,
        height: item.height,
        duration: item.duration_ticks.map(TimeCode::from_ticks),
        bytes: item.bytes,
    }
}

pub(crate) fn failure(error: &WebError) -> ServiceError {
    let unavailable = |service: &str| ServiceError::Unavailable {
        service: service.into(),
        retry_after_ms: None,
    };
    match error {
        WebError::Offline => unavailable("web"),
        WebError::Busy => unavailable("web-busy"),
        WebError::Unexpected(reason) => {
            tracing::warn!(reason, "a web source did not answer as expected");
            unavailable("web-source")
        }
        WebError::TooLarge => invalid("the web file is too large"),
        WebError::WrongKind => invalid("this file is not supported: it is not what the site says"),
        failed @ WebError::Disk(_) => internal(failed),
    }
}
