use serde::{Deserialize, Serialize};
use shrimply_property_model::timeline_value::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KuwaharaVersion {
    #[default]
    Classic,
    Generalized,
}

shrimply_property_model::timeline_value::timeline_step_type!(
    KuwaharaVersion,
    KuwaharaVersion::Classic,
    &[
        TimelineStepVariant {
            value: KuwaharaVersion::Classic,
            key: "classic",
            label: "Classic",
            icon: None
        },
        TimelineStepVariant {
            value: KuwaharaVersion::Generalized,
            key: "generalized",
            label: "Generalized",
            icon: None
        },
    ]
);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KuwaharaModifier {
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub version: TimelineValue<KuwaharaVersion>,
    pub radius: TimelineValue<f32>,
}

impl Default for KuwaharaModifier {
    fn default() -> Self {
        Self {
            version: TimelineValue::new_const(KuwaharaVersion::Classic),
            radius: TimelineValue::<f32>::new_const(4.0),
        }
    }
}

shrimply_property_model::impl_modifier_model!(
    KuwaharaModifier,
    "Kuwahara",
    keywords: ["painterly", "oil paint", "painting", "stylize"],
    number: [radius],
    other: [version],
);
