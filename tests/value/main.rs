#[cfg(all(feature = "java", feature = "bedrock"))]
mod cross_variant;
mod regressions;
#[cfg(all(feature = "java", feature = "bedrock"))]
#[path = "../support/mod.rs"]
mod support;
mod value_api;
mod value_list;
#[cfg(all(feature = "java", feature = "bedrock"))]
mod value_roundtrip;
