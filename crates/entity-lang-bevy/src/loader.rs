//! Asset loaders for the three entity languages.

use std::io;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::reflect::TypePath;

use entity_lang::{parse_ebl, parse_edl, parse_esl};

use crate::{EblAsset, EdlAsset, EslAsset};

#[derive(Default, TypePath)]
pub struct EdlLoader;

impl AssetLoader for EdlLoader {
    type Asset = EdlAsset;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let source = read_source(reader).await?;
        let document = parse_edl(&source).map_err(parse_error)?;
        Ok(EdlAsset { document })
    }

    fn extensions(&self) -> &[&str] {
        &["edl"]
    }
}

#[derive(Default, TypePath)]
pub struct EslLoader;

impl AssetLoader for EslLoader {
    type Asset = EslAsset;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let source = read_source(reader).await?;
        let stylesheet = parse_esl(&source).map_err(parse_error)?;
        Ok(EslAsset { stylesheet })
    }

    fn extensions(&self) -> &[&str] {
        &["esl"]
    }
}

#[derive(Default, TypePath)]
pub struct EblLoader;

impl AssetLoader for EblLoader {
    type Asset = EblAsset;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let source = read_source(reader).await?;
        let module = parse_ebl(&source).map_err(parse_error)?;
        Ok(EblAsset { module })
    }

    fn extensions(&self) -> &[&str] {
        &["ebl"]
    }
}

async fn read_source(reader: &mut dyn Reader) -> Result<String, io::Error> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).await?;
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn parse_error(error: entity_lang::Diagnostic) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}
