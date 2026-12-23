//! Every step of the shared scenarios (`scenarios/*.feature`) and of
//! `live-only/` (not of `ui-only/`) matches exactly one binding, and every binding is a sentence
//! some scenario uses or `scenarios/STEPS.md` lists. Offline: nothing runs.

use std::collections::BTreeSet;
use std::path::Path;

use crm_chat_integration_networks::run::{needs, scenarios_dir};
use crm_chat_integration_networks::sentence::within;
use crm_chat_integration_networks::steps::{bindings, matching};
use cucumber::feature::Ext as _;
use cucumber::gherkin::{Feature, GherkinEnv};

fn features() -> Vec<Feature> {
    let mut all = parsed(&scenarios_dir());
    all.extend(parsed(&scenarios_dir().join("live-only")));
    all
}

fn parsed(dir: &Path) -> Vec<Feature> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .expect("the scenarios directory")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "feature"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no scenarios in {}", dir.display());
    paths
        .iter()
        .map(|path| {
            Feature::parse_path(path, GherkinEnv::default())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .expand_examples()
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        })
        .collect()
}

fn steps(feature: &Feature) -> Vec<String> {
    let background = feature.background.iter().flat_map(|b| b.steps.iter());
    let scenarios = feature
        .scenarios
        .iter()
        .chain(feature.rules.iter().flat_map(|r| r.scenarios.iter()))
        .flat_map(|s| s.steps.iter());
    let rule_backgrounds = feature
        .rules
        .iter()
        .flat_map(|r| r.background.iter().flat_map(|b| b.steps.iter()));
    background
        .chain(rule_backgrounds)
        .chain(scenarios)
        .map(|step| step.value.clone())
        .collect()
}

/// The runner reads `ui-only/` too, and a file it cannot parse ends every
/// run in an error: a description line may not start with a word such as
/// "Scenarios" or "Given".
#[test]
fn the_ui_only_features_parse() {
    parsed(&scenarios_dir().join("ui-only"));
}

#[test]
fn every_step_matches_exactly_one_binding() {
    let mut problems = Vec::new();
    let mut used = BTreeSet::new();
    let mut total = 0;
    for feature in features() {
        for step in steps(&feature) {
            total += 1;
            let found = matching(&step);
            match found.as_slice() {
                [one] => {
                    used.insert(one.sentence);
                }
                [] => problems.push(format!("{}: no binding for {step:?}", feature.name)),
                many => problems.push(format!(
                    "{}: {step:?} matches {:?}",
                    feature.name,
                    many.iter().map(|b| b.sentence).collect::<Vec<_>>()
                )),
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} of {total} steps:\n{}",
        problems.len(),
        problems.join("\n")
    );
    let unused: Vec<&str> = bindings()
        .iter()
        .map(|b| b.sentence)
        .filter(|s| !used.contains(s))
        .collect();
    println!(
        "{total} steps, {} bindings, {} used by the scenarios; listed in STEPS.md only: {unused:?}",
        bindings().len(),
        used.len()
    );
}

#[test]
fn the_needs_tags_name_vocabulary_capabilities() {
    let known: BTreeSet<&str> = crm_chat_network::vocabulary::ALL
        .iter()
        .chain(crm_chat_network::vocabulary::TEST_ONLY.iter())
        .copied()
        .collect();
    for feature in features() {
        let tags = feature
            .tags
            .iter()
            .chain(feature.scenarios.iter().flat_map(|s| s.tags.iter()));
        for need in needs(tags) {
            assert!(
                known.contains(need.as_str()),
                "{}: unknown @needs:{need}",
                feature.name
            );
        }
    }
}

#[test]
fn within_is_taken_off() {
    assert_eq!(
        within("A gets a push within 10 seconds"),
        ("A gets a push", Some(std::time::Duration::from_secs(10)))
    );
}
