//! Bevy assets, loaders and plugin for EDL, ESL and EBL.

mod loader;
mod plugin;

pub use loader::{EblLoader, EdlLoader, EslLoader};
pub use plugin::{EntityLanguagePlugin, EntityLanguageRegistry, EntityLanguageStatus};

use bevy::asset::Asset;
use bevy::reflect::TypePath;
use entity_lang::{EblModule, EdlDocument, EslStylesheet};

#[derive(Asset, TypePath, Debug, Clone)]
pub struct EdlAsset {
    pub document: EdlDocument,
}

#[derive(Asset, TypePath, Debug, Clone)]
pub struct EslAsset {
    pub stylesheet: EslStylesheet,
}

#[derive(Asset, TypePath, Debug, Clone)]
pub struct EblAsset {
    pub module: EblModule,
}
