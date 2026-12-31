//! Rank files for inspection. Identifier matches include text in comments and
//! strings and carry no claim of a resolved dependency.
use super::{RepositoryFacts, SourceRecord};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Files = BTreeSet<usize>;

pub(super) fn suggest(
    sources: &[SourceRecord],
    ids: &HashMap<String, usize>,
    facts: &RepositoryFacts,
    targets: &[String],
) -> BTreeMap<String, Vec<String>> {
    // Source indices are in repository path order, also the tie breaker.
    let seeds: Files = sources
        .iter()
        .enumerate()
        .filter(|(_, file)| targets.contains(&file.relative))
        .map(|(i, _)| i)
        .collect();
    if seeds.is_empty() {
        return BTreeMap::new();
    }
    let mut definitions: BTreeMap<&str, Files> = BTreeMap::new();
    for symbol in &facts.symbols {
        if symbol.name != "anonymous"
            && !matches!(
                symbol.kind.as_str(),
                "use_declaration" | "mod_item" | "impl_item"
            )
        {
            definitions
                .entry(&symbol.name)
                .or_default()
                .insert(ids[&symbol.file_id]);
        }
    }
    let mut reverse = vec![Files::new(); sources.len()];
    for edge in &facts.dependencies {
        reverse[ids[&edge.to_file_id]].insert(ids[&edge.from_file_id]);
    }
    // Only keep names present in a target, then count each file once per name.
    let word = Regex::new(r"\b[A-Za-z_][A-Za-z_0-9]*\b").expect("identifier regex");
    let mut matches: HashMap<&str, Files> = HashMap::new();
    for &seed in &seeds {
        for token in word.find_iter(&sources[seed].content) {
            if let Some((&name, _)) = definitions.get_key_value(token.as_str()) {
                matches.entry(name).or_default().insert(seed);
            }
        }
    }
    for (i, source) in sources.iter().enumerate() {
        if !seeds.contains(&i) {
            for token in word.find_iter(&source.content) {
                if let Some(files) = matches.get_mut(token.as_str()) {
                    files.insert(i);
                }
            }
        }
    }
    let mut result = BTreeMap::new();
    for seed in seeds {
        let mut mentions = BTreeMap::new();
        let mut owners = BTreeMap::new();
        for (name, declared) in &definitions {
            let Some(files) = matches.get(name) else {
                continue;
            };
            if files.len() < 2 || !files.contains(&seed) {
                continue;
            }
            // A common name is weaker evidence. A shared declaration only
            // counts once, even when both files define it.
            let weight = 1.0 / (files.len() - 1) as f64;
            if declared.contains(&seed) {
                for &other in files {
                    if other != seed {
                        *mentions.entry(other).or_insert(0.0) += weight;
                    }
                }
            } else {
                for &other in declared.intersection(files) {
                    *owners.entry(other).or_insert(0.0) += weight;
                }
            }
        }
        for (other, score) in owners {
            *mentions.entry(other).or_insert(0.0) += score;
        }
        let direct = &reverse[seed];
        let second: Files = direct
            .iter()
            .flat_map(|&f| &reverse[f])
            .copied()
            .filter(|&f| f != seed && !direct.contains(&f))
            .collect();
        let imports = direct.iter().chain(&second).copied();
        let mut scores = BTreeMap::new();
        for (i, file) in imports.enumerate() {
            scores.insert(file, 1.0 / (i + 1) as f64);
        }
        for (i, file) in ranked(mentions).into_iter().enumerate() {
            *scores.entry(file).or_insert(0.0) += 1.0 / (i + 1) as f64;
        }
        let paths = ranked(scores)
            .into_iter()
            .take(3)
            .map(|i| sources[i].relative.clone())
            .collect();
        result.insert(sources[seed].relative.clone(), paths);
    }
    result
}

fn ranked(scores: BTreeMap<usize, f64>) -> Vec<usize> {
    let mut files: Vec<_> = scores.into_iter().collect();
    files.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
    files.into_iter().map(|(file, _)| file).collect()
}
