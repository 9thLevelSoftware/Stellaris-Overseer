//! What a nomad's waystations gather a month, by the game's own rules.
//!
//! A body with a mining or research station makes its deposits × (1 + the bonuses of whoever owns
//! the space + the body's own, such as an Arc Furnace). That is the figure the game shows under
//! the system's name. A waystation there takes a copy of the resources its modules collect, adds
//! what the modules make themselves, and multiplies the lot by its Collection Efficiency.
//! Checked against the game's own tooltips and the stockpiles of a 4.6.2 save: docs/save-format.md.

use std::collections::{BTreeMap, BTreeSet};

use stellaris_gamedata::world::{eval3, StationAdd, WorldDefs};
use stellaris_gamedata::GameData;
use stellaris_save::model::{Body, Snapshot, Starbase};

use crate::mods::EmpireMods;

/// Where a nomad works deposits. Settled empires do it with stations inside their borders;
/// nomads have no borders, only waystations, and each module there collects its resources from
/// every mining or research station in the system, whoever owns it.
#[derive(Default)]
pub struct Waystations {
    /// System → the resources your waystation there collects.
    pub collects: BTreeMap<u64, BTreeSet<String>>,
    /// Systems where you may build a megastructure that needs a wayline: a waystation of yours
    /// joined to one of level 2 or more.
    pub build: BTreeSet<u64>,
    /// System → how much more or less your waystation there collects by its level.
    pub by_level: BTreeMap<u64, f64>,
}

fn level_of(s: &Starbase) -> u32 {
    (s.level.as_deref())
        .and_then(|l| l.strip_prefix("starbase_level_waystation_"))
        .and_then(|l| l.parse().ok())
        .unwrap_or(0)
}

impl Waystations {
    pub fn of(starbases: &[Starbase], techs: &BTreeSet<&str>, w: &WorldDefs) -> Waystations {
        let has = |k: &str, v: &str| match k {
            "always" => Some(v == "yes"),
            "has_technology" => Some(techs.contains(v)),
            _ => None,
        };
        let mine: Vec<(&Starbase, u64)> = (starbases.iter())
            .filter(|s| level_of(s) > 0)
            .filter_map(|s| Some((s, s.system.as_ref()?.id.0)))
            .collect();
        let big: BTreeSet<u64> = (mine.iter())
            .filter(|(s, _)| level_of(s) >= 2)
            .filter_map(|(s, _)| s.network)
            .collect();
        let mut out = Waystations::default();
        for (s, sys) in mine {
            let e = out.collects.entry(sys).or_default();
            for takes in s.modules.iter().filter_map(|m| w.station_collects.get(m)) {
                e.extend(
                    (takes.iter())
                        .filter(|(_, c)| eval3(c, &has) == Some(true))
                        .map(|(r, _)| r.clone()),
                );
            }
            let mult = w.waystation_mult.get(&level_of(s)).copied().unwrap_or(0.0);
            let best = out.by_level.entry(sys).or_insert(mult);
            *best = best.max(mult);
            if level_of(s) >= 2 || s.network.is_some_and(|n| big.contains(&n)) {
                out.build.insert(sys);
            }
        }
        out
    }

    pub fn takes(&self, sys: u64, res: &str) -> bool {
        self.collects.get(&sys).is_some_and(|r| r.contains(res))
    }
}

pub(crate) const GATHER: &str = "station_gatherers_produces_mult";
pub(crate) const RESEARCH: &str = "station_researchers_produces_mult";

/// A station works this body's deposits: one that orbits it, or a megastructure that took its
/// place. Without either, nothing is made there and there is nothing to collect.
pub(crate) fn manned(b: &Body) -> bool {
    b.has_station
        || (b.mega_kinds.iter())
            .any(|k| k.starts_with("dyson_swarm") || k.starts_with("orbital_arc_furnace"))
}

/// Which of a furnace's processes runs: `overclock_arc_furnace_4_alloys` → `alloys`.
pub(crate) fn furnace_process(overclock: &str) -> Option<String> {
    overclock
        .strip_prefix("overclock_arc_furnace_")
        .and_then(|x| x.split_once('_'))
        .map(|x| x.1.to_string())
}

/// What an empire's stations add to a deposit, as a share of it.
#[derive(Default)]
pub struct StationBonus {
    pub each: BTreeMap<String, f64>,
    /// For a resource its income doesn't settle.
    pub any: f64,
    /// Worked out from its income, not from its techs and traditions.
    pub known: bool,
}

impl StationBonus {
    pub fn of(&self, res: &str) -> f64 {
        self.each.get(res).copied().unwrap_or(self.any)
    }
}

/// An empire's bonus from what each resource's income gives. A resource without enough income to
/// tell, or one far off the rest (that is something of one body, not of the empire), gets the
/// figure most of them share, and what only it gets (`one`, by the empire's techs and traditions).
fn settle(found: &BTreeMap<&String, f64>, one: &dyn Fn(&str) -> f64) -> Option<StationBonus> {
    let mut v: Vec<f64> = found.iter().map(|(k, x)| x - one(k)).collect();
    v.sort_by(f64::total_cmp);
    let mid = *v.get(v.len() / 2)?;
    // the value most of them share; the middle one when no two agree
    let shared = |x: f64| v.iter().filter(|y| (**y - x).abs() < 0.005).count();
    let any = (v.iter().copied()).fold(mid, |a, b| if shared(b) > shared(a) { b } else { a });
    let each = (found.iter())
        .map(|(k, x)| {
            let all = any + one(k);
            let near = (x - all).abs() <= 0.65;
            (k.to_string(), if near { *x } else { all })
        })
        .collect();
    Some(StationBonus {
        each,
        any,
        known: true,
    })
}

/// Works out what stations make, for every empire, and what a nomad's waystations collect of it.
pub struct Gatherer<'a> {
    snap: &'a Snapshot,
    game: &'a GameData,
    em: &'a EmpireMods,
    pub ways: Waystations,
    /// Country → what its mining and its research stations add.
    owners: BTreeMap<u64, [StationBonus; 2]>,
    /// System → what the waystations of nomads its owner has no pact with take off, by
    /// `station_*_produces_mult`.
    cuts: BTreeMap<u64, BTreeMap<String, f64>>,
    /// System → the process of the Arc Furnace there.
    modes: BTreeMap<u64, String>,
}

impl<'a> Gatherer<'a> {
    pub fn new(snap: &'a Snapshot, game: &'a GameData, em: &'a EmpireMods) -> Gatherer<'a> {
        let mut out = Gatherer {
            snap,
            game,
            em,
            ways: Waystations::default(),
            owners: BTreeMap::new(),
            cuts: BTreeMap::new(),
            modes: BTreeMap::new(),
        };
        if snap.empire.nomadic {
            let techs = (snap.research.researched.iter())
                .map(|t| t.tech.as_str())
                .collect();
            out.ways = Waystations::of(&snap.starbases, &techs, &game.world);
        }
        let mut space: BTreeMap<u64, u64> = BTreeMap::new();
        for b in out.bodies() {
            let Some(sys) = b.system.as_ref().map(|s| s.id.0) else {
                continue;
            };
            if let Some(o) = b.system_owner {
                space.insert(sys, o);
            }
            if let Some(m) = b.overclock.as_deref().and_then(furnace_process) {
                out.modes.insert(sys, m);
            }
        }
        let partners: BTreeMap<u64, &Vec<u64>> = (snap.diplomacy.empires.iter())
            .map(|e| (e.header.country.0, &e.wayline_partners))
            .collect();
        for w in &snap.waystation_sites {
            let Some(o) = space.get(&w.system) else {
                continue;
            };
            if *o == w.owner || partners.get(&w.owner).is_some_and(|p| p.contains(o)) {
                continue;
            }
            let cut = out.cuts.entry(w.system).or_default();
            for (k, v) in (w.modules.iter())
                .filter_map(|m| game.world.station_cuts.get(m))
                .flatten()
            {
                *cut.entry(k.clone()).or_insert(0.0) += v;
            }
        }
        out.owners = out.station_bonuses();
        out
    }

    fn bodies(&self) -> impl Iterator<Item = &'a Body> {
        (self.snap.galaxy_bodies.iter()).chain(self.snap.territory.iter())
    }

    /// The save has every empire's income from its stations but not their bonuses. A deposit makes
    /// its amount × (1 + the empire's bonus + the body's + the cut of a foreign waystation), so
    /// what the income has beyond the parts that are known is the empire's own. In a war it has
    /// the stations it occupies in it too, and not its own that others hold.
    fn station_bonuses(&self) -> BTreeMap<u64, [StationBonus; 2]> {
        type Sums = BTreeMap<String, (f64, f64)>;
        let mut sums: BTreeMap<u64, [Sums; 2]> = BTreeMap::new();
        for b in self.bodies() {
            let Some(o) = b.controller else {
                continue;
            };
            for (k, v, research) in self.deposits(b) {
                let e = sums.entry(o).or_default()[usize::from(research)]
                    .entry(k.to_string())
                    .or_default();
                e.0 += v;
                e.1 += v * (1.0 + self.body_bonus(b, k, research) + self.cut(b, k, research));
            }
        }
        let mut out = BTreeMap::new();
        for e in &self.snap.diplomacy.empires {
            let c = e.header.country.0;
            let Some(sums) = sums.get(&c) else {
                continue;
            };
            let own;
            let mods = if c == self.snap.player.country.0 {
                self.em
            } else {
                own = crate::mods::country_modifiers(
                    self.game,
                    &e.header,
                    &e.research,
                    &e.traditions,
                );
                &own
            };
            let mut both: [StationBonus; 2] = Default::default();
            for (i, kind) in ["gatherers", "researchers"].iter().enumerate() {
                let one = |res: &str| mods.get(&format!("station_{kind}_{res}_produces_mult"));
                let found: BTreeMap<&String, f64> = (sums[i].iter())
                    .filter(|(_, (base, _))| *base >= 1.0)
                    .filter_map(|(k, (base, known))| {
                        Some((k, (e.station_income[i].get(k)? - known) / base))
                    })
                    .collect();
                both[i] = settle(&found, &one).unwrap_or_else(|| StationBonus {
                    each: BTreeMap::new(),
                    any: mods.get(&format!("station_{kind}_produces_mult")),
                    known: false,
                });
            }
            out.insert(c, both);
        }
        out
    }

    /// The deposits a station works at this body: (resource, amount, whether it is research).
    fn deposits(&self, b: &'a Body) -> Vec<(&'a str, f64, bool)> {
        let mut out = Vec::new();
        if !manned(b) {
            return out;
        }
        let mode = (b.system.as_ref()).and_then(|s| self.modes.get(&s.id.0));
        for def in (b.deposits.iter()).filter_map(|d| self.game.world.deposits.get(d)) {
            let Some(cat) = (def.category.as_deref()).filter(|c| c.starts_with("orbital_")) else {
                continue;
            };
            let research = cat.contains("research");
            let process = (def.produces_when.iter()).find(|(t, _)| {
                mode.is_some_and(|m| t.strip_prefix("arc_furnace_overclock_") == Some(m))
            });
            out.extend(
                (def.produces.iter())
                    .chain(process.into_iter().flat_map(|(_, a)| a.iter()))
                    .map(|(k, v)| (k.as_str(), *v, research)),
            );
        }
        out
    }

    fn body_bonus(&self, b: &Body, res: &str, research: bool) -> f64 {
        let field = if research { RESEARCH } else { GATHER };
        let one = field.replace("_produces", &format!("_{res}_produces"));
        (b.modifiers.iter())
            .filter_map(|m| self.game.world.static_modifiers.get(m))
            .flatten()
            .filter(|(k, _)| k == field || *k == one)
            .map(|(_, v)| v)
            .sum()
    }

    fn cut(&self, b: &Body, res: &str, research: bool) -> f64 {
        let Some(m) = (b.system.as_ref()).and_then(|s| self.cuts.get(&s.id.0)) else {
            return 0.0;
        };
        let field = if research { RESEARCH } else { GATHER };
        let one = field.replace("_produces", &format!("_{res}_produces"));
        m.get(field).copied().unwrap_or(0.0) + m.get(&one).copied().unwrap_or(0.0)
    }

    /// What an empire's mining stations add.
    pub fn mining(&self, country: u64) -> Option<&StationBonus> {
        self.owners.get(&country).map(|x| &x[0])
    }

    /// What the station at `b` adds to a deposit of `res`, besides the body's own bonuses: the
    /// bonus of whoever holds it, less what a waystation takes in the space of an empire without
    /// a pact.
    pub fn owner_bonus(&self, b: &Body, res: &str, research: bool) -> f64 {
        let own = (b.controller.or(b.system_owner))
            .and_then(|o| self.owners.get(&o))
            .map_or(0.0, |x| x[usize::from(research)].of(res));
        own + self.cut(b, res, research)
    }

    /// Your waystation's share of what is made in `sys`: 1 plus its Collection Efficiency.
    pub fn share(&self, sys: u64, res: &str) -> f64 {
        (1.0 + self.ways.by_level.get(&sys).copied().unwrap_or(0.0)
            + self.em.get("starbase_collected_system_resources_mult")
            + self
                .em
                .get(&format!("starbase_collected_system_{res}_mult")))
        .max(0.0)
    }

    /// What the station at a body makes a month, as the game counts it into the figure under the
    /// system's name. Nothing without a station.
    pub fn body_makes(&self, b: &'a Body) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        for (k, v, research) in self.deposits(b) {
            let all = 1.0 + self.owner_bonus(b, k, research) + self.body_bonus(b, k, research);
            *out.entry(k.to_string()).or_insert(0.0) += (v * all).max(0.0);
        }
        out
    }

    /// Whether a condition of a module holds in the waystation's system. None: the save doesn't
    /// say, and what hangs on it isn't counted.
    fn holds(&self, s: &Starbase, k: &str, v: &str) -> Option<bool> {
        let snap = self.snap;
        let star = s.star_class.as_deref().unwrap_or_default();
        let yes = |b: bool| Some(b == (v == "yes"));
        match k {
            "always" => yes(true),
            "is_star_class" => Some(star == v),
            "is_binary_star" => yes(star.contains("_binary_")),
            "is_trinary_star" => yes(star.contains("_trinary_")),
            "is_quaternary_star" => yes(star.contains("_quaternary_")),
            "is_multiple_star" => yes(["_binary_", "_trinary_", "_quaternary_"]
                .iter()
                .any(|x| star.contains(x))),
            "has_technology" => Some(snap.research.researched.iter().any(|t| t.tech == v)),
            "has_ascension_perk" => Some(snap.traditions.ascension_perks.iter().any(|p| p == v)),
            "has_country_flag" => Some(snap.gating.country_flags.iter().any(|f| f == v)),
            _ => None,
        }
    }

    fn star_value(&self, s: &Starbase, key: &str, deep: u8) -> f64 {
        let Some(v) = self.game.world.star_values.get(key).filter(|_| deep < 4) else {
            return 0.0;
        };
        let sum = v.base
            + (v.adds.iter())
                .filter(|(c, _)| eval3(c, &|k, x| self.holds(s, k, x)) == Some(true))
                .map(|(_, a)| a)
                .sum::<f64>();
        sum * (v.mult.as_deref()).map_or(1.0, |m| self.star_value(s, m, deep + 1))
    }

    fn module_adds(&self, s: &Starbase, a: &StationAdd, colonies: usize) -> f64 {
        if let Some(c) = &a.when {
            if eval3(c, &|k, x| self.holds(s, k, x)) != Some(true) {
                return 0.0;
            }
        }
        a.amount
            * match a.per.as_deref() {
                None => 1.0,
                Some(p) if p.ends_with("num_planetary_colonies_in_system") => colonies as f64,
                Some(p) => match p.strip_prefix("value:") {
                    Some(k) => self.star_value(s, k, 0),
                    None => 0.0,
                },
            }
    }

    /// System → what your waystation there gathers a month (see `month`).
    pub fn by_system(&self) -> BTreeMap<u64, BTreeMap<String, f64>> {
        let month = self.month();
        (self.snap.starbases.iter())
            .filter_map(|s| Some((s.system.as_ref()?.id.0, month.get(&s.id.0)?.clone())))
            .collect()
    }

    /// Waystation (its starbase id) → what it gathers a month. A waystation that is full of a
    /// resource gathers no more of it until a ship picks it up; that is not taken off here.
    pub fn month(&self) -> BTreeMap<u64, BTreeMap<String, f64>> {
        let w = &self.game.world;
        let mut at: BTreeMap<u64, Vec<&'a Body>> = BTreeMap::new();
        for b in self.bodies() {
            if let Some(s) = &b.system {
                if self.ways.collects.contains_key(&s.id.0) {
                    at.entry(s.id.0).or_default().push(b);
                }
            }
        }
        let mut out = BTreeMap::new();
        for s in self.snap.starbases.iter().filter(|s| level_of(s) > 0) {
            let Some(sys) = s.system.as_ref().map(|r| r.id.0) else {
                continue;
            };
            let none = Vec::new();
            let bodies = at.get(&sys).unwrap_or(&none);
            let mut m: BTreeMap<String, f64> = BTreeMap::new();
            for b in bodies {
                for (k, v) in self.body_makes(b) {
                    if self.ways.takes(sys, &k) {
                        *m.entry(k).or_insert(0.0) += v;
                    }
                }
            }
            let colonies = bodies.iter().filter(|b| b.owner.is_some()).count();
            for a in (s.modules.iter())
                .filter_map(|k| w.station_adds.get(k))
                .flatten()
            {
                let v = self.module_adds(s, a, colonies);
                if v != 0.0 {
                    *m.entry(a.resource.clone()).or_insert(0.0) += v;
                }
            }
            for (k, v) in m.iter_mut() {
                *v *= self.share(sys, k);
            }
            m.retain(|_, v| *v > 0.0);
            out.insert(s.id.0, m);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bonus_far_off_the_rest_is_not_the_empires() {
        // an empire of the 4.6.2 save, and one resource a single body earned a lot more of
        let keys = ["alloys", "energy", "minerals", "motes", "gases", "food"].map(String::from);
        let got = [1.745, 1.728, 1.863, 1.695, 1.695, 5.0];
        let found = keys.iter().zip(got).collect();
        let b = settle(&found, &|k| if k == "minerals" { 0.1 } else { 0.0 }).unwrap();
        let near = |k: &str, v: f64| assert!((b.of(k) - v).abs() < 1e-9, "{k} {}", b.of(k));
        near("motes", 1.695);
        near("energy", 1.728);
        near("minerals", 1.863);
        near("alloys", 1.745);
        near("food", 1.695);
        near("never seen", 1.695);
        assert!(b.known && settle(&BTreeMap::new(), &|_| 0.0).is_none());
    }

    use stellaris_core::ids::{StarbaseId, SystemId};
    use stellaris_gamedata::cond::Cond;
    use stellaris_save::model::SystemRef;

    #[test]
    fn a_waystation_collects_by_its_modules_and_builds_by_its_wayline() {
        let always = |v: &str| Cond::Leaf {
            key: "always".into(),
            op: "=".into(),
            value: v.into(),
        };
        let tech = Cond::Leaf {
            key: "has_technology".into(),
            op: "=".into(),
            value: "tech_x".into(),
        };
        let mut w = WorldDefs {
            waystation_mult: BTreeMap::from([(1, -0.25), (2, 0.0), (3, 0.25)]),
            ..Default::default()
        };
        w.station_collects.insert(
            "mining".into(),
            BTreeMap::from([("minerals".into(), always("yes"))]),
        );
        w.station_collects.insert(
            "refinery".into(),
            BTreeMap::from([("rare_crystals".into(), tech)]),
        );
        let way = |id, sys, level: &str, modules: &[&str], network| Starbase {
            id: StarbaseId(id),
            system: Some(SystemRef {
                id: SystemId(sys),
                name: None,
            }),
            level: Some(format!("starbase_level_{level}")),
            starbase_type: None,
            modules: modules.iter().map(|m| m.to_string()).collect(),
            buildings: Vec::new(),
            station_ship: None,
            defense_platforms: 0,
            defense_platform_power: 0.0,
            construction: Vec::new(),
            stock: BTreeMap::new(),
            fill: None,
            network,
            star_class: None,
        };
        let bases = [
            way(1, 10, "waystation_1", &["mining", "refinery"], Some(0)),
            way(2, 11, "waystation_2", &[], Some(0)),
            way(3, 12, "waystation_1", &["mining"], Some(1)),
            way(4, 13, "civilian_arkship_1", &["mining"], None),
        ];
        let out = Waystations::of(&bases, &BTreeSet::new(), &w);
        assert!(out.takes(10, "minerals") && !out.takes(10, "rare_crystals"));
        assert_eq!(
            (out.by_level.get(&10), out.by_level.get(&11)),
            (Some(&-0.25), Some(&0.0)),
            "a small one collects less"
        );
        assert!(!out.takes(11, "minerals") && !out.takes(13, "minerals"));
        assert_eq!(
            out.build,
            BTreeSet::from([10, 11]),
            "joined to a level 2 one"
        );
        let out = Waystations::of(&bases, &BTreeSet::from(["tech_x"]), &w);
        assert!(out.takes(10, "rare_crystals"), "once its tech is known");
    }
}
