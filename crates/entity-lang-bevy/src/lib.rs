//! Bevy assets, loaders and plugin for EDL, ESL and EBL.

mod behavior;
mod component_binding;
mod esl;
mod loader;
mod plugin;

pub use behavior::{
    entity_id, try_bevy_entity, BehaviorActionCatalog, BehaviorBridge, BehaviorCommand,
    BehaviorCommandSet, BehaviorEffectHandler, BehaviorEffectPlugin, BehaviorEmit, BehaviorError,
    BehaviorEvent, BehaviorEventSet, BehaviorInstance, BehaviorPlugin, BehaviorRuntime,
    BehaviorSpawnError, BehaviorTickSet, NoopBehaviorBridge, NoopEffectHandler,
};
pub use component_binding::{ComponentBinding, ComponentBindingRegistry, EslApplySet};
pub use esl::{EslBinding, EslBindingSubject, EslResolveError, EslResolveSet, EslResolved};
pub use loader::{AssetIncludeResolver, EblLoader, EdlLoader, EslLoader};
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
