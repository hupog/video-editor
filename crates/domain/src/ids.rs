use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

macro_rules! identifiers {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            pub fn generate() -> Self {
                Self(Uuid::now_v7())
            }

            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            pub const fn as_uuid(&self) -> &Uuid {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }
    )+};
}

identifiers!(
    ProjectId,
    SequenceId,
    AssetId,
    TrackId,
    ClipId,
    LinkId,
    MarkerId,
    ExampleId,
    EffectId,
    ColorStepId,
    GroupId,
    VersionId,
);

impl ClipId {
    #[must_use]
    pub fn split_at(&self, ticks: i64) -> Self {
        Self(Uuid::new_v5(&self.0, &ticks.to_be_bytes()))
    }
}

impl ClipId {
    #[must_use]
    pub fn within(&self, holder: Self) -> Self {
        Self(Uuid::new_v5(&holder.0, self.0.as_bytes()))
    }
}

impl TrackId {
    pub(crate) fn within(self, holder: ClipId) -> Self {
        Self(Uuid::new_v5(&holder.0, self.0.as_bytes()))
    }
}

impl SequenceId {
    pub(crate) fn part(&self, name: &str) -> Uuid {
        Uuid::new_v5(&self.0, name.as_bytes())
    }
}

impl LinkId {
    #[must_use]
    pub fn split_at(&self, ticks: i64) -> Self {
        Self(Uuid::new_v5(&self.0, &ticks.to_be_bytes()))
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct StyleId(String);

impl StyleId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
