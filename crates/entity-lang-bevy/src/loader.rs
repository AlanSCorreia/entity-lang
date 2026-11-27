//! Asset loaders for the three entity languages.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::Component;

use bevy::asset::io::{AssetReaderError, AssetSourceId, Reader};
use bevy::asset::{AssetLoader, AssetPath, LoadContext, ReadAssetBytesError};
use bevy::reflect::TypePath;

use entity_lang::{
    parse_ebl, parse_edl, parse_edl_unresolved, parse_edl_with_includes, parse_esl, EdlDocument,
    EdlInclude, IncludeError, IncludeResolver,
};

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
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let source = read_source(reader).await?;
        let document = load_edl(load_context, &source).await?;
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

/// Synchronous [`IncludeResolver`] backed by sources prefetched from Bevy assets.
///
/// [`EdlLoader`] builds one automatically: every `<include src>` is read
/// through [`LoadContext::read_asset_bytes`], which registers the file as a
/// loader dependency (so hot reload and `LoadedWithDependencies` account for
/// it). The type is public so hosts can reuse the same source map when they
/// compose EDL manually with [`parse_edl_with_includes`].
///
/// `src` strings are resolved relative to the file that declares them. Because
/// the core de-duplicates includes by their raw `src`, the same `src` string
/// must point to the same asset path everywhere; conflicting parents are
/// reported as [`IncludeError::Failed`].
#[derive(Debug, Default)]
pub struct AssetIncludeResolver {
    sources: BTreeMap<String, Result<String, IncludeError>>,
}

impl AssetIncludeResolver {
    /// Creates an empty resolver.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the source text for `src`.
    ///
    /// The last call for a given `src` wins.
    pub fn insert(&mut self, src: impl Into<String>, source: impl Into<String>) {
        self.sources.insert(src.into(), Ok(source.into()));
    }

    /// Registers a resolution failure for `src`.
    ///
    /// The last call for a given `src` wins.
    pub fn insert_error(&mut self, src: impl Into<String>, error: IncludeError) {
        self.sources.insert(src.into(), Err(error));
    }

    /// Returns the number of registered include sources (including failures).
    pub fn len(&self) -> usize {
        self.sources.len()
    }

    /// Returns `true` when no include source is registered.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

impl IncludeResolver for AssetIncludeResolver {
    fn resolve(&mut self, src: &str) -> Result<String, IncludeError> {
        self.sources
            .get(src)
            .cloned()
            .unwrap_or_else(|| Err(IncludeError::not_found(src)))
    }
}

async fn load_edl(
    load_context: &mut LoadContext<'_>,
    source: &str,
) -> Result<EdlDocument, io::Error> {
    let unresolved = parse_edl_unresolved(source).map_err(parse_error)?;
    if unresolved.includes.is_empty() {
        return parse_edl(source).map_err(parse_error);
    }

    let mut resolver = preload_includes(load_context, unresolved.includes).await;
    parse_edl_with_includes(source, &mut resolver).map_err(parse_error)
}

/// Reads every include reachable from `includes`, recording each raw `src`.
///
/// Discovery parses included sources with [`parse_edl_unresolved`] so broken or
/// cross-file `extends` references do not stop prefetching; the final
/// [`parse_edl_with_includes`] call reports them with the proper span.
async fn preload_includes(
    load_context: &mut LoadContext<'_>,
    includes: Vec<EdlInclude>,
) -> AssetIncludeResolver {
    let mut resolver = AssetIncludeResolver::new();
    let mut resolved_paths: BTreeMap<String, Option<AssetPath<'static>>> = BTreeMap::new();
    let mut pending = VecDeque::new();
    let root_source = load_context.path().source().clone_owned();
    let base = load_context.path().clone_owned();
    for include in includes {
        pending.push_back((include.src, base.clone()));
    }

    while let Some((src, base)) = pending.pop_front() {
        let path = match resolve_include_path(&base, &src, &root_source) {
            Ok(path) => path,
            Err(error) => {
                if !resolved_paths.contains_key(&src) {
                    resolved_paths.insert(src.clone(), None);
                    resolver.insert_error(src, error);
                }
                continue;
            }
        };

        if let Some(previous) = resolved_paths.get(&src) {
            if previous.as_ref() == Some(&path) {
                continue;
            }
            // Keep the first failure (missing/broken source is more useful than
            // reporting an ambiguity caused by the same raw `src` in two files).
            if matches!(resolver.sources.get(&src), Some(Err(_))) {
                continue;
            }
            resolver.insert_error(
                src.clone(),
                IncludeError::failed(
                    &src,
                    "include resolve para caminhos diferentes dependendo do arquivo",
                ),
            );
            continue;
        }
        resolved_paths.insert(src.clone(), Some(path.clone()));

        let bytes = match load_context.read_asset_bytes(path.clone()).await {
            Ok(bytes) => bytes,
            Err(error) => {
                resolver.insert_error(src.clone(), read_error(&src, error));
                continue;
            }
        };
        let source = match String::from_utf8(bytes) {
            Ok(source) => source,
            Err(error) => {
                resolver.insert_error(
                    src.clone(),
                    IncludeError::failed(&src, format!("conteúdo não é UTF-8: {error}")),
                );
                continue;
            }
        };

        if let Ok(document) = parse_edl_unresolved(&source) {
            for include in document.includes {
                pending.push_back((include.src, path.clone()));
            }
        }
        resolver.insert(src, source);
    }

    resolver
}

/// Resolves `src` relative to the declaring file, confined to the root asset
/// source and the asset root.
///
/// `<include src="../../outside.edl">` is rejected instead of escaping the
/// `AssetPlugin` file path, and `other://...` cannot switch to another asset
/// source (which could be a remote or filesystem-backed source).
fn resolve_include_path(
    base: &AssetPath<'_>,
    src: &str,
    root_source: &AssetSourceId<'_>,
) -> Result<AssetPath<'static>, IncludeError> {
    let path = base.resolve_embed_str(src).map_err(|error| {
        IncludeError::failed(src, format!("caminho de include inválido: {error}"))
    })?;
    if path.source() != root_source {
        return Err(IncludeError::failed(
            src,
            "include não pode trocar de asset source",
        ));
    }
    if path
        .path()
        .components()
        .any(|component| component == Component::ParentDir)
    {
        return Err(IncludeError::failed(
            src,
            "include não pode sair da raiz de assets",
        ));
    }
    Ok(path)
}

fn read_error(src: &str, error: ReadAssetBytesError) -> IncludeError {
    match error {
        ReadAssetBytesError::AssetReaderError(AssetReaderError::NotFound(_)) => {
            IncludeError::not_found(src)
        }
        error => IncludeError::failed(src, error.to_string()),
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
