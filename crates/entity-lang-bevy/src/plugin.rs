//! Bevy plugin and loaded-asset registry.

use bevy::asset::{AssetApp, AssetServer, Handle, LoadState};
use bevy::prelude::*;

use crate::{EblAsset, EdlAsset, EslAsset};

#[derive(Resource, Default, Debug)]
pub struct EntityLanguageRegistry {
    pub edl: Vec<Handle<EdlAsset>>,
    pub esl: Vec<Handle<EslAsset>>,
    pub ebl: Vec<Handle<EblAsset>>,
}

impl EntityLanguageRegistry {
    pub fn load_edl(&mut self, assets: &AssetServer, path: impl Into<String>) -> Handle<EdlAsset> {
        let handle = assets.load(path.into());
        self.edl.push(handle.clone());
        handle
    }

    pub fn load_esl(&mut self, assets: &AssetServer, path: impl Into<String>) -> Handle<EslAsset> {
        let handle = assets.load(path.into());
        self.esl.push(handle.clone());
        handle
    }

    pub fn load_ebl(&mut self, assets: &AssetServer, path: impl Into<String>) -> Handle<EblAsset> {
        let handle = assets.load(path.into());
        self.ebl.push(handle.clone());
        handle
    }

    pub fn is_empty(&self) -> bool {
        self.edl.is_empty() && self.esl.is_empty() && self.ebl.is_empty()
    }
}

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityLanguageStatus {
    #[default]
    Pending,
    Ready,
    Failed,
}

/// Registers EDL/ESL/EBL loaders and polls the configured handles.
///
/// The host must add [`bevy::asset::AssetPlugin`] before this plugin.
pub struct EntityLanguagePlugin;

impl Plugin for EntityLanguagePlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<EdlAsset>()
            .init_asset::<EslAsset>()
            .init_asset::<EblAsset>()
            .register_asset_loader(crate::EdlLoader)
            .register_asset_loader(crate::EslLoader)
            .register_asset_loader(crate::EblLoader)
            .init_resource::<EntityLanguageRegistry>()
            .init_resource::<EntityLanguageStatus>()
            .init_resource::<crate::ComponentBindingRegistry>()
            .add_systems(
                Update,
                (
                    poll_language_assets,
                    crate::esl::resolve_esl_bindings.in_set(crate::EslResolveSet),
                    crate::component_binding::apply_component_bindings
                        .in_set(crate::EslApplySet)
                        .after(crate::EslResolveSet),
                )
                    .chain(),
            );
    }
}

fn poll_language_assets(
    server: Res<AssetServer>,
    registry: Res<EntityLanguageRegistry>,
    mut status: ResMut<EntityLanguageStatus>,
) {
    if *status != EntityLanguageStatus::Pending || registry.is_empty() {
        return;
    }

    let mut failed = false;
    let mut pending = false;
    for handle in registry
        .edl
        .iter()
        .map(|handle| handle.id().untyped())
        .chain(registry.esl.iter().map(|handle| handle.id().untyped()))
        .chain(registry.ebl.iter().map(|handle| handle.id().untyped()))
    {
        match server.get_load_state(handle) {
            Some(LoadState::Loaded) => {}
            Some(LoadState::Failed(_)) => failed = true,
            _ => pending = true,
        }
    }

    if failed {
        *status = EntityLanguageStatus::Failed;
        error!("entity-lang: um ou mais assets falharam ao carregar");
    } else if !pending {
        *status = EntityLanguageStatus::Ready;
        info!(
            "entity-lang: {} EDL, {} ESL, {} EBL carregados",
            registry.edl.len(),
            registry.esl.len(),
            registry.ebl.len()
        );
    }
}
