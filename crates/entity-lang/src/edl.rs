//! EDL — Entity Definition Language.
//!
//! A small XML-like document for generic entity and component definitions:
//!
//! ```text
//! <edl version="1" namespace="core">
//!   <header>
//!     <meta name="title" value="Example" />
//!     <require namespace="core" />
//!   </header>
//!   <body>
//!     <entity id="player" class="actor">
//!       <component name="health" max="100" />
//!     </entity>
//!   </body>
//! </edl>
//! ```

use std::collections::{BTreeMap, BTreeSet};

use crate::error::Diagnostic;
use crate::schema::{ComponentSchema, FieldSchema, FieldScope, FieldType, SchemaCatalog};
use crate::span::{SourceMap, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdlMeta {
    pub name: String,
    pub value: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdlComponent {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    pub span: Span,
}

/// A root-level `<include src="...">` reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdlInclude {
    pub src: String,
    pub span: Span,
}

/// Error returned by an [`IncludeResolver`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IncludeError {
    /// The resolver could not find the requested source.
    NotFound { src: String },
    /// The resolver failed for another reason.
    Failed { src: String, message: String },
}

impl IncludeError {
    /// Creates a `NotFound` error.
    pub fn not_found(src: impl Into<String>) -> Self {
        Self::NotFound { src: src.into() }
    }

    /// Creates a `Failed` error with a custom message.
    pub fn failed(src: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Failed {
            src: src.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for IncludeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound { src } => write!(formatter, "include não encontrado: '{src}'"),
            Self::Failed { src, message } => {
                write!(formatter, "falha ao resolver include '{src}': {message}")
            }
        }
    }
}

impl std::error::Error for IncludeError {}

/// Resolves `<include src="...">` sources without touching the filesystem.
///
/// The core only passes the `src` string; implementations decide how to load it
/// (embedded map, asset server, virtual filesystem, ...).
pub trait IncludeResolver {
    /// Resolves `src` to EDL source text.
    ///
    /// # Errors
    ///
    /// Returns [`IncludeError`] when the source is missing or cannot be read.
    fn resolve(&mut self, src: &str) -> Result<String, IncludeError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdlEntity {
    pub id: String,
    pub qualified_id: String,
    pub classes: Vec<String>,
    pub attributes: BTreeMap<String, String>,
    pub components: Vec<EdlComponent>,
    pub children: Vec<EdlEntity>,
    /// Prefab/template marker; inherited entities are not prefabs by default.
    pub prefab: bool,
    /// Raw `extends` reference, preserved after resolution for provenance.
    pub extends: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EdlDocument {
    pub version: u32,
    pub namespace: String,
    pub meta: Vec<EdlMeta>,
    pub requires: Vec<String>,
    pub entities: Vec<EdlEntity>,
    /// Explicit component schema from the optional `<schema>` block (EDL v2).
    pub schema: Option<SchemaCatalog>,
    /// Root-level includes not expanded yet.
    pub includes: Vec<EdlInclude>,
}

impl EdlDocument {
    pub fn entity(&self, id: &str) -> Option<&EdlEntity> {
        let normalized = normalize_id(&self.namespace, id);
        self.entities
            .iter()
            .flat_map(iter_entity)
            .find(|entity| entity.qualified_id == normalized)
    }

    pub fn entities(&self) -> impl Iterator<Item = &EdlEntity> {
        self.entities.iter().flat_map(iter_entity)
    }

    /// Iterates over entities marked with `prefab="true"`.
    pub fn prefabs(&self) -> impl Iterator<Item = &EdlEntity> {
        self.entities().filter(|entity| entity.prefab)
    }

    /// Iterates over entities that are not prefabs.
    ///
    /// The iterator is flattened: nested entities are included.
    pub fn spawnable_entities(&self) -> impl Iterator<Item = &EdlEntity> {
        self.entities().filter(|entity| !entity.prefab)
    }

    /// Resolves `extends` chains, merging prefab data into each entity.
    ///
    /// Classes are merged with parent classes first; entity attributes and
    /// component attributes are overridden by the child. Components are merged
    /// by name, keeping parent order. Nested entities are not inherited.
    ///
    /// # Errors
    ///
    /// Returns a [`Diagnostic`] when an `extends` target is missing or when a
    /// cycle is detected.
    pub fn resolve_extends(self) -> Result<Self, Diagnostic> {
        let namespace = self.namespace.clone();
        let mut ids = BTreeSet::new();
        for entity in self.entities() {
            if !ids.insert(entity.qualified_id.clone()) {
                return Err(Diagnostic::validation(
                    entity.span,
                    format!("entity duplicada: {}", entity.qualified_id),
                ));
            }
        }
        let raw = self
            .entities()
            .map(|entity| (entity.qualified_id.clone(), entity.clone()))
            .collect::<BTreeMap<_, _>>();
        let mut cache = BTreeMap::new();
        let mut visiting = Vec::new();
        let mut entities = Vec::with_capacity(self.entities.len());
        for entity in &self.entities {
            entities.push(rebuild_entity(
                entity,
                &raw,
                &namespace,
                &mut cache,
                &mut visiting,
            )?);
        }

        Ok(Self { entities, ..self })
    }

    /// Expands every root-level `<include>` using `resolver`.
    ///
    /// Included entities/meta/requires come first; local declarations follow.
    /// Each `src` is expanded once, so diamond includes do not duplicate
    /// entities. Schema components merge with local definitions taking
    /// precedence over included ones. Included documents must use the same
    /// schema version. Nested includes are resolved recursively and cycles are
    /// rejected.
    ///
    /// This method only expands includes. Call [`Self::resolve_extends`] and
    /// validate the result (or use [`parse_edl_with_includes`]) for the full
    /// composition pipeline.
    ///
    /// # Errors
    ///
    /// Returns a [`Diagnostic`] for resolver failures, version mismatches,
    /// duplicate entity ids or include cycles.
    pub fn resolve_includes<R: IncludeResolver>(
        self,
        resolver: &mut R,
    ) -> Result<Self, Diagnostic> {
        let mut stack = Vec::new();
        let mut loaded = BTreeSet::new();
        resolve_document_includes(self, resolver, &mut stack, &mut loaded)
    }
}

fn iter_entity(entity: &EdlEntity) -> Box<dyn Iterator<Item = &EdlEntity> + '_> {
    Box::new(std::iter::once(entity).chain(entity.children.iter().flat_map(iter_entity)))
}

fn rebuild_entity(
    entity: &EdlEntity,
    raw: &BTreeMap<String, EdlEntity>,
    namespace: &str,
    cache: &mut BTreeMap<String, EdlEntity>,
    visiting: &mut Vec<String>,
) -> Result<EdlEntity, Diagnostic> {
    let mut resolved = resolve_shallow(entity, raw, namespace, cache, visiting)?;
    let mut children = Vec::with_capacity(entity.children.len());
    for child in &entity.children {
        children.push(rebuild_entity(child, raw, namespace, cache, visiting)?);
    }
    resolved.children = children;
    Ok(resolved)
}

fn resolve_shallow(
    entity: &EdlEntity,
    raw: &BTreeMap<String, EdlEntity>,
    namespace: &str,
    cache: &mut BTreeMap<String, EdlEntity>,
    visiting: &mut Vec<String>,
) -> Result<EdlEntity, Diagnostic> {
    if let Some(resolved) = cache.get(&entity.qualified_id) {
        return Ok(resolved.clone());
    }
    if let Some(index) = visiting.iter().position(|id| id == &entity.qualified_id) {
        let mut chain = visiting[index..].to_vec();
        chain.push(entity.qualified_id.clone());
        return Err(Diagnostic::validation(
            entity.span,
            format!("ciclo de extends: {}", chain.join(" -> ")),
        ));
    }

    visiting.push(entity.qualified_id.clone());
    let mut resolved = entity.clone();
    resolved.children.clear();
    if let Some(reference) = &entity.extends {
        let entity_namespace = entity
            .qualified_id
            .split_once(':')
            .map_or(namespace, |(entity_namespace, _)| entity_namespace);
        let parent_id = normalize_id(entity_namespace, reference);
        let Some(parent) = raw.get(&parent_id) else {
            return Err(Diagnostic::validation(
                entity.span,
                format!("prefab não encontrado: '{reference}'"),
            ));
        };
        let parent = resolve_shallow(parent, raw, namespace, cache, visiting)?;
        merge_entity(&mut resolved, &parent);
    }
    visiting.pop();
    cache.insert(entity.qualified_id.clone(), resolved.clone());
    Ok(resolved)
}

fn merge_entity(target: &mut EdlEntity, parent: &EdlEntity) {
    let mut classes = parent.classes.clone();
    for class in &target.classes {
        if !classes.contains(class) {
            classes.push(class.clone());
        }
    }
    target.classes = classes;

    let mut attributes = parent.attributes.clone();
    attributes.extend(target.attributes.clone());
    target.attributes = attributes;

    let mut components = parent.components.clone();
    for component in &target.components {
        if let Some(existing) = components
            .iter_mut()
            .find(|existing| existing.name == component.name)
        {
            existing.attributes.extend(component.attributes.clone());
            existing.span = component.span;
        } else {
            components.push(component.clone());
        }
    }
    target.components = components;
}

fn resolve_document_includes<R: IncludeResolver>(
    mut document: EdlDocument,
    resolver: &mut R,
    stack: &mut Vec<String>,
    loaded: &mut BTreeSet<String>,
) -> Result<EdlDocument, Diagnostic> {
    let includes = std::mem::take(&mut document.includes);
    if includes.is_empty() {
        return Ok(document);
    }

    let mut entities = Vec::new();
    let mut meta = Vec::new();
    let mut requires = Vec::new();
    let mut schema = None;

    for include in includes {
        if let Some(position) = stack.iter().position(|src| src == &include.src) {
            let mut chain = stack[position..].to_vec();
            chain.push(include.src.clone());
            return Err(Diagnostic::validation(
                include.span,
                format!("ciclo de include: {}", chain.join(" -> ")),
            ));
        }
        if !loaded.insert(include.src.clone()) {
            continue;
        }
        let source = resolver
            .resolve(&include.src)
            .map_err(|error| Diagnostic::validation(include.span, error.to_string()))?;
        stack.push(include.src.clone());
        let parsed = parse_document(&source).map_err(|error| Diagnostic {
            kind: error.kind,
            message: format!("include '{}': {}", include.src, error.message),
            span: include.span,
        })?;
        let included = resolve_document_includes(parsed, resolver, stack, loaded)?;
        stack.pop();

        if included.version != document.version {
            return Err(Diagnostic::validation(
                include.span,
                format!(
                    "include '{}' usa versão {} (documento usa {})",
                    include.src, included.version, document.version
                ),
            ));
        }

        entities.extend(included.entities);
        meta.extend(included.meta);
        requires.extend(included.requires);
        merge_schema(&mut schema, included.schema, false);
    }

    entities.extend(document.entities);
    meta.extend(document.meta);
    requires.extend(document.requires);
    merge_schema(&mut schema, document.schema, true);

    let mut seen = BTreeSet::new();
    requires.retain(|namespace| seen.insert(namespace.clone()));

    document.entities = entities;
    document.meta = meta;
    document.requires = requires;
    document.schema = schema;
    Ok(document)
}

fn merge_schema(
    target: &mut Option<SchemaCatalog>,
    source: Option<SchemaCatalog>,
    override_existing: bool,
) {
    let Some(source) = source else {
        return;
    };
    let Some(catalog) = target else {
        *target = Some(source);
        return;
    };
    for component in source.components() {
        let mut merged = catalog
            .component(&component.name)
            .cloned()
            .unwrap_or_else(|| ComponentSchema::new(component.name.clone()));
        for field in component.fields.values() {
            if override_existing || merged.field(&field.name).is_none() {
                merged.insert_field(field.clone());
            }
        }
        catalog.insert_component(merged);
    }
}

impl EdlEntity {
    pub fn component(&self, name: &str) -> Option<&EdlComponent> {
        self.components
            .iter()
            .find(|component| component.name == name)
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|candidate| candidate == class)
    }
}

fn normalize_id(namespace: &str, reference: &str) -> String {
    if let Some((ns, rest)) = reference.split_once("::") {
        format!("{ns}:{rest}")
    } else if reference.contains(':') {
        reference.to_string()
    } else {
        format!("{namespace}:{reference}")
    }
}

#[derive(Clone, Debug)]
struct Node {
    tag: String,
    attributes: BTreeMap<String, String>,
    children: Vec<Node>,
    span: Span,
}

fn strip_comments(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("<!--") {
        output.push_str(&rest[..start]);
        let comment = &rest[start..];
        if let Some(end) = comment[4..].find("-->") {
            let total = start + 4 + end + 3;
            for byte in rest.as_bytes()[start..total].iter().copied() {
                output.push(if byte == b'\n' { '\n' } else { ' ' });
            }
            rest = &rest[total..];
        } else {
            for byte in rest.as_bytes()[start..].iter().copied() {
                output.push(if byte == b'\n' { '\n' } else { ' ' });
            }
            return output;
        }
    }
    output.push_str(rest);
    output
}

fn find_tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (index, character) in text.char_indices() {
        match character {
            '"' | '\'' => {
                if quote == Some(character) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(character);
                }
            }
            '>' if quote.is_none() => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_attributes(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut attributes = BTreeMap::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let Some(equals) = rest.find('=') else {
            return Err(format!("atributo sem '=': {rest}"));
        };
        let key = rest[..equals].trim();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            return Err(format!("nome de atributo inválido: '{key}'"));
        }
        rest = rest[equals + 1..].trim_start();
        let Some(quote) = rest
            .chars()
            .next()
            .filter(|character| matches!(character, '"' | '\''))
        else {
            return Err(format!("valor do atributo '{key}' deve estar entre aspas"));
        };
        let after_quote = &rest[1..];
        let Some(end) = after_quote.find(quote) else {
            return Err(format!("valor do atributo '{key}' não terminado"));
        };
        if attributes
            .insert(key.to_string(), after_quote[..end].to_string())
            .is_some()
        {
            return Err(format!("atributo duplicado: {key}"));
        }
        rest = after_quote[end + 1..].trim_start();
    }
    Ok(attributes)
}

struct Parser<'a> {
    source: &'a str,
    position: usize,
    map: SourceMap,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
            map: SourceMap::new(source),
        }
    }

    fn error(&self, start: usize, end: usize, message: impl Into<String>) -> Diagnostic {
        Diagnostic::syntax(self.map.span(start, end), message)
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.source[self.position..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            self.position += character.len_utf8();
        }
    }

    fn parse_nodes(&mut self, closing: Option<&str>) -> Result<Vec<Node>, Diagnostic> {
        let mut nodes = Vec::new();
        loop {
            self.skip_whitespace();
            if self.position >= self.source.len() {
                return match closing {
                    Some(tag) => Err(self.error(
                        self.position,
                        self.position,
                        format!("tag </{tag}> não encontrada"),
                    )),
                    None => Ok(nodes),
                };
            }
            let rest = &self.source[self.position..];
            if rest.starts_with("</") {
                let start = self.position;
                let Some(end) = rest.find('>') else {
                    return Err(self.error(start, start + 2, "tag de fechamento sem '>'"));
                };
                let tag = rest[2..end].trim();
                self.position += end + 1;
                return match closing {
                    Some(expected) if expected == tag => Ok(nodes),
                    Some(expected) => Err(self.error(
                        start,
                        self.position,
                        format!("esperado </{expected}>, encontrado </{tag}>"),
                    )),
                    None => Err(self.error(
                        start,
                        self.position,
                        format!("fechamento </{tag}> sem abertura"),
                    )),
                };
            }
            if !rest.starts_with('<') {
                let start = self.position;
                let end = rest
                    .find('<')
                    .map_or(self.source.len(), |index| start + index);
                let text = self.source[start..end].trim();
                if !text.is_empty() {
                    return Err(self.error(start, end, "texto solto não é permitido em EDL"));
                }
                self.position = end;
                continue;
            }

            let start = self.position;
            let Some(relative_end) = find_tag_end(rest) else {
                return Err(self.error(start, self.source.len(), "tag sem '>'"));
            };
            let tag_end = start + relative_end;
            let inner = &self.source[start + 1..tag_end];
            self.position = tag_end + 1;
            let self_closing = inner.trim_end().ends_with('/');
            let inner = inner.trim_end().trim_end_matches('/').trim();
            let (tag, attribute_text) = match inner.find(char::is_whitespace) {
                Some(index) => (&inner[..index], &inner[index..]),
                None => (inner, ""),
            };
            if tag.is_empty() {
                return Err(self.error(start, tag_end, "tag vazia"));
            }
            let attributes = parse_attributes(attribute_text)
                .map_err(|message| self.error(start, tag_end, message))?;
            let children = if self_closing {
                Vec::new()
            } else {
                self.parse_nodes(Some(tag))?
            };
            nodes.push(Node {
                tag: tag.to_string(),
                attributes,
                children,
                span: self.map.span(start, self.position),
            });
        }
    }
}

fn parse_entity(
    node: &Node,
    namespace: &str,
    seen: &mut BTreeSet<String>,
) -> Result<EdlEntity, Diagnostic> {
    let id = node
        .attributes
        .get("id")
        .filter(|id| !id.is_empty())
        .ok_or_else(|| Diagnostic::syntax(node.span, "<entity> sem id"))?;
    let qualified_id = normalize_id(namespace, id);
    if !seen.insert(qualified_id.clone()) {
        return Err(Diagnostic::validation(
            node.span,
            format!("entity duplicada: {qualified_id}"),
        ));
    }
    let classes = node
        .attributes
        .get("class")
        .map(|classes| classes.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    let extends = match node.attributes.get("extends") {
        Some(reference) => {
            let reference = reference.trim();
            if reference.is_empty() {
                return Err(Diagnostic::syntax(node.span, "extends vazio em <entity>"));
            }
            Some(reference.to_string())
        }
        None => None,
    };
    let prefab = match node.attributes.get("prefab").map(String::as_str) {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => {
            return Err(Diagnostic::syntax(
                node.span,
                format!("prefab deve ser true ou false, encontrado '{other}'"),
            ));
        }
    };
    let mut components = Vec::new();
    let mut children = Vec::new();
    let mut component_names = BTreeSet::new();
    for child in &node.children {
        match child.tag.as_str() {
            "component" => {
                let name = child
                    .attributes
                    .get("name")
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| Diagnostic::syntax(child.span, "<component> sem name"))?;
                if !component_names.insert(name.clone()) {
                    return Err(Diagnostic::validation(
                        child.span,
                        format!("componente '{name}' repetido em '{qualified_id}'"),
                    ));
                }
                let mut attributes = child.attributes.clone();
                attributes.remove("name");
                components.push(EdlComponent {
                    name: name.clone(),
                    attributes,
                    span: child.span,
                });
            }
            "entity" => children.push(parse_entity(child, namespace, seen)?),
            other => {
                return Err(Diagnostic::syntax(
                    child.span,
                    format!("tag <{other}> não permitida dentro de <entity>"),
                ));
            }
        }
    }
    let mut attributes = node.attributes.clone();
    for key in ["id", "class", "extends", "prefab"] {
        attributes.remove(key);
    }
    Ok(EdlEntity {
        id: id.clone(),
        qualified_id,
        classes,
        attributes,
        components,
        children,
        prefab,
        extends,
        span: node.span,
    })
}

fn parse_document(source: &str) -> Result<EdlDocument, Diagnostic> {
    let cleaned = strip_comments(source);
    let mut parser = Parser::new(&cleaned);
    let nodes = parser.parse_nodes(None)?;
    if nodes.len() != 1 {
        return Err(Diagnostic::syntax(
            parser.map.span(0, cleaned.len()),
            "EDL deve ter exatamente uma raiz <edl>",
        ));
    }
    let root = &nodes[0];
    if root.tag != "edl" {
        return Err(Diagnostic::syntax(
            root.span,
            format!("raiz esperada <edl>, encontrada <{}>", root.tag),
        ));
    }
    let version = root
        .attributes
        .get("version")
        .ok_or_else(|| Diagnostic::syntax(root.span, "<edl> sem version"))?
        .parse::<u32>()
        .map_err(|_| Diagnostic::syntax(root.span, "version inválida em <edl>"))?;
    if !crate::version::is_supported_schema_version(version) {
        return Err(Diagnostic::syntax(
            root.span,
            crate::version::unsupported_version_message("EDL", version),
        ));
    }
    let namespace = root
        .attributes
        .get("namespace")
        .cloned()
        .unwrap_or_else(|| "core".to_string());
    if namespace.is_empty() {
        return Err(Diagnostic::syntax(root.span, "namespace vazio"));
    }

    let mut meta = Vec::new();
    let mut requires = Vec::new();
    let mut entities = Vec::new();
    let mut seen = BTreeSet::new();
    let mut has_body = false;
    let mut has_schema = false;
    let mut schema = None;
    let mut includes = Vec::new();

    for child in &root.children {
        match child.tag.as_str() {
            "include" => {
                reject_unknown_attributes(child, &["src"], "include")?;
                if !child.children.is_empty() {
                    return Err(Diagnostic::syntax(
                        child.span,
                        "<include> não aceita filhos",
                    ));
                }
                let src = child
                    .attributes
                    .get("src")
                    .filter(|src| !src.trim().is_empty())
                    .ok_or_else(|| Diagnostic::syntax(child.span, "<include> sem src"))?;
                includes.push(EdlInclude {
                    src: src.trim().to_string(),
                    span: child.span,
                });
            }
            "schema" => {
                if has_schema {
                    return Err(Diagnostic::validation(child.span, "<schema> repetido"));
                }
                if version < crate::version::EDL_SCHEMA_BLOCK_VERSION {
                    return Err(Diagnostic::syntax(
                        child.span,
                        format!(
                            "<schema> exige version=\"{}\" em <edl>",
                            crate::version::EDL_SCHEMA_BLOCK_VERSION
                        ),
                    ));
                }
                has_schema = true;
                schema = Some(parse_schema(child)?);
            }
            "header" => {
                for item in &child.children {
                    match item.tag.as_str() {
                        "meta" => {
                            let name = item
                                .attributes
                                .get("name")
                                .filter(|name| !name.is_empty())
                                .ok_or_else(|| Diagnostic::syntax(item.span, "<meta> sem name"))?;
                            meta.push(EdlMeta {
                                name: name.clone(),
                                value: item.attributes.get("value").cloned(),
                                span: item.span,
                            });
                        }
                        "require" => {
                            let namespace = item
                                .attributes
                                .get("namespace")
                                .filter(|namespace| !namespace.is_empty())
                                .ok_or_else(|| {
                                    Diagnostic::syntax(item.span, "<require> sem namespace")
                                })?;
                            requires.push(namespace.clone());
                        }
                        other => {
                            return Err(Diagnostic::syntax(
                                item.span,
                                format!("tag <{other}> não permitida em <header>"),
                            ));
                        }
                    }
                }
            }
            "body" => {
                if has_body {
                    return Err(Diagnostic::syntax(child.span, "<body> repetido"));
                }
                has_body = true;
                for item in &child.children {
                    if item.tag != "entity" {
                        return Err(Diagnostic::syntax(
                            item.span,
                            format!("tag <{}> não permitida em <body>", item.tag),
                        ));
                    }
                    entities.push(parse_entity(item, &namespace, &mut seen)?);
                }
            }
            other => {
                return Err(Diagnostic::syntax(
                    child.span,
                    format!("tag <{other}> não permitida em <edl>"),
                ));
            }
        }
    }
    if !has_body {
        return Err(Diagnostic::syntax(root.span, "EDL sem <body>"));
    }

    Ok(EdlDocument {
        version,
        namespace,
        meta,
        requires,
        entities,
        schema,
        includes,
    })
}

/// Parses the optional EDL v2 `<schema>` block.
fn parse_schema(node: &Node) -> Result<SchemaCatalog, Diagnostic> {
    reject_unknown_attributes(node, &[], "schema")?;
    let mut catalog = SchemaCatalog::new();
    for component_node in &node.children {
        if component_node.tag != "component" {
            return Err(Diagnostic::syntax(
                component_node.span,
                format!("tag <{}> não permitida em <schema>", component_node.tag),
            ));
        }
        reject_unknown_attributes(component_node, &["name"], "component")?;
        let name = component_node
            .attributes
            .get("name")
            .filter(|name| !name.is_empty())
            .ok_or_else(|| Diagnostic::syntax(component_node.span, "<component> sem name"))?;
        let mut component = ComponentSchema::new(name.clone());
        for field_node in &component_node.children {
            if field_node.tag != "field" {
                return Err(Diagnostic::syntax(
                    field_node.span,
                    format!("tag <{}> não permitida em <component>", field_node.tag),
                ));
            }
            let field = parse_schema_field(field_node)?;
            let field_name = field.name.clone();
            if component.insert_field(field).is_some() {
                return Err(Diagnostic::validation(
                    field_node.span,
                    format!("campo duplicado: {field_name}"),
                ));
            }
        }
        if catalog.insert_component(component).is_some() {
            return Err(Diagnostic::validation(
                component_node.span,
                format!("componente duplicado: {name}"),
            ));
        }
    }
    Ok(catalog)
}

const SCHEMA_FIELD_ATTRIBUTES: &[&str] = &[
    "name", "type", "min", "max", "required", "default", "unit", "values", "scope",
];

fn parse_schema_field(node: &Node) -> Result<FieldSchema, Diagnostic> {
    reject_unknown_attributes(node, SCHEMA_FIELD_ATTRIBUTES, "field")?;
    let name = node
        .attributes
        .get("name")
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Diagnostic::syntax(node.span, "<field> sem name"))?;
    let type_name = node
        .attributes
        .get("type")
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Diagnostic::syntax(node.span, "<field> sem type"))?;
    let ty = FieldType::from_name(type_name).ok_or_else(|| {
        Diagnostic::syntax(
            node.span,
            format!("tipo de campo desconhecido: '{type_name}'"),
        )
    })?;
    let numeric = matches!(ty, FieldType::Integer | FieldType::Float);
    let mut field = FieldSchema::new(name.clone(), ty);

    if ty == FieldType::Enum {
        let raw = node.attributes.get("values").ok_or_else(|| {
            Diagnostic::syntax(node.span, format!("campo enum '{name}' exige values"))
        })?;
        let mut values = Vec::new();
        for value in raw.split(',') {
            let value = value.trim();
            if value.is_empty() {
                return Err(Diagnostic::validation(
                    node.span,
                    format!("values com entrada vazia no campo '{name}'"),
                ));
            }
            if values.iter().any(|existing| existing == value) {
                return Err(Diagnostic::validation(
                    node.span,
                    format!("valor duplicado '{value}' em values do campo '{name}'"),
                ));
            }
            values.push(value.to_string());
        }
        field.values = values;
    } else if node.attributes.contains_key("values") {
        return Err(Diagnostic::syntax(
            node.span,
            format!("values só vale para type=\"enum\" no campo '{name}'"),
        ));
    }

    if let Some(value) = node.attributes.get("min") {
        if !numeric {
            return Err(non_numeric_bound(node, name, "min"));
        }
        field.min = Some(parse_bound(node, "min", value, ty)?);
    }
    if let Some(value) = node.attributes.get("max") {
        if !numeric {
            return Err(non_numeric_bound(node, name, "max"));
        }
        field.max = Some(parse_bound(node, "max", value, ty)?);
    }
    if let (Some(min), Some(max)) = (field.min, field.max) {
        if min > max {
            return Err(Diagnostic::validation(
                node.span,
                format!("min maior que max no campo '{name}'"),
            ));
        }
    }
    if let Some(value) = node.attributes.get("required") {
        field.required = match value.as_str() {
            "true" => true,
            "false" => false,
            _ => {
                return Err(Diagnostic::syntax(
                    node.span,
                    format!("required deve ser true ou false, encontrado '{value}'"),
                ));
            }
        };
    }
    field.default = node.attributes.get("default").cloned();
    if let Some(default) = &field.default {
        field.validate(default).map_err(|error| {
            Diagnostic::validation(
                node.span,
                format!("default inválido para campo '{name}': {error}"),
            )
        })?;
    }
    if let Some(unit) = node.attributes.get("unit") {
        let unit = unit.trim();
        if unit.is_empty() {
            return Err(Diagnostic::syntax(
                node.span,
                format!("unit vazio no campo '{name}'"),
            ));
        }
        if !numeric {
            return Err(Diagnostic::syntax(
                node.span,
                format!("campo '{name}' não aceita unit fora de tipo numérico"),
            ));
        }
        field.unit = Some(unit.to_string());
    }
    if let Some(scope) = node.attributes.get("scope") {
        let scope = scope.trim();
        let Some(parsed) = FieldScope::from_name(scope) else {
            return Err(Diagnostic::syntax(
                node.span,
                format!("scope de campo desconhecido: '{scope}'"),
            ));
        };
        if ty != FieldType::String {
            return Err(Diagnostic::syntax(
                node.span,
                format!("campo '{name}' exige type=\"string\" para usar scope"),
            ));
        }
        field.scope = Some(parsed);
    }
    Ok(field)
}

fn parse_bound(
    node: &Node,
    attribute: &str,
    value: &str,
    ty: FieldType,
) -> Result<f64, Diagnostic> {
    let bound = value
        .parse::<f64>()
        .ok()
        .filter(|bound| bound.is_finite())
        .ok_or_else(|| {
            Diagnostic::syntax(
                node.span,
                format!("valor inválido para {attribute}: '{value}'"),
            )
        })?;
    if ty == FieldType::Integer && bound.fract() != 0.0 {
        return Err(Diagnostic::syntax(
            node.span,
            format!("{attribute} de campo inteiro deve ser inteiro: '{value}'"),
        ));
    }
    Ok(bound)
}

fn non_numeric_bound(node: &Node, field: &str, attribute: &str) -> Diagnostic {
    Diagnostic::syntax(
        node.span,
        format!("campo '{field}' não aceita {attribute} fora de tipo numérico"),
    )
}

fn reject_unknown_attributes(node: &Node, allowed: &[&str], tag: &str) -> Result<(), Diagnostic> {
    for name in node.attributes.keys() {
        if !allowed.contains(&name.as_str()) {
            return Err(Diagnostic::syntax(
                node.span,
                format!("atributo desconhecido em <{tag}>: {name}"),
            ));
        }
    }
    Ok(())
}

/// Parses and validates an EDL document, resolving `extends` chains.
///
/// Root-level `<include>` nodes are preserved in [`EdlDocument::includes`];
/// use [`parse_edl_with_includes`] to expand them. Relative `extends`
/// references that point into included files require expansion before
/// validation.
pub fn parse_edl(source: &str) -> Result<EdlDocument, Diagnostic> {
    let document = parse_document(source)?;
    let document = document.resolve_extends()?;
    validate_resolved(&document)?;
    Ok(document)
}

/// Parses an EDL document without resolving `extends` or `<include>` nodes.
///
/// This is the raw composition stage: entities keep their `extends` references,
/// root-level includes stay in [`EdlDocument::includes`] and no composition or
/// schema-instance validation runs. Document structure (tags, duplicate ids and
/// the `<schema>` block) is still checked. Hosts that need to inspect the graph
/// before resolving it (for example to prefetch include sources through an asset
/// system) can use this function and then run [`EdlDocument::resolve_includes`]
/// or [`parse_edl_with_includes`].
///
/// # Errors
///
/// Returns a [`Diagnostic`] for syntax or document-structure errors (including
/// the `<schema>` block and duplicate ids).
pub fn parse_edl_unresolved(source: &str) -> Result<EdlDocument, Diagnostic> {
    parse_document(source)
}

/// Parses, expands `<include>` nodes and validates an EDL document.
///
/// Includes are resolved recursively with `resolver`, then `extends` chains and
/// typed schema instances are validated over the composed document.
///
/// # Errors
///
/// Returns a [`Diagnostic`] for parse errors, resolver failures, version
/// mismatches, include cycles, missing prefabs or invalid schema instances.
pub fn parse_edl_with_includes<R: IncludeResolver>(
    source: &str,
    resolver: &mut R,
) -> Result<EdlDocument, Diagnostic> {
    let document = parse_document(source)?.resolve_includes(resolver)?;
    let document = document.resolve_extends()?;
    validate_resolved(&document)?;
    Ok(document)
}

/// Validates composition, uniqueness of ids and schema instances.
///
/// `extends` chains are resolved on a clone so cycles and missing prefabs are
/// reported even for manually built documents.
pub fn validate_edl(document: &EdlDocument) -> Result<(), Diagnostic> {
    let resolved = document.clone().resolve_extends()?;
    validate_resolved(&resolved)
}

fn validate_entity_reference(
    entity: &EdlEntity,
    value: &str,
    document_namespace: &str,
    entities: &BTreeSet<String>,
) -> Result<(), String> {
    let reference = value.trim();
    if reference.is_empty() {
        return Err("referência de entidade vazia".to_string());
    }
    let namespace = entity
        .qualified_id
        .split_once(':')
        .map_or(document_namespace, |(namespace, _)| namespace);
    let qualified = normalize_id(namespace, reference);
    if !entities.contains(&qualified) {
        return Err(format!(
            "referência de entidade inexistente: '{reference}' (resolvido para '{qualified}')"
        ));
    }
    Ok(())
}

fn validate_resolved(document: &EdlDocument) -> Result<(), Diagnostic> {
    // Prefabs are templates: present fields are checked, but required fields
    // are only enforced after a concrete entity extends them.
    let mut ids = BTreeSet::new();
    for entity in document.entities() {
        if !ids.insert(entity.qualified_id.clone()) {
            return Err(Diagnostic::validation(
                entity.span,
                format!("entity duplicada: {}", entity.qualified_id),
            ));
        }
        if entity.qualified_id.ends_with(':') {
            return Err(Diagnostic::validation(
                entity.span,
                format!("id de entity inválido: {}", entity.qualified_id),
            ));
        }
    }

    if let Some(schema) = &document.schema {
        for entity in document.entities() {
            for component in &entity.components {
                let Some(component_schema) = schema.component(&component.name) else {
                    continue;
                };
                for (name, value) in &component.attributes {
                    let Some(field) = component_schema.field(name) else {
                        return Err(Diagnostic::validation(
                            component.span,
                            format!(
                                "campo desconhecido '{name}' no componente '{}'",
                                component.name
                            ),
                        ));
                    };
                    field.validate(value).map_err(|error| {
                        Diagnostic::validation(
                            component.span,
                            format!("campo '{name}' do componente '{}': {error}", component.name),
                        )
                    })?;
                    if field.scope == Some(FieldScope::Entity) {
                        validate_entity_reference(entity, value, &document.namespace, &ids)
                            .map_err(|error| {
                                Diagnostic::validation(
                                    component.span,
                                    format!(
                                        "campo '{name}' do componente '{}': {error}",
                                        component.name
                                    ),
                                )
                            })?;
                    }
                }
                for field in component_schema.fields.values() {
                    if !entity.prefab
                        && field.required
                        && !component.attributes.contains_key(&field.name)
                    {
                        // The component may be inherited from a prefab, so its
                        // span can belong to another entity. Point at the
                        // concrete entity that is missing the field instead.
                        return Err(Diagnostic::validation(
                            entity.span,
                            format!(
                                "campo obrigatório ausente: '{}' no componente '{}'",
                                field.name, component.name
                            ),
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}
