//! Every page in the demo site must parse, type-check, load and render in the
//! sandboxed Aura runtime. The Plant Explorer fetch is completed with the real
//! JSON catalogue so the "done" view is rendered too.

use aura_aui::ThemeTokens;
use aura_logic::{
    compile_document, FetchOutcome, HostAction, InternalData, PageConfig, PageRuntime,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn site_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../site")
}

fn cfg(path: &str) -> PageConfig {
    PageConfig {
        internal: false,
        base_url: format!("http://127.0.0.1:8787{path}"),
        origin: "http://127.0.0.1:8787".into(),
        query: vec![],
        theme: ThemeTokens::light(),
        storage: BTreeMap::new(),
        internal_data: InternalData::default(),
    }
}

#[test]
fn all_site_pages_compile_and_render() {
    let dir = site_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".aui"))
        .collect();
    names.sort();
    assert!(names.len() >= 4, "expected site pages, found {names:?}");
    for name in names {
        let src = std::fs::read_to_string(dir.join(&name)).unwrap();
        let compiled =
            compile_document(&src).unwrap_or_else(|e| panic!("{name} failed to compile: {e:#?}"));
        let mut rt = PageRuntime::new(&compiled.lua, cfg(&format!("/{name}")))
            .unwrap_or_else(|e| panic!("{name} failed to load: {e}"));
        rt.render()
            .unwrap_or_else(|e| panic!("{name} failed to render: {e}"));
        let actions = rt.take_actions();
        if name == "explore.aui" {
            let fetch = actions
                .iter()
                .find_map(|a| match a {
                    HostAction::Fetch(f) => Some(f.clone()),
                    _ => None,
                })
                .expect("explore should fetch its catalogue on load");
            assert_eq!(fetch.url, "/api/plants.json");
            let plants = std::fs::read_to_string(dir.join("data/plants.json")).unwrap();
            rt.deliver_fetch(
                fetch.handle,
                FetchOutcome {
                    ok: true,
                    status: 200,
                    body: plants,
                    url: "http://127.0.0.1:8787/api/plants.json".into(),
                    headers: vec![("content-type".into(), "application/json".into())],
                    error: None,
                },
            )
            .expect("fetch callback should run");
            let done = rt.render().expect("done state should render");
            let mut text = String::new();
            fn walk(n: &aura_aui::WidgetNode, out: &mut String) {
                if let Some(aura_aui::PropValue::Str(s)) = n.prop("text") {
                    out.push_str(s);
                    out.push('\n');
                }
                for c in &n.children {
                    walk(c, out);
                }
            }
            walk(&done.root, &mut text);
            assert!(
                text.contains("Echeveria"),
                "plants missing from rendered tree"
            );
            assert!(
                text.contains("Showing 6 of 6 plants"),
                "summary missing:\n{text}"
            );
        }
    }
}

#[test]
fn all_example_documents_compile_and_render() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".aui"))
        .collect();
    names.sort();
    assert!(names.len() >= 3, "expected example pages, found {names:?}");
    for name in names {
        let src = std::fs::read_to_string(dir.join(&name)).unwrap();
        let compiled = compile_document(&src)
            .unwrap_or_else(|e| panic!("examples/{name} failed to compile: {e:#?}"));
        let mut rt = PageRuntime::new(&compiled.lua, cfg("/examples"))
            .unwrap_or_else(|e| panic!("examples/{name} failed to load: {e}"));
        rt.render()
            .unwrap_or_else(|e| panic!("examples/{name} failed to render: {e}"));
    }
}
