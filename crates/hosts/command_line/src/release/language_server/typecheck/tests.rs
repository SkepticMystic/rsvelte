use std::collections::HashMap;
use std::sync::Arc;

use oxc_language_server::uri_utils::file_path_to_uri;
use tower_lsp_server::LspService;
use tower_lsp_server::gen_lsp_types::Diagnostic;

use super::super::plugins;
use super::{State, Texts, TypeCheck, run};

#[tokio::test]
async fn a_check_that_panics_or_stops_takes_no_error_away() {
    let state = Arc::<State>::default();
    let (_feed, mut current) = plugins::feed();
    let mut client = None;
    let (_service, _socket) = LspService::new(|own| {
        client = Some(own.clone());
        TypeCheck::new(own, current.clone(), Arc::clone(&state))
    });
    let client = client.expect("the service makes its server");
    let uri = file_path_to_uri(std::env::temp_dir()).expect("a URI");
    let shown = HashMap::from([(uri, vec![Diagnostic::default()])]);
    let mut now = shown.clone();
    let mut projects = Vec::new();
    let texts = Texts::now(&state, &mut current);
    let is_over = run(&client, &mut projects, &mut now, texts, |_, _| {
        panic!("a check")
    })
    .await;
    let texts = Texts::now(&state, &mut current);
    assert!(!run(&client, &mut projects, &mut now, texts, |_, _| false).await);
    assert_eq!(now, shown);
    // Else the next change is checked at once, as one that waited for too long.
    assert!(is_over);
}
