//! Minimal Bevy 0.20 example: loads one EDL, one ESL and one EBL asset.

use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use entity_lang_bevy::{
    EblAsset, EdlAsset, EntityLanguagePlugin, EntityLanguageRegistry, EntityLanguageStatus,
    EslAsset,
};

fn main() {
    App::new()
        .add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin {
            file_path: format!("{}/assets", env!("CARGO_MANIFEST_DIR")),
            ..default()
        })
        .add_plugins(EntityLanguagePlugin)
        .add_systems(Startup, load_assets)
        .add_systems(Update, report_status)
        .run();
}

fn load_assets(mut registry: ResMut<EntityLanguageRegistry>, assets: Res<AssetServer>) {
    registry.load_edl(&assets, "core.edl");
    registry.load_esl(&assets, "theme.esl");
    registry.load_ebl(&assets, "bandit.ebl");
}

fn report_status(
    status: Res<EntityLanguageStatus>,
    edl: Res<Assets<EdlAsset>>,
    esl: Res<Assets<EslAsset>>,
    ebl: Res<Assets<EblAsset>>,
) {
    match *status {
        EntityLanguageStatus::Pending => {}
        EntityLanguageStatus::Failed => {
            eprintln!("entity-lang: falha ao carregar assets");
            std::process::exit(1);
        }
        EntityLanguageStatus::Ready => {
            let entities: usize = edl
                .iter()
                .map(|(_, asset)| asset.document.entities().count())
                .sum();
            let rules: usize = esl
                .iter()
                .map(|(_, asset)| {
                    asset
                        .stylesheet
                        .blocks
                        .iter()
                        .map(|block| block.rules.len())
                        .sum::<usize>()
                })
                .sum();
            let modules = ebl.len();
            println!("entity-lang OK: entities={entities} esl_rules={rules} ebl_modules={modules}");
            std::process::exit(0);
        }
    }
}
