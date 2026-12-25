//! Architecture tripwires, not a Rust visibility/security boundary. Native policy
//! tests remain authoritative. Parse items so tests/comments/strings cannot hide
//! production code following a test-only block.
use std::{fs, path::Path};
use syn::{
    visit::{self, Visit},
    Attribute, Item,
};

fn test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Path>()
                .is_ok_and(|path| path.is_ident("test"))
    })
}

struct Boundary<'a> {
    forbidden: &'a [&'a str],
    violations: Vec<String>,
}
impl Boundary<'_> {
    fn check_worker(&mut self, path: &[String]) {
        if self.forbidden.contains(&"Store") && path.iter().any(|name| name == "tui_actions") {
            let index = path.iter().position(|name| name == "tui_actions").unwrap();
            let name = path.get(index + 1).map(String::as_str).unwrap_or("self");
            // DTO variants and transport handles are allowed; factories are not.
            if !matches!(
                name,
                "self"
                    | "RestartCandidate"
                    | "Runner"
                    | "RunnerError"
                    | "ManagerJob"
                    | "WorkspaceWork"
            ) {
                self.violations.push(path.join("::"));
            }
        }
    }
}
impl<'ast> Visit<'ast> for Boundary<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        let attributes = match item {
            Item::Const(i) => &i.attrs,
            Item::Enum(i) => &i.attrs,
            Item::ExternCrate(i) => &i.attrs,
            Item::Fn(i) => &i.attrs,
            Item::ForeignMod(i) => &i.attrs,
            Item::Impl(i) => &i.attrs,
            Item::Macro(i) => &i.attrs,
            Item::Mod(i) => &i.attrs,
            Item::Static(i) => &i.attrs,
            Item::Struct(i) => &i.attrs,
            Item::Trait(i) => &i.attrs,
            Item::TraitAlias(i) => &i.attrs,
            Item::Type(i) => &i.attrs,
            Item::Union(i) => &i.attrs,
            Item::Use(i) => &i.attrs,
            _ => panic!("Unclassified Rust item; update boundary scanner"),
        };
        if !test_only(attributes) {
            visit::visit_item(self, item);
        }
    }
    fn visit_path(&mut self, path: &'ast syn::Path) {
        for segment in &path.segments {
            if self.forbidden.iter().any(|name| segment.ident == name)
                && (path.segments.len() > 1
                    || segment.ident.to_string().starts_with(char::is_uppercase))
            {
                self.violations.push(segment.ident.to_string());
            }
        }
        self.check_worker(
            &path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect::<Vec<_>>(),
        );
        visit::visit_path(self, path);
    }
    fn visit_use_tree(&mut self, tree: &'ast syn::UseTree) {
        fn imports(tree: &syn::UseTree, prefix: &mut Vec<String>, paths: &mut Vec<Vec<String>>) {
            match tree {
                syn::UseTree::Path(path) => {
                    prefix.push(path.ident.to_string());
                    imports(&path.tree, prefix, paths);
                    prefix.pop();
                }
                syn::UseTree::Group(group) => {
                    for tree in &group.items {
                        imports(tree, prefix, paths);
                    }
                }
                syn::UseTree::Name(name) => {
                    let mut path = prefix.clone();
                    path.push(name.ident.to_string());
                    paths.push(path);
                }
                syn::UseTree::Rename(rename) => {
                    let mut path = prefix.clone();
                    path.push(rename.ident.to_string());
                    paths.push(path);
                }
                syn::UseTree::Glob(_) => {
                    let mut path = prefix.clone();
                    path.push("*".into());
                    paths.push(path);
                }
            }
        }
        let mut paths = vec![];
        imports(tree, &mut vec![], &mut paths);
        for path in paths {
            for name in &path {
                if self.forbidden.contains(&name.as_str()) {
                    self.violations.push(name.clone());
                }
            }
            self.check_worker(&path);
        }
        // The helper already traverses grouped imports completely.
    }
}
fn violations(source: &str, forbidden: &[&str]) -> Vec<String> {
    let parsed = syn::parse_file(source).expect("Parse Rust source for architecture check");
    let mut boundary = Boundary {
        forbidden,
        violations: vec![],
    };
    boundary.visit_file(&parsed);
    boundary.violations
}
fn check(path: &Path, forbidden: &[&str]) {
    let source = fs::read_to_string(path).unwrap();
    let violations = violations(&source, forbidden);
    assert!(
        violations.is_empty(),
        "{} crosses the application boundary: {violations:?}",
        path.display()
    );
}
#[test]
fn frontend_cannot_construct_native_execution_or_storage() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden = [
        "Store",
        "Engine",
        "engine",
        "LiveApplication",
        "rusqlite",
        "anchored_sqlite",
    ];
    check(&root.join("tui.rs"), &forbidden);
    for entry in fs::read_dir(root.join("tui")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "rs")
            && !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("_tests.rs")
        {
            check(&path, &forbidden);
        }
    }
}
#[test]
fn backend_cannot_import_terminal_presentation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.extension().is_some_and(|extension| extension == "rs")
            && !name.ends_with("_tests.rs")
            && !matches!(
                name.as_ref(),
                "main.rs"
                    | "tui.rs"
                    | "markdown.rs"
                    | "workspace_presentation.rs"
                    | "reviewer_presentation.rs"
            )
        {
            check(&path, &["tui", "ratatui", "crossterm", "markdown"]);
        }
    }
}
#[test]
fn scanner_checks_aliases_and_production_after_test_items() {
    assert!(violations("// Store\nconst MESSAGE: &str = \"Engine\"; #[cfg(test)] mod tests { use crate::store::Store; }", &["Store", "Engine"]).is_empty());
    assert_eq!(violations("#[cfg(test)] mod tests {} use crate::store::Store as Repository; fn run() { Repository::open(); }", &["Store"]), ["Store"]);
    assert_eq!(violations("#[cfg(test)] use crate::engine::Engine; fn run() { crate::application::LiveApplication::new(); }", &["Engine", "LiveApplication"]), ["LiveApplication"]);
}

#[test]
fn scanner_rejects_worker_factories_but_allows_transport_data() {
    assert!(violations(
        "use crate::tui_actions::{Runner, self}; fn run(_: Runner) {}",
        &["Store"]
    )
    .is_empty());
    assert!(!violations(
        "use crate::tui_actions::{resume as launch}; fn run() { launch(); }",
        &["Store"]
    )
    .is_empty());
    assert!(!violations("fn run() { crate::tui_actions::resume(); }", &["Store"]).is_empty());
}

#[test]
fn shared_formatters_cannot_access_native_storage_or_terminal_widgets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for name in [
        "workspace_presentation.rs",
        "reviewer_presentation.rs",
        "text_preview.rs",
    ] {
        check(
            &root.join(name),
            &[
                "Store",
                "Engine",
                "LiveApplication",
                "rusqlite",
                "ratatui",
                "crossterm",
            ],
        );
    }
}

#[test]
fn scanner_distinguishes_local_names_from_module_paths() {
    assert!(violations(
        "fn report() { let markdown = true; let _ = markdown; }",
        &["markdown"]
    )
    .is_empty());
    assert!(!violations(
        r#"fn report() { crate::markdown::raw("data"); }"#,
        &["markdown"]
    )
    .is_empty());
}
