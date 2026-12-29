use std::path::Path;
use std::sync::Arc;

use oxc_linter::{AllowWarnDeny, EnabledHostRule, HostFile};
use serde_json::{Map, Value, json};

use super::{Configurations, KEPT};

const NO_INSPECT: EnabledHostRule<'static> = EnabledHostRule {
    plugin: "svelte",
    name: "no-inspect",
    severity: AllowWarnDeny::Deny,
    options: &[],
};

fn file<'c>(rules: &'c [EnabledHostRule<'c>], env: &[&'c str]) -> HostFile<'c> {
    HostFile {
        path: Path::new("App.svelte"),
        source_text: "",
        rules,
        settings: None,
        env: env.to_vec(),
        globals: Vec::new(),
        report_unused_directives: None,
    }
}

#[test]
fn files_given_the_same_share_a_configuration() {
    let configurations = Configurations::default();
    let first = configurations.of(&file(&[NO_INSPECT], &["browser"]));
    let second = configurations.of(&HostFile {
        path: Path::new("Other.svelte"),
        source_text: "<p></p>",
        ..file(&[NO_INSPECT], &["browser"])
    });
    assert!(Arc::ptr_eq(&first, &second));
    assert!(first.globals().declares("window"));
    assert_eq!(first.rules().len(), 1);
}

#[test]
fn each_part_of_what_a_file_is_given_makes_another_configuration() {
    let configurations = Configurations::default();
    let first = configurations.of(&file(&[NO_INSPECT], &[]));
    let options = [json!({ "a": 1 })];
    let settings: Map<String, Value> =
        Map::from_iter([("svelte".to_owned(), json!({ "ignoreWarnings": ["x"] }))]);
    let warned = [EnabledHostRule {
        severity: AllowWarnDeny::Warn,
        ..NO_INSPECT
    }];
    let optioned = [EnabledHostRule {
        options: &options,
        ..NO_INSPECT
    }];
    let built_in = [EnabledHostRule {
        plugin: "eslint",
        ..NO_INSPECT
    }];
    let renamed = [EnabledHostRule {
        name: "no-at-html-tags",
        ..NO_INSPECT
    }];
    let two = [NO_INSPECT, renamed[0]];
    let others = [
        file(&[], &[]),
        file(&two, &[]),
        file(&warned, &[]),
        file(&optioned, &[]),
        file(&built_in, &[]),
        file(&renamed, &[]),
        file(&[NO_INSPECT], &["browser"]),
        HostFile {
            settings: Some(&settings),
            ..file(&[NO_INSPECT], &[])
        },
        HostFile {
            globals: vec![("foo", None)],
            ..file(&[NO_INSPECT], &[])
        },
        HostFile {
            globals: vec![("foo", Some(true))],
            ..file(&[NO_INSPECT], &[])
        },
        HostFile {
            report_unused_directives: Some(AllowWarnDeny::Warn),
            ..file(&[NO_INSPECT], &[])
        },
    ];
    let mut seen = vec![first];
    for other in &others {
        let configuration = configurations.of(other);
        assert!(
            !seen.iter().any(|seen| Arc::ptr_eq(seen, &configuration)),
            "{other:?} shares another's configuration"
        );
        seen.push(configuration);
    }
}

#[test]
fn the_oldest_configuration_makes_room() {
    let configurations = Configurations::default();
    let names: Vec<String> = (0..=KEPT).map(|n| format!("global{n}")).collect();
    let of = |name: &str| {
        configurations.of(&HostFile {
            globals: vec![(name, Some(false))],
            ..file(&[], &[])
        })
    };
    let built: Vec<_> = names.iter().map(|name| of(name)).collect();
    assert!(Arc::ptr_eq(&built[KEPT], &of(&names[KEPT])));
    assert!(Arc::ptr_eq(&built[1], &of(&names[1])));
    assert!(!Arc::ptr_eq(&built[0], &of(&names[0])));
}
