//! The Svelte linter's configuration of a file, from what oxlint's configuration says for it.

use std::sync::{Arc, PoisonError, RwLock};

use oxc_linter::{AllowWarnDeny, HostFile};
use rsvelte_kernel::diagnostics::Severity;
use rsvelte_svelte_lint::{Configuration, Directives, LintSettings};
use rsvelte_typescript_semantic::globals::{Declared, Setting};
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::{RawValue, to_raw_value};

use super::PLUGIN;

/// How many configurations a host keeps. A run has up to two for each set of `overrides` that apply
/// together, since only components are given built-in rules; a language server also meets each edit
/// of a configuration file.
const KEPT: usize = 64;

/// The configurations built so far. Most files of a run share one, and to build it, with a
/// thousand globals for `env`, takes longer than to lint a component.
#[derive(Debug, Default)]
pub(super) struct Configurations(RwLock<Vec<(Given, Arc<Configuration>)>>);

impl Configurations {
    /// The configuration of `file`, built for the first file that is given the same.
    pub(super) fn of(&self, file: &HostFile<'_>) -> Arc<Configuration> {
        let find = |known: &[(Given, Arc<Configuration>)]| {
            (known.iter())
                .find(|(given, _)| given.is_of(file))
                .map(|(_, configuration)| Arc::clone(configuration))
        };
        let known = find(&self.0.read().unwrap_or_else(PoisonError::into_inner));
        if let Some(known) = known {
            return known;
        }
        // Built, and the oldest freed, outside the lock: other files wait for neither.
        let given = Given::new(file);
        let configuration = Arc::new(build(&given));
        let built = (given, Arc::clone(&configuration));
        let mut kept = self.0.write().unwrap_or_else(PoisonError::into_inner);
        // Another worker may have built it since.
        if let Some(known) = find(&kept) {
            return known;
        }
        let oldest = (kept.len() == KEPT).then(|| kept.remove(0));
        kept.push(built);
        drop(kept);
        drop(oldest);
        configuration
    }
}

/// What a file is given, which its configuration is built from ([`build`]).
#[derive(Debug)]
struct Given {
    rules: Vec<Rule>,
    /// `settings.svelte`.
    settings: Option<Value>,
    env: Vec<String>,
    globals: Vec<(String, Option<bool>)>,
    report_unused_directives: Option<AllowWarnDeny>,
}

#[derive(Debug)]
struct Rule {
    plugin: String,
    name: String,
    severity: AllowWarnDeny,
    options: Vec<Value>,
}

impl Given {
    #[expect(
        clippy::unneeded_field_pattern,
        reason = "a new field of `HostFile` must fail to compile here until it is compared too"
    )]
    fn new(file: &HostFile<'_>) -> Self {
        let HostFile {
            path: _,
            source_text: _,
            rules,
            settings: _,
            env,
            globals,
            report_unused_directives,
        } = file;
        Self {
            rules: (rules.iter())
                .map(|rule| Rule {
                    plugin: rule.plugin.to_owned(),
                    name: rule.name.to_owned(),
                    severity: rule.severity,
                    options: rule.options.to_vec(),
                })
                .collect(),
            settings: settings(file).cloned(),
            env: env.iter().map(|&env| env.to_owned()).collect(),
            globals: (globals.iter())
                .map(|&(name, writable)| (name.to_owned(), writable))
                .collect(),
            report_unused_directives: *report_unused_directives,
        }
    }

    fn is_of(&self, file: &HostFile<'_>) -> bool {
        let Self {
            rules,
            settings: svelte,
            env,
            globals,
            report_unused_directives,
        } = self;
        *report_unused_directives == file.report_unused_directives
            && svelte.as_ref() == settings(file)
            && *env == file.env
            && (globals.iter())
                .map(|(name, writable)| (name.as_str(), *writable))
                .eq(file.globals.iter().copied())
            && (rules.iter())
                .map(|rule| (&*rule.name, &*rule.plugin, rule.severity, &*rule.options))
                .eq((file.rules.iter())
                    .map(|rule| (rule.name, rule.plugin, rule.severity, rule.options)))
    }
}

fn settings<'c>(file: &HostFile<'c>) -> Option<&'c Value> {
    file.settings.and_then(|settings| settings.get(PLUGIN))
}

/// The rules, `settings.svelte`, the globals `env` and `globals` declare, and oxlint's directive
/// comments. oxlint has checked the options and the settings when it read the configuration.
fn build(given: &Given) -> Configuration {
    let settings = (given.settings.as_ref())
        .and_then(|settings| LintSettings::deserialize(settings).ok())
        .unwrap_or_default();
    let mut configuration = Configuration::new(settings);
    configuration.declare_globals(globals(given));
    configuration.directives(Directives::Oxlint {
        report_unused: given.report_unused_directives.map(severity),
    });
    for rule in &given.rules {
        let name = if rule.plugin == PLUGIN {
            format!("{PLUGIN}/{}", rule.name)
        } else {
            rule.name.clone()
        };
        let options: Vec<Box<RawValue>> = (rule.options.iter())
            .filter_map(|option| to_raw_value(option).ok())
            .collect();
        // A rule that needs options and has none does nothing, as in oxlint, which has checked
        // the options it was given.
        let _needs_options = configuration.rule(&name, severity(rule.severity), &options, &[]);
    }
    configuration
}

const fn severity(severity: AllowWarnDeny) -> Severity {
    match severity {
        AllowWarnDeny::Deny => Severity::Error,
        AllowWarnDeny::Warn | AllowWarnDeny::Allow => Severity::Warning,
    }
}

/// The globals of each environment `env` turns on, from oxlint's own table, and then `globals` over
/// them.
fn globals(given: &Given) -> Declared {
    let environments = (given.env.iter())
        .filter_map(|env| javascript_globals::GLOBALS.get(env.as_str()))
        .flat_map(|set| {
            set.keys()
                .map(move |&name| (name, Setting::flag(set.get(name) == Some(&true))))
        });
    let configured = (given.globals.iter())
        .map(|(name, writable)| (name.as_str(), writable.map_or(Setting::Off, Setting::flag)));
    Declared::with_settings(environments.chain(configured))
}

#[cfg(test)]
mod tests;
