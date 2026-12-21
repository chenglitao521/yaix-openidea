/// Lightweight Java source parser for controllers and DTOs.

#[derive(Clone, Debug, Default)]
pub struct JavaFile {
    pub path: String,
    pub package: String,
    pub imports: Vec<Import>,
    pub types: Vec<JavaTypeDecl>,
}

#[derive(Clone, Debug, Default)]
pub struct Import {
    pub path: String,
    pub wildcard: bool,
    pub is_static: bool,
}

#[derive(Clone, Debug, Default)]
pub struct JavaTypeDecl {
    pub kind: TypeKind,
    pub name: String,
    pub fqn: String,
    pub modifiers: Vec<String>,
    pub annotations: Vec<Annotation>,
    pub javadoc: Option<String>,
    pub type_params: Vec<String>,
    pub extends: Option<String>,
    pub implements: Vec<String>,
    pub fields: Vec<JavaField>,
    pub methods: Vec<JavaMethod>,
    pub nested: Vec<JavaTypeDecl>,
    pub enum_constants: Vec<EnumConstant>,
    pub start_line: u32,
    pub end_line: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TypeKind {
    #[default]
    Class,
    Interface,
    Enum,
}

#[derive(Clone, Debug, Default)]
pub struct JavaField {
    pub name: String,
    pub ty: String,
    pub modifiers: Vec<String>,
    pub annotations: Vec<Annotation>,
    pub javadoc: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct JavaMethod {
    pub name: String,
    pub return_type: String,
    pub modifiers: Vec<String>,
    pub annotations: Vec<Annotation>,
    pub javadoc: Option<String>,
    pub params: Vec<JavaParam>,
    pub signature: String,
    pub start_line: u32,
}

#[derive(Clone, Debug, Default)]
pub struct JavaParam {
    pub name: String,
    pub ty: String,
    pub annotations: Vec<Annotation>,
}

#[derive(Clone, Debug, Default)]
pub struct Annotation {
    pub name: String,
    pub args: Vec<(Option<String>, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct EnumConstant {
    pub name: String,
    pub value: Option<String>,
    pub javadoc: Option<String>,
}

impl Annotation {
    pub fn simple_name(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }

    pub fn value(&self) -> Option<&str> {
        self.named("value").or_else(|| {
            self.args
                .iter()
                .find(|(k, _)| k.is_none())
                .map(|(_, v)| v.as_str())
        })
    }

    pub fn named(&self, key: &str) -> Option<&str> {
        self.args
            .iter()
            .find(|(k, _)| k.as_deref() == Some(key))
            .map(|(_, v)| v.as_str())
    }
}

impl JavaTypeDecl {
    pub fn annotation(&self, simple: &str) -> Option<&Annotation> {
        self.annotations.iter().find(|a| a.simple_name() == simple)
    }
}

impl JavaMethod {
    pub fn is_private(&self) -> bool {
        self.modifiers.iter().any(|m| m == "private")
    }

    pub fn annotation(&self, simple: &str) -> Option<&Annotation> {
        self.annotations.iter().find(|a| a.simple_name() == simple)
    }
}

impl JavaField {
    pub fn is_final(&self) -> bool {
        self.modifiers.iter().any(|m| m == "final")
    }

    pub fn annotation(&self, simple: &str) -> Option<&Annotation> {
        self.annotations.iter().find(|a| a.simple_name() == simple)
    }
}

impl JavaParam {
    pub fn annotation(&self, simple: &str) -> Option<&Annotation> {
        self.annotations.iter().find(|a| a.simple_name() == simple)
    }
}

impl JavaFile {
    pub fn resolve_import(&self, simple: &str) -> Option<String> {
        for import in &self.imports {
            if import.is_static {
                continue;
            }
            if !import.wildcard && import.path.rsplit('.').next() == Some(simple) {
                return Some(import.path.clone());
            }
        }
        None
    }
}

pub fn parse_java(path: &str, source: &str) -> JavaFile {
    let mut parser = Parser::new(source);
    parser.parse_file(path)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn parse_file(&mut self, path: &str) -> JavaFile {
        let mut file = JavaFile {
            path: path.to_string(),
            ..JavaFile::default()
        };
        let mut pending_doc: Option<String> = None;
        loop {
            self.skip_ws_and_comments(&mut pending_doc);
            if self.eof() {
                break;
            }
            if self.starts_with("package") && self.is_boundary_after("package") {
                self.pos += 7;
                file.package = self.read_qualified();
                self.skip_until_semi();
                pending_doc = None;
                continue;
            }
            if self.starts_with("import") && self.is_boundary_after("import") {
                self.pos += 6;
                self.skip_ws_and_comments(&mut None);
                let mut is_static = false;
                if self.starts_with("static") && self.is_boundary_after("static") {
                    is_static = true;
                    self.pos += 6;
                }
                let mut path_name = self.read_qualified();
                self.skip_ws_and_comments(&mut None);
                let mut wildcard = false;
                if self.starts_with(".*") {
                    wildcard = true;
                    path_name.push_str(".*");
                    self.pos += 2;
                }
                file.imports.push(Import {
                    path: path_name.trim_end_matches(".*").to_string(),
                    wildcard,
                    is_static,
                });
                self.skip_until_semi();
                pending_doc = None;
                continue;
            }
            if let Some(ty) = self.parse_type(&file.package, pending_doc.take()) {
                file.types.push(ty);
            } else {
                self.pos += self.current_char_len();
            }
        }
        file
    }

    fn parse_type(&mut self, package: &str, mut javadoc: Option<String>) -> Option<JavaTypeDecl> {
        let start_line = self.line();
        let mut annotations = Vec::new();
        let mut modifiers = Vec::new();
        loop {
            self.skip_ws_and_comments(&mut javadoc);
            if self.peek() == Some('@') {
                annotations.push(self.parse_annotation());
                continue;
            }
            if let Some(word) = self.peek_word() {
                if is_modifier(&word) {
                    self.pos += word.len();
                    modifiers.push(word);
                    continue;
                }
            }
            break;
        }
        self.skip_ws_and_comments(&mut javadoc);
        let kind = if self.eat_keyword("class") {
            TypeKind::Class
        } else if self.eat_keyword("interface") {
            TypeKind::Interface
        } else if self.eat_keyword("enum") {
            TypeKind::Enum
        } else {
            return None;
        };
        self.skip_ws_and_comments(&mut None);
        let name = self.read_ident();
        if name.is_empty() {
            return None;
        }
        let mut type_params = Vec::new();
        self.skip_ws_and_comments(&mut None);
        if self.peek() == Some('<') {
            type_params = split_type_args(&self.read_balanced('<', '>'));
        }
        let mut extends = None;
        let mut implements = Vec::new();
        self.skip_ws_and_comments(&mut None);
        if self.eat_keyword("extends") {
            self.skip_ws_and_comments(&mut None);
            extends = Some(self.read_type_name());
            self.skip_ws_and_comments(&mut None);
            while self.peek() == Some(',') {
                self.pos += 1;
                self.skip_ws_and_comments(&mut None);
                implements.push(self.read_type_name());
                self.skip_ws_and_comments(&mut None);
            }
        }
        if self.eat_keyword("implements") {
            self.skip_ws_and_comments(&mut None);
            loop {
                implements.push(self.read_type_name());
                self.skip_ws_and_comments(&mut None);
                if self.peek() == Some(',') {
                    self.pos += 1;
                    self.skip_ws_and_comments(&mut None);
                    continue;
                }
                break;
            }
        }
        self.skip_ws_and_comments(&mut None);
        if self.peek() != Some('{') {
            return None;
        }
        self.pos += 1;
        let mut decl = JavaTypeDecl {
            kind: kind.clone(),
            name: name.clone(),
            fqn: qualify(package, &name),
            modifiers,
            annotations,
            javadoc,
            type_params,
            extends,
            implements,
            start_line,
            ..JavaTypeDecl::default()
        };
        if kind == TypeKind::Enum {
            self.parse_enum_body(&mut decl);
        } else {
            self.parse_type_body(&mut decl, package);
        }
        decl.end_line = self.line();
        Some(decl)
    }

    fn parse_enum_body(&mut self, decl: &mut JavaTypeDecl) {
        let mut javadoc = None;
        loop {
            self.skip_ws_and_comments(&mut javadoc);
            if self.peek() == Some('}') {
                self.pos += 1;
                break;
            }
            if self.peek() == Some(';') {
                self.pos += 1;
                self.parse_type_body(decl, "");
                return;
            }
            if self.eof() {
                break;
            }
            let name = self.read_ident();
            if name.is_empty() {
                self.pos += self.current_char_len();
                continue;
            }
            let mut value = None;
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some('(') {
                value = Some(self.read_balanced('(', ')'));
            }
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some('{') {
                let _ = self.read_balanced('{', '}');
            }
            decl.enum_constants.push(EnumConstant {
                name,
                value,
                javadoc: javadoc.take(),
            });
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some(',') {
                self.pos += 1;
            }
        }
    }

    fn parse_type_body(&mut self, decl: &mut JavaTypeDecl, package: &str) {
        let mut javadoc = None;
        loop {
            self.skip_ws_and_comments(&mut javadoc);
            if self.peek() == Some('}') {
                self.pos += 1;
                break;
            }
            if self.eof() {
                break;
            }
            if self.peek() == Some(';') {
                self.pos += 1;
                javadoc = None;
                continue;
            }
            if let Some(nested) = self.try_parse_nested(package, javadoc.clone()) {
                decl.nested.push(nested);
                javadoc = None;
                continue;
            }
            if let Some(member) = self.parse_member(javadoc.clone()) {
                match member {
                    Member::Field(fields) => decl.fields.extend(fields),
                    Member::Method(method) => decl.methods.push(method),
                }
                javadoc = None;
                continue;
            }
            self.pos += self.current_char_len();
            javadoc = None;
        }
    }

    fn try_parse_nested(&mut self, package: &str, javadoc: Option<String>) -> Option<JavaTypeDecl> {
        let save = self.pos;
        let mut look = javadoc.clone();
        self.skip_ws_and_comments(&mut look);
        loop {
            if self.peek() == Some('@') {
                let _ = self.parse_annotation();
                self.skip_ws_and_comments(&mut None);
                continue;
            }
            if let Some(word) = self.peek_word() {
                if is_modifier(&word) {
                    self.pos += word.len();
                    self.skip_ws_and_comments(&mut None);
                    continue;
                }
            }
            break;
        }
        let is_type = ["class", "interface", "enum"]
            .iter()
            .any(|k| self.starts_with(k) && self.is_boundary_after(k));
        self.pos = save;
        if !is_type {
            return None;
        }
        let nested_pkg = if package.is_empty() {
            String::new()
        } else {
            package.to_string()
        };
        self.parse_type(&nested_pkg, javadoc)
    }

    fn parse_member(&mut self, mut javadoc: Option<String>) -> Option<Member> {
        let start_line = self.line();
        let mut annotations = Vec::new();
        let mut modifiers = Vec::new();
        loop {
            self.skip_ws_and_comments(&mut javadoc);
            if self.peek() == Some('@') {
                annotations.push(self.parse_annotation());
                continue;
            }
            if let Some(word) = self.peek_word() {
                if is_modifier(&word) {
                    self.pos += word.len();
                    modifiers.push(word);
                    continue;
                }
            }
            break;
        }
        self.skip_ws_and_comments(&mut javadoc);
        if self.peek() == Some('<') {
            let _ = self.read_balanced('<', '>');
            self.skip_ws_and_comments(&mut None);
        }
        if ["class", "interface", "enum"]
            .iter()
            .any(|k| self.starts_with(k) && self.is_boundary_after(k))
        {
            return None;
        }
        let first = self.read_type_name();
        if first.is_empty() {
            return None;
        }
        self.skip_ws_and_comments(&mut None);
        // constructor
        if self.peek() == Some('(') {
            let params = self.parse_params();
            self.skip_method_tail();
            return Some(Member::Method(JavaMethod {
                name: first,
                return_type: String::new(),
                modifiers,
                annotations,
                javadoc,
                params,
                signature: String::new(),
                start_line,
            }));
        }
        let name = self.read_ident();
        if name.is_empty() {
            return None;
        }
        self.skip_ws_and_comments(&mut None);
        if self.peek() == Some('(') {
            let params = self.parse_params();
            let signature = format!("{} {}({})", first, name, params.iter().map(|p| p.ty.clone()).collect::<Vec<_>>().join(", "));
            self.skip_method_tail();
            return Some(Member::Method(JavaMethod {
                name,
                return_type: first,
                modifiers,
                annotations,
                javadoc,
                params,
                signature,
                start_line,
            }));
        }
        // field(s)
        let mut fields = Vec::new();
        let mut field_name = name;
        loop {
            self.skip_ws_and_comments(&mut None);
            while self.starts_with("[]") {
                self.pos += 2;
                self.skip_ws_and_comments(&mut None);
            }
            fields.push(JavaField {
                name: field_name,
                ty: first.clone(),
                modifiers: modifiers.clone(),
                annotations: annotations.clone(),
                javadoc: javadoc.clone(),
            });
            if self.peek() == Some('=') {
                self.skip_initializer();
            }
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some(',') {
                self.pos += 1;
                self.skip_ws_and_comments(&mut None);
                field_name = self.read_ident();
                continue;
            }
            break;
        }
        self.skip_until_semi();
        Some(Member::Field(fields))
    }

    fn parse_params(&mut self) -> Vec<JavaParam> {
        let mut params = Vec::new();
        if self.peek() != Some('(') {
            return params;
        }
        self.pos += 1;
        loop {
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some(')') {
                self.pos += 1;
                break;
            }
            if self.eof() {
                break;
            }
            let mut annotations = Vec::new();
            while self.peek() == Some('@') {
                annotations.push(self.parse_annotation());
                self.skip_ws_and_comments(&mut None);
            }
            if self.eat_keyword("final") {
                self.skip_ws_and_comments(&mut None);
            }
            let mut ty = self.read_type_name();
            self.skip_ws_and_comments(&mut None);
            if self.starts_with("...") {
                ty.push_str("...");
                self.pos += 3;
                self.skip_ws_and_comments(&mut None);
            }
            let name = self.read_ident();
            params.push(JavaParam {
                name,
                ty,
                annotations,
            });
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some(',') {
                self.pos += 1;
                continue;
            }
            if self.peek() == Some(')') {
                self.pos += 1;
                break;
            }
            self.pos += self.current_char_len();
        }
        params
    }

    fn skip_method_tail(&mut self) {
        self.skip_ws_and_comments(&mut None);
        if self.eat_keyword("throws") {
            loop {
                self.skip_ws_and_comments(&mut None);
                let _ = self.read_type_name();
                self.skip_ws_and_comments(&mut None);
                if self.peek() == Some(',') {
                    self.pos += 1;
                    continue;
                }
                break;
            }
        }
        self.skip_ws_and_comments(&mut None);
        if self.peek() == Some('{') {
            let _ = self.read_balanced('{', '}');
        } else {
            self.skip_until_semi();
        }
    }

    fn parse_annotation(&mut self) -> Annotation {
        if self.peek() == Some('@') {
            self.pos += 1;
        }
        let name = self.read_qualified();
        self.skip_ws_and_comments(&mut None);
        let mut args = Vec::new();
        if self.peek() == Some('(') {
            let inner = self.read_balanced('(', ')');
            args = parse_annotation_args(&inner);
        }
        Annotation { name, args }
    }

    fn read_type_name(&mut self) -> String {
        self.skip_ws_and_comments(&mut None);
        let mut name = self.read_qualified();
        self.skip_ws_and_comments(&mut None);
        if self.peek() == Some('<') {
            name.push_str(&self.read_balanced('<', '>'));
        }
        self.skip_ws_and_comments(&mut None);
        while self.starts_with("[]") {
            name.push_str("[]");
            self.pos += 2;
            self.skip_ws_and_comments(&mut None);
        }
        name
    }

    fn read_qualified(&mut self) -> String {
        self.skip_ws_and_comments(&mut None);
        let mut out = String::new();
        loop {
            let ident = self.read_ident();
            if ident.is_empty() {
                break;
            }
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(&ident);
            let save = self.pos;
            self.skip_ws_and_comments(&mut None);
            if self.peek() == Some('.') {
                self.pos += 1;
                continue;
            }
            self.pos = save;
            break;
        }
        out
    }

    fn read_ident(&mut self) -> String {
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if out.is_empty() {
                if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
                    out.push(ch);
                    self.pos += ch.len_utf8();
                    continue;
                }
                break;
            }
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
                out.push(ch);
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        out
    }

    fn read_balanced(&mut self, open: char, close: char) -> String {
        if self.peek() != Some(open) {
            return String::new();
        }
        let start = self.pos;
        let mut depth = 0;
        let mut in_str = false;
        let mut in_char = false;
        let mut escape = false;
        while let Some(ch) = self.peek() {
            self.pos += ch.len_utf8();
            if in_str || in_char {
                if escape {
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if in_str && ch == '"' {
                    in_str = false;
                } else if in_char && ch == '\'' {
                    in_char = false;
                }
                continue;
            }
            if ch == '"' {
                in_str = true;
                continue;
            }
            if ch == '\'' {
                in_char = true;
                continue;
            }
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    return self.src[start..self.pos].to_string();
                }
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn skip_initializer(&mut self) {
        if self.peek() == Some('=') {
            self.pos += 1;
        }
        let mut depth_paren = 0;
        let mut depth_brace = 0;
        let mut depth_angle = 0;
        let mut in_str = false;
        let mut in_char = false;
        let mut escape = false;
        while let Some(ch) = self.peek() {
            if in_str || in_char {
                self.pos += ch.len_utf8();
                if escape {
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if in_str && ch == '"' {
                    in_str = false;
                } else if in_char && ch == '\'' {
                    in_char = false;
                }
                continue;
            }
            match ch {
                '"' => {
                    in_str = true;
                    self.pos += 1;
                }
                '\'' => {
                    in_char = true;
                    self.pos += 1;
                }
                '(' => {
                    depth_paren += 1;
                    self.pos += 1;
                }
                ')' => {
                    depth_paren -= 1;
                    self.pos += 1;
                }
                '{' => {
                    depth_brace += 1;
                    self.pos += 1;
                }
                '}' => {
                    if depth_brace == 0 && depth_paren == 0 {
                        break;
                    }
                    depth_brace -= 1;
                    self.pos += 1;
                }
                '<' => {
                    depth_angle += 1;
                    self.pos += 1;
                }
                '>' => {
                    if depth_angle > 0 {
                        depth_angle -= 1;
                    }
                    self.pos += 1;
                }
                ',' | ';' if depth_paren == 0 && depth_brace == 0 => break,
                _ => self.pos += ch.len_utf8(),
            }
        }
    }

    fn skip_ws_and_comments(&mut self, javadoc: &mut Option<String>) {
        loop {
            while matches!(self.peek(), Some(c) if c.is_whitespace()) {
                self.pos += self.current_char_len();
            }
            if self.starts_with("//") {
                while let Some(ch) = self.peek() {
                    self.pos += ch.len_utf8();
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.starts_with("/*") {
                let is_doc = self.starts_with("/**") && !self.starts_with("/**/");
                let start = self.pos;
                self.pos += 2;
                while !self.eof() && !self.starts_with("*/") {
                    self.pos += self.current_char_len();
                }
                if self.starts_with("*/") {
                    self.pos += 2;
                }
                if is_doc {
                    *javadoc = Some(self.src[start..self.pos].to_string());
                }
                continue;
            }
            break;
        }
    }

    fn skip_until_semi(&mut self) {
        while let Some(ch) = self.peek() {
            self.pos += ch.len_utf8();
            if ch == ';' {
                break;
            }
        }
    }

    fn eat_keyword(&mut self, word: &str) -> bool {
        if self.starts_with(word) && self.is_boundary_after(word) {
            self.pos += word.len();
            true
        } else {
            false
        }
    }

    fn peek_word(&mut self) -> Option<String> {
        let save = self.pos;
        let word = self.read_ident();
        self.pos = save;
        if word.is_empty() {
            None
        } else {
            Some(word)
        }
    }

    fn starts_with(&self, text: &str) -> bool {
        self.src[self.pos..].starts_with(text)
    }

    fn is_boundary_after(&self, word: &str) -> bool {
        match self.src[self.pos + word.len()..].chars().next() {
            None => true,
            Some(ch) => !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'),
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn current_char_len(&self) -> usize {
        self.peek().map(|c| c.len_utf8()).unwrap_or(1)
    }

    fn line(&self) -> u32 {
        self.src[..self.pos].bytes().filter(|b| *b == b'\n').count() as u32
    }
}

enum Member {
    Field(Vec<JavaField>),
    Method(JavaMethod),
}

fn is_modifier(word: &str) -> bool {
    matches!(
        word,
        "public"
            | "protected"
            | "private"
            | "static"
            | "final"
            | "abstract"
            | "synchronized"
            | "native"
            | "strictfp"
            | "transient"
            | "volatile"
            | "default"
            | "sealed"
            | "non-sealed"
    )
}

fn qualify(package: &str, name: &str) -> String {
    if package.is_empty() {
        name.to_string()
    } else {
        format!("{package}.{name}")
    }
}

pub fn split_type_args(text: &str) -> Vec<String> {
    let inner = text.trim().trim_start_matches('<').trim_end_matches('>');
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    for ch in inner.chars() {
        match ch {
            '<' => {
                depth += 1;
                current.push(ch);
            }
            '>' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                let item = current.trim().to_string();
                if !item.is_empty() {
                    out.push(item);
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let item = current.trim().to_string();
    if !item.is_empty() {
        out.push(item);
    }
    out
}

pub fn raw_type(ty: &str) -> String {
    let ty = ty.trim().trim_end_matches("[]").trim_end_matches("...");
    ty.split('<').next().unwrap_or(ty).trim().to_string()
}

pub fn simple_type(ty: &str) -> String {
    raw_type(ty).rsplit('.').next().unwrap_or(ty).to_string()
}

fn parse_annotation_args(text: &str) -> Vec<(Option<String>, String)> {
    let inner = text.trim().trim_start_matches('(').trim_end_matches(')');
    if inner.trim().is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    let mut in_str = false;
    let mut escape = false;
    for ch in inner.chars() {
        if in_str {
            current.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                current.push(ch);
            }
            '(' | '{' | '<' => {
                depth += 1;
                current.push(ch);
            }
            ')' | '}' | '>' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
        .into_iter()
        .map(|part| {
            if let Some(eq) = part.find('=') {
                let key = part[..eq].trim().to_string();
                let value = unquote(part[eq + 1..].trim());
                (Some(key), value)
            } else {
                (None, unquote(&part))
            }
        })
        .collect()
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if (value.starts_with('"') && value.ends_with('"') && value.len() >= 2)
        || (value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2)
    {
        value[1..value.len() - 1].to_string()
    } else if value.starts_with('{') && value.ends_with('}') {
        value[1..value.len() - 1]
            .split(',')
            .map(|v| unquote(v.trim()))
            .collect::<Vec<_>>()
            .join(",")
    } else {
        value.to_string()
    }
}

pub fn find_type_at_line(file: &JavaFile, line: u32) -> Option<&JavaTypeDecl> {
    fn walk<'a>(types: &'a [JavaTypeDecl], line: u32) -> Option<&'a JavaTypeDecl> {
        for ty in types {
            if line >= ty.start_line && line <= ty.end_line {
                if let Some(nested) = walk(&ty.nested, line) {
                    return Some(nested);
                }
                return Some(ty);
            }
        }
        None
    }
    walk(&file.types, line).or_else(|| file.types.first())
}

pub fn find_method_at_line<'a>(ty: &'a JavaTypeDecl, line: u32) -> Option<&'a JavaMethod> {
    ty.methods
        .iter()
        .rev()
        .find(|m| m.start_line <= line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_controller() {
        let src = r#"
package demo;
import org.springframework.web.bind.annotation.*;
/**
 * 站点接口
 * @menu 站点
 */
@RestController
@RequestMapping("/api/station")
public class TestController {
    /**
     * 导出
     */
    @GetMapping("/export")
    public WebResult<String> export(@RequestParam("key") String key) {
        return null;
    }
}
"#;
        let file = parse_java("TestController.java", src);
        assert_eq!(file.package, "demo");
        assert_eq!(file.types.len(), 1);
        let ty = &file.types[0];
        assert_eq!(ty.name, "TestController");
        assert!(ty.annotation("RequestMapping").is_some());
        assert_eq!(ty.methods.len(), 1);
        assert_eq!(ty.methods[0].name, "export");
        assert_eq!(ty.methods[0].return_type, "WebResult<String>");
        assert_eq!(
            ty.methods[0].annotation("GetMapping").unwrap().value(),
            Some("/export")
        );
    }

    #[test]
    fn parse_dto_fields() {
        let src = r#"
package demo;
public class User {
    /** 用户名 */
    @NotNull
    private String name;
    private int age;
}
"#;
        let file = parse_java("User.java", src);
        assert_eq!(file.types[0].fields.len(), 2);
        assert_eq!(file.types[0].fields[0].name, "name");
        assert!(file.types[0].fields[0].annotation("NotNull").is_some());
    }
}
