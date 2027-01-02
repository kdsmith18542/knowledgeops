//! Audits that recompute embeddings.
//!
//! A pack root or signature says which pack this is, not that its vectors are
//! the named model's output. Here the checker picks entries, runs DotProof on
//! their texts, and the results are compared with the pack, integer by integer.
//!
//! The two halves exchange files. [`start`] draws a [`Challenge`] and
//! [`Challenge::texts_jsonl`] writes the texts to embed. [`finish`] derives the
//! same picks again from the challenge and compares DotProof's answers.

use crate::dotproof::decode_vector_base64;
use crate::merkle::{hash_domain, hex, parse_hex};
use crate::pack::{model_digest, verify_pack, ModelBinding, Pack, TrustedRoot};
use crate::policy::searched_entries;
use crate::retrieval::{compare_with_exact_top_k, Claim};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const CHALLENGE_FORMAT: &str = "knowledgeops-audit-challenge/1";
pub const REPORT_FORMAT: &str = "knowledgeops-audit-report/1";

const PICK_DOMAIN: &str = "knowledgeops:audit-pick:v1";
const QUERY_DOMAIN: &str = "knowledgeops:audit-query:v1";
const CHALLENGE_DOMAIN: &str = "knowledgeops:audit-challenge:v1";

/// The id of the query's own text in the exchange files, after the prefix.
const QUERY_ITEM: &str = "query";

/// What `DotProof.Embed` computes. It checks its model files against these
/// hashes, so a pack that names anything else cannot be recomputed with it.
pub const DOTPROOF_WEIGHTS_SHA256: &str =
    "0437e45c94563b09e13cb7a64478fc406947a93cb34a7e05870fc8dcd48e23fd";
pub const DOTPROOF_CONFIG_SHA256: &str =
    "b5bf1f51fc45be473a54718cef92448d90a1be001bf9b9a44b8c7f10a19feaa9";
pub const DOTPROOF_TOKENIZER_SHA256: &str =
    "def76fb086971c7867b829c23a26261e38d9d74e02139253b38aeb9df8b4b50a";
pub const DOTPROOF_ARITHMETIC: &str = "dotproof-int/3";
pub const DOTPROOF_ACTIVATION_BITS: u16 = 16;
pub const DOTPROOF_DIMENSION: usize = 1024;
/// `DotProof.Embed` cuts longer texts to this many tokens.
pub const DOTPROOF_MAX_TOKENS: usize = 2048;

/// A query vector and, when the checker has it, the exact text given to the
/// model. With the text, the audit recomputes the query vector too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub vector: Vec<i32>,
    pub text: Option<String>,
}

impl Query {
    /// Read a query file: an array of integers, or an object with `vector` and
    /// the `text` that was embedded.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| format!("parse query: {e}"))?;
        let array = value
            .get("vector")
            .and_then(|v| v.as_array())
            .or_else(|| value.as_array())
            .ok_or_else(|| "query must be an int array or {\"vector\":[...]}".to_string())?;
        let vector = array
            .iter()
            .map(|v| {
                v.as_i64()
                    .and_then(|n| i32::try_from(n).ok())
                    .ok_or_else(|| "query values must be int32".to_string())
            })
            .collect::<Result<_, _>>()?;
        let text = match value.get("text") {
            None => None,
            Some(serde_json::Value::String(text)) => Some(text.clone()),
            Some(_) => return Err("query text must be a string".into()),
        };
        Ok(Self { vector, text })
    }

    fn digest(&self) -> String {
        let mut vector = Vec::with_capacity(self.vector.len() * 4);
        for value in &self.vector {
            vector.extend_from_slice(&value.to_le_bytes());
        }
        let digest = match &self.text {
            None => hash_domain(QUERY_DOMAIN, &[&vector]),
            Some(text) => hash_domain(QUERY_DOMAIN, &[&vector, text.as_bytes()]),
        };
        hex(&digest)
    }
}

/// The search whose result is audited.
#[derive(Clone, Copy, Debug)]
pub struct Search<'a> {
    pub query: &'a Query,
    pub k: usize,
    /// How many entries just outside the top k to recompute.
    pub boundary: usize,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SeedSource {
    /// Drawn from the operating system's random source for this audit.
    System,
    /// Given by the caller. The pack's maker may have known it.
    Supplied,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ChallengeSearch {
    pub query_sha256: String,
    pub k: usize,
    pub boundary: usize,
}

/// Everything that decides which entries are recomputed. Anyone with the pack
/// can derive the same picks from it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    pub format: String,
    pub pack_root: String,
    /// 32 bytes in hexadecimal.
    pub seed: String,
    pub seed_source: SeedSource,
    /// Random entries asked for, besides those the search fixes.
    pub samples: usize,
    pub search: Option<ChallengeSearch>,
}

/// The entries that a challenge selects, by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picks {
    pub returned: Vec<String>,
    pub boundary: Vec<String>,
    pub random: Vec<String>,
    /// How many entries the random ones were drawn from.
    pub random_population: usize,
}

impl Picks {
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.returned
            .iter()
            .chain(&self.boundary)
            .chain(&self.random)
    }
}

/// A random seed for one audit. Draw it after the pack root is fixed.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub fn fresh_seed() -> Result<[u8; 32], String> {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).map_err(|e| format!("system random source: {e}"))?;
    Ok(seed)
}

/// Pick `samples` of `candidates` (positions in the pack). Each candidate gets a
/// hash of the seed, the pack root and its position, and the smallest hashes win,
/// so every set of that size is equally likely under a random seed.
pub fn pick_random(
    root: &TrustedRoot,
    seed: &[u8; 32],
    candidates: &[usize],
    samples: usize,
) -> Vec<usize> {
    let mut ranked: Vec<([u8; 32], usize)> = candidates
        .iter()
        .map(|&index| {
            let position = (index as u64).to_le_bytes();
            (
                hash_domain(PICK_DOMAIN, &[seed, root.as_bytes(), &position]),
                index,
            )
        })
        .collect();
    ranked.sort_unstable();
    ranked.truncate(samples);
    ranked.into_iter().map(|(_, index)| index).collect()
}

/// Refuse a pack whose vectors `DotProof.Embed` does not claim to produce.
pub fn check_recomputable(pack: &Pack) -> Result<(), String> {
    let ModelBinding {
        name: _,
        weights_sha256,
        config_sha256,
        tokenizer_sha256,
        arithmetic,
        activation_bits,
        dimension,
    } = &pack.model;
    let mut differences = Vec::new();
    for (field, got, want) in [
        ("weights_sha256", weights_sha256, DOTPROOF_WEIGHTS_SHA256),
        ("config_sha256", config_sha256, DOTPROOF_CONFIG_SHA256),
        (
            "tokenizer_sha256",
            tokenizer_sha256,
            DOTPROOF_TOKENIZER_SHA256,
        ),
        ("arithmetic", arithmetic, DOTPROOF_ARITHMETIC),
    ] {
        if got != want {
            differences.push(format!("{field} is {got:?}, DotProof.Embed has {want:?}"));
        }
    }
    if *activation_bits != DOTPROOF_ACTIVATION_BITS {
        differences.push(format!(
            "activation_bits is {activation_bits}, DotProof.Embed has {DOTPROOF_ACTIVATION_BITS}"
        ));
    }
    if *dimension != DOTPROOF_DIMENSION {
        differences.push(format!(
            "dimension is {dimension}, DotProof.Embed has {DOTPROOF_DIMENSION}"
        ));
    }
    if differences.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "this pack's vectors cannot be recomputed: {}",
            differences.join("; ")
        ))
    }
}

/// Start an audit: verify the pack against the trusted root and fix what will be
/// recomputed. Fails if nothing would be.
pub fn start(
    pack: &Pack,
    trusted: &TrustedRoot,
    search: Option<Search>,
    samples: usize,
    seed: [u8; 32],
    seed_source: SeedSource,
) -> Result<Challenge, String> {
    verify_pack(pack, trusted).map_err(|e| e.join("\n"))?;
    check_recomputable(pack)?;
    let challenge = Challenge {
        format: CHALLENGE_FORMAT.into(),
        pack_root: trusted.to_hex(),
        seed: hex(&seed),
        seed_source,
        samples,
        search: search.map(|s| ChallengeSearch {
            query_sha256: s.query.digest(),
            k: s.k,
            boundary: s.boundary,
        }),
    };
    let picks = challenge.picks(pack, trusted, search.map(|s| s.query))?;
    if picks.all().next().is_none() {
        return Err("nothing to recompute: ask for at least one sample".into());
    }
    Ok(challenge)
}

impl Challenge {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let challenge: Self =
            serde_json::from_slice(bytes).map_err(|e| format!("parse challenge: {e}"))?;
        if challenge.format != CHALLENGE_FORMAT {
            return Err(format!(
                "unsupported challenge format: {} (expected {CHALLENGE_FORMAT})",
                challenge.format
            ));
        }
        challenge.seed()?;
        Ok(challenge)
    }

    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("a challenge is valid JSON");
        json.push('\n');
        json
    }

    fn seed(&self) -> Result<[u8; 32], String> {
        parse_hex(&self.seed).ok_or_else(|| "seed must be 64 hexadecimal digits".into())
    }

    /// The entries to recompute. Fails if the challenge is for another pack or
    /// query. The caller must have verified `pack` against `trusted`.
    pub fn picks(
        &self,
        pack: &Pack,
        trusted: &TrustedRoot,
        query: Option<&Query>,
    ) -> Result<Picks, String> {
        if self.pack_root != trusted.to_hex() {
            return Err(format!(
                "the challenge is for pack root {}, not {}",
                self.pack_root,
                trusted.to_hex()
            ));
        }
        let (returned, boundary) = match (&self.search, query) {
            (None, None) => (Vec::new(), Vec::new()),
            (Some(search), Some(query)) => {
                if search.query_sha256 != query.digest() {
                    return Err("the challenge is for another query".into());
                }
                searched_entries(pack, &query.vector, search.k, search.boundary)?
            }
            (Some(_), None) => return Err("the challenge is for a search; give its query".into()),
            (None, Some(_)) => return Err("the challenge is not for a search".into()),
        };
        let fixed: HashSet<&String> = returned.iter().chain(&boundary).collect();
        let candidates: Vec<usize> = (0..pack.entries.len())
            .filter(|&i| !fixed.contains(&pack.entries[i].id))
            .collect();
        let random = pick_random(trusted, &self.seed()?, &candidates, self.samples)
            .into_iter()
            .map(|i| pack.entries[i].id.clone())
            .collect();
        Ok(Picks {
            returned,
            boundary,
            random,
            random_population: candidates.len(),
        })
    }

    /// Put in front of every id in the exchange files, so that answers to one
    /// challenge are not taken for answers to another.
    fn item_prefix(&self, pack: &Pack) -> String {
        let search = self.search.as_ref().map_or_else(Vec::new, |s| {
            let mut bytes = s.query_sha256.as_bytes().to_vec();
            bytes.extend_from_slice(&(s.k as u64).to_le_bytes());
            bytes.extend_from_slice(&(s.boundary as u64).to_le_bytes());
            bytes
        });
        let digest = hash_domain(
            CHALLENGE_DOMAIN,
            &[
                self.pack_root.as_bytes(),
                &model_digest(&pack.model),
                self.seed.as_bytes(),
                &(self.samples as u64).to_le_bytes(),
                &search,
            ],
        );
        hex(&digest[..8])
    }

    /// What DotProof has to embed, in exchange-file order.
    fn items<'a>(&self, pack: &'a Pack, picks: &Picks, query: Option<&'a Query>) -> Vec<Item<'a>> {
        let prefix = self.item_prefix(pack);
        let by_id: BTreeMap<&str, _> = pack.entries.iter().map(|e| (e.id.as_str(), e)).collect();
        let mut items = Vec::new();
        if let Some(Query {
            vector,
            text: Some(text),
        }) = query
        {
            items.push(Item {
                exchange_id: format!("{prefix}/{QUERY_ITEM}"),
                name: "the query".into(),
                text,
                vector,
            });
        }
        items.extend(picks.all().map(|id| {
            let entry = by_id[id.as_str()];
            Item {
                exchange_id: format!("{prefix}/entry/{id}"),
                name: id.clone(),
                text: &entry.text,
                vector: &entry.vector,
            }
        }));
        items
    }

    /// The input for `DotProof.Embed --texts`: one JSON object per line.
    pub fn texts_jsonl(
        &self,
        pack: &Pack,
        trusted: &TrustedRoot,
        query: Option<&Query>,
    ) -> Result<String, String> {
        let picks = self.picks(pack, trusted, query)?;
        let mut out = String::new();
        for item in self.items(pack, &picks, query) {
            let line = serde_json::json!({ "id": item.exchange_id, "text": item.text });
            out.push_str(&line.to_string());
            out.push('\n');
        }
        Ok(out)
    }
}

struct Item<'a> {
    exchange_id: String,
    name: String,
    text: &'a str,
    vector: &'a [i32],
}

#[derive(Deserialize)]
struct Answer {
    id: String,
    #[serde(default)]
    tokens: Option<Vec<i64>>,
    vector: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Every picked vector was recomputed and is equal, and the search result,
    /// if there is one, is right.
    Passed,
    /// A vector differs or the search result is wrong.
    Failed,
    /// The answers are not one for each pick, so the audit decides nothing.
    Incomplete,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum QueryCheck {
    NoSearch,
    /// The query file had no text, so its vector was taken as given.
    NotRecomputed,
    Equal,
    Different,
    Unanswered,
}

/// The chance that the random picks alone expose one bad entry.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RandomPart {
    /// Entries that the random picks were drawn from: all except the returned and
    /// boundary ones.
    pub population: usize,
    pub picked: usize,
    /// `picked / population`, or null when the chance cannot be stated.
    pub chance_to_catch_one_bad_entry: Option<f64>,
    pub assumes: String,
}

impl RandomPart {
    fn new(picks: &Picks, seed_source: SeedSource, complete: bool) -> Self {
        let (population, picked) = (picks.random_population, picks.random.len());
        let (chance, assumes) = if !complete {
            (None, "the answers are incomplete")
        } else if population == 0 {
            (
                None,
                "there are no entries outside the returned and boundary ones",
            )
        } else if picked < population && seed_source == SeedSource::Supplied {
            (
                None,
                "the seed was supplied, so the pack's maker may have known which entries would be picked",
            )
        } else {
            (
                Some(picked as f64 / population as f64),
                "exactly one entry in the population has a wrong vector, the seed was drawn at random after the pack was fixed, and this is the only audit run",
            )
        };
        Self {
            population,
            picked,
            chance_to_catch_one_bad_entry: chance,
            assumes: assumes.into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecomputeReport {
    pub format: String,
    pub verdict: Verdict,
    pub model: ModelBinding,
    /// With the pack and query, enough to derive the picks again.
    pub challenge: Challenge,
    pub returned: Vec<String>,
    pub boundary: Vec<String>,
    pub random: Vec<String>,
    /// Entries picked, without the query.
    pub picked: usize,
    /// Picked entries whose recomputed vector equals the pack's.
    pub equal: usize,
    pub different: Vec<String>,
    pub unanswered: Vec<String>,
    pub query: QueryCheck,
    /// The claimed result is the exact top k. Null without a search.
    pub claimed_matches_exact_top_k: Option<bool>,
    /// Entries whose text reached DotProof's token limit. Anything past the limit
    /// has no effect on the vector, so it is not checked.
    pub texts_at_token_limit: Vec<String>,
    pub random_part: RandomPart,
    pub errors: Vec<String>,
}

/// Finish an audit: compare DotProof's answers with the pack.
///
/// An `Err` means the audit could not be carried out. Otherwise only
/// [`Verdict::Passed`] is a pass. The answers are taken to be DotProof's output;
/// nothing here can tell whether they were copied from the pack.
pub fn finish(
    pack: &Pack,
    trusted: &TrustedRoot,
    challenge: &Challenge,
    query: Option<&Query>,
    claimed: Option<&Claim>,
    answers_jsonl: &str,
) -> Result<RecomputeReport, String> {
    verify_pack(pack, trusted).map_err(|e| e.join("\n"))?;
    check_recomputable(pack)?;
    let picks = challenge.picks(pack, trusted, query)?;
    let picked = picks.all().count();
    if picked == 0 {
        return Err("the challenge picks no entries".into());
    }

    let mut errors = Vec::new();
    let claimed_matches_exact_top_k = match (&challenge.search, query, claimed) {
        (Some(search), Some(query), Some(claimed)) => {
            let result = compare_with_exact_top_k(pack, &query.vector, search.k, claimed);
            let matches = result.is_ok();
            errors.extend(result.err().unwrap_or_default());
            Some(matches)
        }
        (Some(_), _, None) => {
            return Err("the audit is for a search; give the claimed result".into())
        }
        (None, _, Some(_)) => return Err("the audit is not for a search".into()),
        _ => None,
    };

    let items = challenge.items(pack, &picks, query);
    let mut complete = true;
    let mut answers: BTreeMap<String, Answer> = BTreeMap::new();
    let expected: HashSet<&str> = items.iter().map(|i| i.exchange_id.as_str()).collect();
    for (number, line) in answers_jsonl.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let answer: Answer =
            serde_json::from_str(line).map_err(|e| format!("answers line {}: {e}", number + 1))?;
        if !expected.contains(answer.id.as_str()) {
            complete = false;
            errors.push(format!("unexpected answer: {}", answer.id));
        } else if answers.contains_key(&answer.id) {
            complete = false;
            errors.push(format!("repeated answer: {}", answer.id));
        } else {
            answers.insert(answer.id.clone(), answer);
        }
    }

    let mut query_check = match query {
        None => QueryCheck::NoSearch,
        Some(Query { text: None, .. }) => QueryCheck::NotRecomputed,
        Some(_) => QueryCheck::Unanswered,
    };
    let query_item = format!("{}/{QUERY_ITEM}", challenge.item_prefix(pack));
    let (mut equal, mut different) = (0, Vec::new());
    let (mut unanswered, mut texts_at_token_limit) = (Vec::new(), Vec::new());
    for item in &items {
        let is_query = item.exchange_id == query_item;
        let Some(answer) = answers.get(&item.exchange_id) else {
            complete = false;
            errors.push(format!("{}: no answer", item.name));
            if !is_query {
                unanswered.push(item.name.clone());
            }
            continue;
        };
        let vector = decode_vector_base64(&answer.vector)
            .map_err(|e| format!("answer {}: {e}", answer.id))?;
        if vector.is_empty() {
            return Err(format!(
                "answer {} has no vector; DotProof.Embed must run without --tokens-only",
                answer.id
            ));
        }
        if answer.tokens.as_ref().map_or(0, Vec::len) >= DOTPROOF_MAX_TOKENS {
            texts_at_token_limit.push(item.name.clone());
        }
        let same = vector == item.vector;
        if !same {
            errors.push(format!(
                "{}: the recomputed vector differs from the stored one",
                item.name
            ));
        }
        match (is_query, same) {
            (true, true) => query_check = QueryCheck::Equal,
            (true, false) => query_check = QueryCheck::Different,
            (false, true) => equal += 1,
            (false, false) => different.push(item.name.clone()),
        }
    }

    let failed = !different.is_empty()
        || query_check == QueryCheck::Different
        || claimed_matches_exact_top_k == Some(false);
    let verdict = if failed {
        Verdict::Failed
    } else if complete && equal == picked && errors.is_empty() {
        Verdict::Passed
    } else {
        Verdict::Incomplete
    };
    Ok(RecomputeReport {
        format: REPORT_FORMAT.into(),
        verdict,
        model: pack.model.clone(),
        challenge: challenge.clone(),
        random_part: RandomPart::new(&picks, challenge.seed_source, complete),
        returned: picks.returned,
        boundary: picks.boundary,
        random: picks.random,
        picked,
        equal,
        different,
        unanswered,
        query: query_check,
        claimed_matches_exact_top_k,
        texts_at_token_limit,
        errors,
    })
}
