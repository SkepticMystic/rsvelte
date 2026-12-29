use super::*;

#[test]
fn a_program_is_as_listed_with_every_document_and_no_other_component() {
    let env = TypeScriptEnv {
        readers: vec![FileReader {
            extension: ".svelte",
            is_javascript: |_| false,
            imports: |_| Vec::new(),
        }],
        ..TypeScriptEnv::default()
    };
    let files = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(PathBuf::from).collect() };
    let documents = files(&["/App.svelte", "/reached.ts"]);
    let roots = files(&["/App.svelte"]);
    let reached = files(&["/reached.ts", "/package/C.svelte"])
        .into_iter()
        .collect();
    let listed = |program: &[&str]| {
        let program = files(program).into_iter().collect();
        as_listed(&env, &program, &documents, (&roots, &reached))
    };
    assert!(listed(&["/App.svelte", "/reached.ts", "/package/C.svelte"]));
    // The types a language adds.
    assert!(listed(&["/App.svelte", "/reached.ts", "/shims.d.ts"]));
    // `App.svelte` no longer imports `reached.ts`.
    assert!(!listed(&["/App.svelte"]));
    // It now imports a component of a package.
    assert!(!listed(&[
        "/App.svelte",
        "/reached.ts",
        "/package/D.svelte"
    ]));
}
