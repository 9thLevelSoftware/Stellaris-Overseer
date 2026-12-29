//! The player's empire-wide modifiers: every source the save records the
//! empire has (researched techs, traditions, ascension perks, civics and
//! origin, ethics, authority, policies, edicts, timed empire modifiers, situations,
//! ideology tenets, crisis levels and the council), with what each adds from the game files.

use std::collections::BTreeMap;

use serde::Serialize;
use stellaris_gamedata::cond::{Cond, Evaluator, Facts, Tri};
use stellaris_gamedata::modifiers::Fields;
use stellaris_gamedata::GameData;
use stellaris_save::extract::header::EmpireHeader;
use stellaris_save::model::{ResearchedTech, Traditions};
use stellaris_save::Snapshot;

/// One source and what it adds.
#[derive(Debug, Clone, Serialize)]
pub struct ModSource {
    /// tech, tradition, perk, civic, ethic, authority, policy, edict, empire, situation,
    /// tenet, crisis, council
    pub kind: &'static str,
    /// Game key (a council seat is `position:leader trait or position`).
    pub key: String,
    /// Times it counts: tech levels, or the councilor's level for a council position.
    pub times: f64,
    pub fields: Fields,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct EmpireMods {
    /// Every modifier summed over all sources.
    pub total: BTreeMap<String, f64>,
    pub sources: Vec<ModSource>,
}

impl EmpireMods {
    pub fn get(&self, key: &str) -> f64 {
        self.total.get(key).copied().unwrap_or(0.0)
    }

    /// Sum of several modifiers.
    pub fn sum(&self, keys: &[&str]) -> f64 {
        keys.iter().map(|k| self.get(k)).sum()
    }

    /// The sources that add to `key`, largest first: (kind, key, amount).
    pub fn sources_of(&self, key: &str) -> Vec<(&'static str, String, f64)> {
        let mut v: Vec<_> = self
            .sources
            .iter()
            .filter_map(|s| {
                s.fields
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, x)| (s.kind, s.key.clone(), x * s.times))
            })
            .filter(|(_, _, x)| *x != 0.0)
            .collect();
        v.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
        v
    }
}

/// What the save records about the empire, for the game's conditions.
pub fn empire_facts(snap: &Snapshot) -> Facts {
    let e = &snap.empire;
    Facts {
        ethics: e.ethics.iter().cloned().collect(),
        civics: e.civics.iter().cloned().collect(),
        origin: e.origin.clone(),
        authority: e.authority.clone(),
        government: e.government.clone(),
        ascension_perks: snap.traditions.ascension_perks.iter().cloned().collect(),
        traditions: snap.traditions.picks.iter().cloned().collect(),
        technologies: snap
            .research
            .researched
            .iter()
            .map(|t| t.tech.clone())
            .collect(),
        country_flags: snap.gating.country_flags.iter().cloned().collect(),
        nomadic: snap.empire.nomadic,
        global_flags: snap.gating.global_flags.iter().cloned().collect(),
        policy_flags: snap.gating.policy_flags.iter().cloned().collect(),
        country_type: snap.gating.country_type.clone(),
        dlcs: stellaris_gamedata::cond::DlcFacts {
            active: snap.gating.required_dlcs.iter().cloned().collect(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A leader-scope condition seen from the empire: `owner = { X }` is X and
/// `exists = owner` holds; anything else about the leader stays as it is
/// (and so stays undecided).
fn owner_scope(c: &Cond) -> Cond {
    match c {
        Cond::All(v) => Cond::All(v.iter().map(owner_scope).collect()),
        Cond::Any(v) => Cond::Any(v.iter().map(owner_scope).collect()),
        Cond::NoneOf(v) => Cond::NoneOf(v.iter().map(owner_scope).collect()),
        Cond::NotAll(v) => Cond::NotAll(v.iter().map(owner_scope).collect()),
        Cond::Scope { key, inner } if key == "owner" || key == "owner?" => owner_scope(inner),
        Cond::Leaf { key, value, .. } if key == "exists" && value == "owner" => {
            Cond::All(Vec::new())
        }
        other => other.clone(),
    }
}

/// Some effects name another modifier and how much of it counts (a nomad's
/// `tech_space_mining_nomads_mult = 0.10` is a tenth of that static modifier): those are
/// written out.
fn written_out(game: &GameData, f: &Fields) -> Option<Fields> {
    let statics = &game.world.static_modifiers;
    if !f.iter().any(|(k, _)| statics.contains_key(k)) {
        return None;
    }
    let mut out = Fields::new();
    for (k, v) in f {
        match statics.get(k) {
            Some(inner) => out.extend(inner.iter().map(|(ik, iv)| (ik.clone(), iv * v))),
            None => out.push((k.clone(), *v)),
        }
    }
    Some(out)
}

fn push(
    out: &mut EmpireMods,
    game: &GameData,
    kind: &'static str,
    key: &str,
    times: f64,
    f: &Fields,
) {
    if f.is_empty() {
        return;
    }
    let written = written_out(game, f);
    let f = written.as_ref().unwrap_or(f);
    for (k, v) in f {
        *out.total.entry(k.clone()).or_insert(0.0) += v * times;
    }
    out.sources.push(ModSource {
        kind,
        key: key.to_string(),
        times,
        fields: f.clone(),
    });
}

/// Adds a source's own fields, then each of its triggered blocks whose
/// condition holds (`leader`: the condition is written in a leader's scope).
#[allow(clippy::too_many_arguments)]
fn add(
    out: &mut EmpireMods,
    game: &GameData,
    ev: &Evaluator,
    kind: &'static str,
    key: &str,
    label: &str,
    times: f64,
    f: Option<&Fields>,
    leader: bool,
) {
    if let Some(f) = f {
        push(out, game, kind, label, times, f);
    }
    for t in game.modifiers.triggered.get(key).into_iter().flatten() {
        let c = if leader {
            owner_scope(&t.potential)
        } else {
            t.potential.clone()
        };
        if ev.eval(&c).value == Tri::Yes {
            push(out, game, kind, label, times, &t.fields);
        }
    }
}

/// The swapped form of a tech this empire has: the first whose trigger holds, as in the
/// game. None when it has its usual effects, or when the save can't tell.
fn swap_of<'a>(
    game: &'a GameData,
    ev: &Evaluator,
    tech: &str,
) -> Option<&'a stellaris_gamedata::modifiers::TechSwap> {
    for sw in game.modifiers.tech_swaps.get(tech)? {
        match ev.eval(&sw.trigger).value {
            Tri::Yes => return Some(sw),
            Tri::No => {}
            Tri::Unknown => return None,
        }
    }
    None
}

/// Techs, traditions, ascension perks, civics and origin, ethics and authority.
fn core_sources(
    out: &mut EmpireMods,
    game: &GameData,
    ev: &Evaluator,
    header: &EmpireHeader,
    research: &[ResearchedTech],
    traditions: &Traditions,
) {
    let d = &game.modifiers;
    for t in research {
        let f = d.techs.get(&t.tech);
        if let Some(sw) = swap_of(game, ev, &t.tech) {
            let times = t.level.max(1) as f64;
            push(out, game, "tech", &t.tech, times, &sw.fields);
            if !sw.inherit {
                continue;
            }
        }
        add(
            out,
            game,
            ev,
            "tech",
            &t.tech,
            &t.tech,
            t.level.max(1) as f64,
            f,
            false,
        );
    }
    for t in &traditions.picks {
        add(
            out,
            game,
            ev,
            "tradition",
            t,
            t,
            1.0,
            d.traditions.get(t),
            false,
        );
    }
    for p in &traditions.ascension_perks {
        add(out, game, ev, "perk", p, p, 1.0, d.perks.get(p), false);
    }
    for c in header.civics.iter().chain(header.origin.iter()) {
        add(out, game, ev, "civic", c, c, 1.0, d.civics.get(c), false);
    }
    for e in &header.ethics {
        add(out, game, ev, "ethic", e, e, 1.0, d.ethics.get(e), false);
    }
    if let Some(a) = &header.authority {
        add(
            out,
            game,
            ev,
            "authority",
            a,
            a,
            1.0,
            d.authorities.get(a),
            false,
        );
    }
}

/// Another empire's modifiers from what the save records of it: techs,
/// traditions, perks, civics, ethics and authority (its policies, edicts and
/// council are not read).
pub fn country_modifiers(
    game: &GameData,
    header: &EmpireHeader,
    research: &[ResearchedTech],
    traditions: &Traditions,
) -> EmpireMods {
    let f = Facts {
        ethics: header.ethics.iter().cloned().collect(),
        civics: header.civics.iter().cloned().collect(),
        origin: header.origin.clone(),
        authority: header.authority.clone(),
        government: header.government.clone(),
        ascension_perks: traditions.ascension_perks.iter().cloned().collect(),
        traditions: traditions.picks.iter().cloned().collect(),
        technologies: research.iter().map(|t| t.tech.clone()).collect(),
        nomadic: header.nomadic,
        ..Default::default()
    };
    let ev = Evaluator::new(&game.triggers, &f, None);
    let mut out = EmpireMods::default();
    core_sources(&mut out, game, &ev, header, research, traditions);
    out
}

/// A condition about the ideology the empire adopted (`ideology? = { is_materialist = yes }`),
/// answered from its type. `kind` is `materialist`, `xenophobe_militarist`, ...
pub(crate) fn ideology_scope(c: &Cond, kind: Option<&str>) -> Cond {
    let all = |v: &[Cond]| v.iter().map(|c| ideology_scope(c, kind)).collect();
    match c {
        Cond::All(v) => Cond::All(all(v)),
        Cond::Any(v) => Cond::Any(all(v)),
        Cond::NoneOf(v) => Cond::NoneOf(all(v)),
        Cond::NotAll(v) => Cond::NotAll(all(v)),
        Cond::Scope { key, inner } if key == "ideology" || key == "ideology?" => match kind {
            Some(k) => ideology_leaves(inner, k),
            // no ideology: nothing in its scope holds
            None => never(),
        },
        other => other.clone(),
    }
}

fn ideology_leaves(c: &Cond, kind: &str) -> Cond {
    let all = |v: &[Cond]| v.iter().map(|c| ideology_leaves(c, kind)).collect();
    match c {
        Cond::All(v) => Cond::All(all(v)),
        Cond::Any(v) => Cond::Any(all(v)),
        Cond::NoneOf(v) => Cond::NoneOf(all(v)),
        Cond::NotAll(v) => Cond::NotAll(all(v)),
        Cond::Leaf { key, value, .. } if IDEOLOGY_IS.contains(&key.as_str()) => {
            // xenophobe_militarist and xenophobe_pacifist are both xenophobe ideologies
            let is = key
                .strip_prefix("is_")
                .is_some_and(|e| kind == e || kind.starts_with(&format!("{e}_")));
            if is == (value == "yes") {
                Cond::All(Vec::new())
            } else {
                never()
            }
        }
        other => other.clone(),
    }
}

/// A condition that doesn't hold (an empty `Any` would).
pub(crate) fn never() -> Cond {
    Cond::Leaf {
        key: "always".into(),
        op: "=".into(),
        value: "no".into(),
    }
}

const IDEOLOGY_IS: &[&str] = &[
    "is_authoritarian",
    "is_egalitarian",
    "is_materialist",
    "is_militarist",
    "is_pacifist",
    "is_spiritualist",
    "is_xenophile",
    "is_xenophobe",
];

/// What the empire is going through: its situations, the tenets of the ideology it adopted
/// and the menace perks of every crisis level it reached.
fn state_sources(out: &mut EmpireMods, game: &GameData, ev: &Evaluator, snap: &Snapshot) {
    let d = &game.modifiers;
    for s in &snap.situations {
        let Some(m) = d.situations.get(&s.kind) else {
            continue;
        };
        let stage = m.stages.get(s.stage).map(|(_, m)| m);
        let approach = s.approach.as_ref().and_then(|a| m.approaches.get(a));
        for part in [Some(&m.own), stage, approach].into_iter().flatten() {
            push(out, game, "situation", &s.kind, 1.0, &part.fields);
            for t in &part.triggered {
                if ev.eval(&owner_scope(&t.potential)).value == Tri::Yes {
                    if let (Some(x), None) = (t.mult.or(Some(1.0)), &t.mult_script) {
                        push(out, game, "situation", &s.kind, x, &t.fields);
                    }
                }
            }
        }
    }
    let ideology = snap.ideology.as_ref();
    for (tenet, tier) in ideology.iter().flat_map(|i| i.tenets.iter()) {
        let Some(m) = d.tenets.get(tenet) else {
            continue;
        };
        let at = usize::try_from(tier - m.first_tier).ok();
        for t in at.and_then(|i| m.tiers.get(i)).into_iter().flatten() {
            if t.mult_script.is_none() && ev.eval(&t.potential).value == Tri::Yes {
                push(out, game, "tenet", tenet, t.mult.unwrap_or(1.0), &t.fields);
            }
        }
    }
    let kind = ideology.map(|i| i.kind.as_str());
    for perk in snap
        .crisis_levels
        .iter()
        .filter_map(|l| d.crisis_levels.get(l))
        .flatten()
    {
        let Some(m) = d.menace_perks.get(perk) else {
            continue;
        };
        push(out, game, "crisis", perk, 1.0, &m.fields);
        for t in &m.triggered {
            match ev.eval(&ideology_scope(&t.potential, kind)).value {
                Tri::Yes => {
                    push(out, game, "crisis", perk, 1.0, &t.fields);
                    break;
                }
                Tri::No => {}
                Tri::Unknown => break,
            }
        }
    }
}

pub fn empire_modifiers(snap: &Snapshot, game: &GameData) -> EmpireMods {
    let d = &game.modifiers;
    let facts = empire_facts(snap);
    let ev = Evaluator::new(&game.triggers, &facts, None);
    let mut out = EmpireMods::default();
    core_sources(
        &mut out,
        game,
        &ev,
        &snap.empire,
        &snap.research.researched,
        &snap.traditions,
    );
    for p in &snap.policies {
        let k = format!("{}/{}", p.policy, p.selected);
        add(
            &mut out,
            game,
            &ev,
            "policy",
            &k,
            &k,
            1.0,
            d.policies.get(&k),
            false,
        );
    }
    for e in &snap.edicts {
        add(
            &mut out,
            game,
            &ev,
            "edict",
            &e.edict,
            &e.edict,
            1.0,
            d.edicts.get(&e.edict),
            false,
        );
    }
    for m in &snap.country_modifiers {
        add(
            &mut out,
            game,
            &ev,
            "empire",
            m,
            m,
            snap.country_modifier_mults.get(m).copied().unwrap_or(1.0),
            game.world.static_modifiers.get(m),
            false,
        );
    }
    state_sources(&mut out, game, &ev, snap);
    // council: each seat's position (× its leader's skill) and the traits of
    // everyone on it; the ruler sits on the council too.
    let mut seated: Vec<(String, stellaris_core::ids::LeaderId)> = snap
        .council
        .iter()
        .filter_map(|c| c.leader.map(|l| (c.position.clone(), l)))
        .collect();
    if let Some(r) = snap.ruler {
        if !seated.iter().any(|(_, l)| *l == r) {
            seated.push(("ruler".to_string(), r));
        }
    }
    for (position, id) in seated {
        let Some(leader) = snap.leaders.get(&id) else {
            continue;
        };
        let skill = (leader.level.unwrap_or(1) + leader.bonus_skill.unwrap_or(0)).max(1) as f64;
        add(
            &mut out,
            game,
            &ev,
            "council",
            &position,
            &position,
            skill,
            d.councilors.get(&position),
            false,
        );
        for t in &leader.traits {
            let label = format!("{position}:{t}");
            add(
                &mut out,
                game,
                &ev,
                "council",
                t,
                &label,
                1.0,
                d.councilor_traits.get(t),
                true,
            );
        }
    }
    out
}

/// Research speed bonus for one area (`physics`, `society`, `engineering`):
/// `all_technology_research_speed` plus `country_<area>_tech_research_speed`.
pub fn research_speed(m: &EmpireMods, area: &str) -> f64 {
    m.get("all_technology_research_speed") + m.get(&format!("country_{area}_tech_research_speed"))
}

/// A source's name as the game shows it: "Colonization II", "Council: Paranoid", ...
pub fn source_name(game: &GameData, kind: &str, key: &str) -> String {
    match kind {
        "council" => match key.split_once(':') {
            Some((pos, t)) => {
                let who = if pos == "ruler" {
                    "Ruler".to_string()
                } else {
                    game.loc.display(pos)
                };
                format!("{who}: {}", game.loc.display(t))
            }
            None => game.loc.display(key),
        },
        "policy" => key
            .split_once('/')
            .map(|(p, o)| {
                format!(
                    "{}: {}",
                    game.loc.display(&format!("policy_{p}")),
                    game.loc.display(o)
                )
            })
            .unwrap_or_else(|| game.loc.display(key)),
        "edict" => game
            .loc
            .display(&format!("edict_{key}"))
            .replace("edict_", "")
            .to_string(),
        _ => game.loc.display(key),
    }
}
