//! What an empire is going through counts in its modifiers: situations, ideology tenets, crisis
//! levels, swapped techs and modifiers that count in part. The figures come from the game files
//! (skipped when no Stellaris install is found) on a snapshot dressed up like the nomad empire
//! of GitHub issue 6, whose research a month they explain to the decimal.

mod common;

use common::*;
use stellaris_save::model::{Ideology, ResearchedTech, Situation};
use stellaris_save::Snapshot;
use stellaris_techtree::mods::{empire_modifiers, research_speed, EmpireMods};

/// The mid-game fixture, changed by `f`, and how `key` moves with it.
fn moved(f: impl Fn(&mut Snapshot), keys: &[&str]) -> Option<Vec<f64>> {
    let g = game()?;
    let before = empire_modifiers(&snap("mid_2264_06_07.sav"), g);
    let mut s = snap("mid_2264_06_07.sav");
    f(&mut s);
    let after = empire_modifiers(&s, g);
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let gain = |m: &EmpireMods, k: &str| m.get(k);
    Some(
        keys.iter()
            .map(|k| round(gain(&after, k) - gain(&before, k)))
            .collect(),
    )
}

#[test]
fn a_situations_stage_and_approach_count() {
    let reserves = |stage: usize| {
        move |s: &mut Snapshot| {
            s.situations = vec![Situation {
                kind: "situation_nomad_economy".into(),
                stage,
                approach: Some("situation_nomad_economy_full_spending".into()),
                progress: 141_000.0,
                size: Some(141_000.0),
            }]
        }
    };
    let keys = [
        "all_technology_research_speed",
        "planet_stability_add",
        "planet_building_build_speed_mult",
    ];
    let Some(high) = moved(reserves(3), &keys) else {
        return;
    };
    assert_eq!(high, [0.1, 10.0, 0.5]);
    assert_eq!(moved(reserves(2), &keys).unwrap(), [0.0, 5.0, 0.5]);
}

#[test]
fn crisis_levels_give_their_menace_perks() {
    let on = |levels: &'static [&'static str], ideology: Option<&'static str>| {
        move |s: &mut Snapshot| {
            s.crisis_levels = levels.iter().map(|l| l.to_string()).collect();
            s.ideology = ideology.map(|k| Ideology {
                kind: k.into(),
                tenets: Vec::new(),
            });
        }
    };
    const FOUR: &[&str] = &[
        "crisis_force_of_will_level_1",
        "crisis_force_of_will_level_2",
        "crisis_force_of_will_level_3",
        "crisis_force_of_will_level_4",
    ];
    let keys = ["country_physics_tech_research_speed", "envoys_add"];
    let Some(four) = moved(on(FOUR, Some("materialist")), &keys) else {
        return;
    };
    assert_eq!(four, [0.25, 2.0], "Golden Age and Persuasion");
    // the fifth level's perk depends on the ideology
    let fifth: &[&str] = &["crisis_force_of_will_level_5"];
    let keys = [
        "country_physics_tech_research_speed",
        "planet_stability_add",
    ];
    let of = |i: Option<&'static str>| moved(on(fifth, i), &keys).unwrap();
    assert_eq!(of(Some("materialist")), [0.3, 10.0]);
    assert_eq!(of(Some("spiritualist")), [0.0, 10.0]);
    assert_eq!(of(None), [0.0, 0.0]);
}

#[test]
fn tenets_count_at_their_tier() {
    let hold = |tier: i64, nomadic: bool| {
        move |s: &mut Snapshot| {
            s.empire.nomadic = nomadic;
            s.ideology = Some(Ideology {
                kind: "materialist".into(),
                tenets: vec![("tenet_observation".into(), tier)],
            });
        }
    };
    let keys = [
        "station_researchers_produces_mult",
        "planet_jobs_society_research_produces_mult",
    ];
    let Some(settled) = moved(hold(3, false), &keys) else {
        return;
    };
    assert_eq!(settled, [0.6, 0.3]);
    assert_eq!(moved(hold(1, false), &keys).unwrap(), [0.2, 0.1]);
    // the same tenet helps a nomad's waystations instead
    let physics = ["starbase_collected_system_physics_research_mult"];
    let g = game().unwrap();
    let mut s = snap("mid_2264_06_07.sav");
    hold(3, true)(&mut s);
    let with = empire_modifiers(&s, g).get(physics[0]);
    s.ideology = None;
    let without = empire_modifiers(&s, g).get(physics[0]);
    assert!((with - without - 0.6).abs() < 1e-9, "{with} {without}");
}

#[test]
fn a_modifier_can_count_in_part() {
    let Some(part) = moved(
        |s| {
            s.country_modifiers.push("enclave_modifier".into());
            s.country_modifier_mults
                .insert("enclave_modifier".into(), 0.07142);
        },
        &["country_naval_cap_mult"],
    ) else {
        return;
    };
    assert_eq!(part, [0.007142]);
}

#[test]
fn a_nomad_has_the_swapped_form_of_a_tech() {
    let Some(g) = game() else { return };
    let of = |nomadic: bool| {
        let mut s = snap("mid_2264_06_07.sav");
        s.empire.nomadic = nomadic;
        // a nomad has the first waystation tech, by which the game's own trigger knows it
        s.research.researched = vec![ResearchedTech {
            tech: "tech_space_mining_1".into(),
            level: 1,
        }];
        let m = empire_modifiers(&s, g);
        let own = |k: &str| {
            (m.sources_of(k).iter())
                .filter(|(kind, _, _)| *kind == "tech")
                .map(|(_, _, v)| *v)
                .sum::<f64>()
        };
        (
            own("station_gatherers_produces_mult"),
            own("starbase_collected_system_minerals_mult"),
        )
    };
    assert_eq!(of(false), (0.1, 0.0));
    assert_eq!(of(true), (0.0, 0.1));
}

/// The nomad of issue 6 gained 9345.85389 points on a society tech in one month: 4607.32959
/// research × (1 + speed) and 269.4146 its ships picked up. That speed is +97%: +62% from what
/// was counted before, +10% from its situation and +25% from its crisis path.
#[test]
fn issue_6_gains_what_the_save_says() {
    let Some(g) = game() else { return };
    let speed = |s: &Snapshot| research_speed(&empire_modifiers(s, g), "society");
    let mut s = snap("mid_2264_06_07.sav");
    let before = speed(&s);
    s.situations = vec![Situation {
        kind: "situation_nomad_economy".into(),
        stage: 3,
        approach: None,
        progress: 0.0,
        size: None,
    }];
    s.crisis_levels = vec!["crisis_force_of_will_level_3".into()];
    let gained = speed(&s) - before;
    assert!((gained - 0.35).abs() < 1e-9, "{gained}");
    let month = 4607.32959 * (1.0 + 0.62 + gained) + 269.4146;
    assert!((month - 9345.85389).abs() < 0.001, "{month}");
}
