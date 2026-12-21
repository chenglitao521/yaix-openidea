use crate::java_parse::{raw_type, simple_type, JavaFile, JavaTypeDecl, TypeKind};
use openidea_plugin::Project;
use std::collections::{HashMap, HashSet};

pub trait SourceStore {
    fn read(&self, path: &str) -> Option<String>;
    fn find_named(&self, file_name: &str) -> Vec<String>;
}

pub struct ProjectStore<'a> {
    pub project: &'a Project,
}

impl SourceStore for ProjectStore<'_> {
    fn read(&self, path: &str) -> Option<String> {
        self.project.read_file(path).ok().or_else(|| {
            let root = self.project.root().ok()?;
            let joined = format!(
                "{}/{}",
                root.replace('\\', "/").trim_end_matches('/'),
                path.replace('\\', "/").trim_start_matches('/')
            );
            self.project.read_file(&joined).ok()
        })
    }

    fn find_named(&self, file_name: &str) -> Vec<String> {
        self.project
            .find_files(&format!("**/{file_name}"), 50)
            .unwrap_or_default()
    }
}

pub struct MemoryStore {
    pub files: HashMap<String, String>,
}

impl SourceStore for MemoryStore {
    fn read(&self, path: &str) -> Option<String> {
        self.files.get(path).cloned().or_else(|| {
            self.files
                .iter()
                .find(|(k, _)| k.replace('\\', "/") == path.replace('\\', "/"))
                .map(|(_, v)| v.clone())
        })
    }

    fn find_named(&self, file_name: &str) -> Vec<String> {
        self.files
            .keys()
            .filter(|p| p.replace('\\', "/").ends_with(&format!("/{file_name}")) || p.ends_with(file_name))
            .cloned()
            .collect()
    }
}

pub struct TypeIndex<S: SourceStore> {
    store: S,
    parsed: HashMap<String, JavaFile>,
}

impl<S: SourceStore> TypeIndex<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            parsed: HashMap::new(),
        }
    }

    pub fn parse_path(&mut self, path: &str) -> Option<JavaFile> {
        if let Some(file) = self.parsed.get(path) {
            return Some(file.clone());
        }
        let source = self.store.read(path)?;
        let file = crate::java_parse::parse_java(path, &source);
        self.parsed.insert(path.to_string(), file.clone());
        Some(file)
    }

    pub fn resolve_type(&mut self, from: &JavaFile, type_name: &str) -> Option<ResolvedType> {
        let simple = simple_type(type_name);
        if simple.is_empty() || is_builtin(&simple) {
            return None;
        }
        if let Some(found) = find_in_file(from, &simple) {
            return Some(ResolvedType {
                file: from.clone(),
                decl: found,
            });
        }
        if let Some(fqn) = from.resolve_import(&simple) {
            if let Some(found) = self.find_by_fqn(&fqn) {
                return Some(found);
            }
        }
        if type_name.contains('.') {
            if let Some(found) = self.find_by_fqn(&raw_type(type_name)) {
                return Some(found);
            }
        }
        if !from.package.is_empty() {
            let fqn = format!("{}.{}", from.package, simple);
            if let Some(found) = self.find_by_fqn(&fqn) {
                return Some(found);
            }
        }
        for import in &from.imports {
            if import.wildcard {
                let fqn = format!("{}.{}", import.path, simple);
                if let Some(found) = self.find_by_fqn(&fqn) {
                    return Some(found);
                }
            }
        }
        let matches = self.store.find_named(&format!("{simple}.java"));
        for path in matches {
            if let Some(file) = self.parse_path(&path) {
                if let Some(found) = find_in_file(&file, &simple) {
                    return Some(ResolvedType { file, decl: found });
                }
            }
        }
        None
    }

    fn find_by_fqn(&mut self, fqn: &str) -> Option<ResolvedType> {
        let simple = fqn.rsplit('.').next().unwrap_or(fqn);
        let matches = self.store.find_named(&format!("{simple}.java"));
        for path in matches {
            if let Some(file) = self.parse_path(&path) {
                if let Some(found) = find_in_file(&file, simple) {
                    if found.fqn == fqn || file.package.is_empty() || fqn.ends_with(&found.name) {
                        return Some(ResolvedType { file, decl: found });
                    }
                }
            }
        }
        None
    }

    pub fn collect_fields(&mut self, resolved: &ResolvedType) -> Vec<crate::java_parse::JavaField> {
        let mut fields = Vec::new();
        let mut seen = HashSet::new();
        self.collect_fields_inner(resolved, &mut fields, &mut seen);
        fields
    }

    fn collect_fields_inner(
        &mut self,
        resolved: &ResolvedType,
        out: &mut Vec<crate::java_parse::JavaField>,
        seen: &mut HashSet<String>,
    ) {
        if !seen.insert(resolved.decl.fqn.clone()) {
            return;
        }
        if let Some(parent) = &resolved.decl.extends {
            if let Some(parent_ty) = self.resolve_type(&resolved.file, parent) {
                if parent_ty.decl.name != "Object" {
                    self.collect_fields_inner(&parent_ty, out, seen);
                }
            }
        }
        out.extend(resolved.decl.fields.clone());
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedType {
    pub file: JavaFile,
    pub decl: JavaTypeDecl,
}

impl ResolvedType {
    pub fn is_enum(&self) -> bool {
        self.decl.kind == TypeKind::Enum
    }
}

fn find_in_file(file: &JavaFile, simple: &str) -> Option<JavaTypeDecl> {
    fn walk(types: &[JavaTypeDecl], simple: &str) -> Option<JavaTypeDecl> {
        for ty in types {
            if ty.name == simple {
                return Some(ty.clone());
            }
            if let Some(found) = walk(&ty.nested, simple) {
                return Some(found);
            }
        }
        None
    }
    walk(&file.types, simple)
}

pub fn is_builtin(simple: &str) -> bool {
    matches!(
        simple,
        "void"
            | "int"
            | "long"
            | "boolean"
            | "byte"
            | "short"
            | "float"
            | "double"
            | "char"
            | "String"
            | "Integer"
            | "Long"
            | "Boolean"
            | "Byte"
            | "Short"
            | "Float"
            | "Double"
            | "Character"
            | "Object"
    )
}

pub fn is_normal_type(presentable: &str) -> bool {
    matches!(
        simple_type(presentable).as_str(),
        "int" | "boolean"
            | "byte"
            | "short"
            | "long"
            | "float"
            | "double"
            | "char"
            | "Boolean"
            | "Byte"
            | "Short"
            | "Integer"
            | "Long"
            | "Float"
            | "Double"
            | "String"
            | "Date"
            | "BigDecimal"
            | "LocalDate"
            | "LocalTime"
            | "LocalDateTime"
            | "OffsetDateTime"
            | "Timestamp"
            | "Character"
    )
}

pub fn mock_for(ty: &str) -> &'static str {
    match simple_type(ty).as_str() {
        "boolean" | "Boolean" => "@boolean",
        "byte" | "Byte" => "@byte",
        "float" | "Float" | "double" | "Double" | "BigDecimal" => "@float",
        "char" | "Character" => "@char",
        "String" => "@string",
        "Date" | "LocalDate" | "LocalTime" | "LocalDateTime" | "OffsetDateTime" | "Timestamp" => {
            "@timestamp"
        }
        _ => "@integer",
    }
}

pub fn example_for(ty: &str) -> String {
    match simple_type(ty).as_str() {
        "boolean" | "Boolean" => "false".into(),
        "String" => "String".into(),
        "Date" | "LocalDateTime" | "OffsetDateTime" | "Timestamp" => "2026-01-01 00:00:00".into(),
        "LocalDate" => "2026-01-01".into(),
        "LocalTime" => "00:00:00".into(),
        "BigDecimal" | "float" | "Float" | "double" | "Double" => "0.1".into(),
        _ => "1".into(),
    }
}
