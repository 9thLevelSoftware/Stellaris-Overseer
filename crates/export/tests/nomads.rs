//! A nomad's figures: what waystations gather, the Operational Reserves, monthly market trades and
//! an arkship's own. The numbers are those of the game itself, in a 4.6.2 campaign (docs/save-format.md).

use std::path::PathBuf;
use std::sync::OnceLock;

use stellaris_core::ids::{PlanetId, StarbaseId, SystemId};
use stellaris_export::gather::Gatherer;
use stellaris_export::mods::empire_modifiers;
use stellaris_export::report::RESERVES;
use stellaris_export::ExportConfig;
use stellaris_gamedata::GameData;
use stellaris_save::model::*;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn game() -> Option<&'static GameData> {
    static GAME: OnceLock<Option<GameData>> = OnceLock::new();
    GAME.get_or_init(|| {
        let p = std::env::var("STELLARIS_GAME_PATH")
            .map(PathBuf::from)
            .ok()
            .or_else(|| {
                let cfg = root().join("stellaris-overseer.toml");
                (cfg.exists())
                    .then(|| stellaris_core::Config::resolve(Some(&cfg)).ok()?.game_path)
                    .flatten()
            })
            .or_else(stellaris_core::paths::detect_game_path)?;
        (p.join("common/technology").is_dir()).then(|| GameData::load(&p).expect("game data loads"))
    })
    .as_ref()
}

fn snap() -> Snapshot {
    let p = root().join("tests/fixtures/mid_2264_06_07.sav");
    let save = stellaris_save::load_save(&p).expect("fixture loads");
    stellaris_save::snapshot(&save, None).expect("snapshot builds")
}

const SYS: u64 = 243;

fn body(id: u64, owner: u64, deposits: &[&str], station: bool) -> Body {
    let system = SystemRef {
        id: SystemId(SYS),
        name: None,
    };
    Body {
        id: PlanetId(id),
        name: None,
        class: Some("pc_asteroid".into()),
        size: Some(5),
        system: Some(system),
        owner: None,
        owned_by_player: false,
        deposits: deposits.iter().map(|d| d.to_string()).collect(),
        modifiers: vec!["orbital_arc_furnace_4_mod".into()],
        flags: Vec::new(),
        controller: Some(owner),
        has_station: station,
        megastructure: false,
        mega_kinds: Vec::new(),
        overclock: None,
        system_owner: Some(owner),
        terraformed_by: None,
        moon_of: None,
    }
}

/// The player as a nomad with a level 3 waystation among the furnace bodies of another empire,
/// whose stations earn what the game showed there.
fn upstoth(s: &mut Snapshot, pact: bool) -> u64 {
    let me = s.player.country.0;
    let host = (s.diplomacy.empires.iter())
        .map(|e| e.header.country.0)
        .find(|c| *c != me)
        .unwrap();
    s.empire.nomadic = true;
    s.territory.clear();
    s.galaxy_bodies = (0..19)
        .map(|i| body(i, host, &["d_arc_furnace_4"], true))
        .collect();
    s.galaxy_bodies[0].overclock = Some("overclock_arc_furnace_4_alloys".into());
    // one body nobody works: nothing is made there
    s.galaxy_bodies
        .push(body(99, host, &["d_arc_furnace_4"], false));
    let modules = vec![
        "waystation_mining_module".to_string(),
        "waystation_hydroponics_module".to_string(),
        "waystation_observatory".to_string(),
    ];
    s.waystation_sites = vec![WaystationSite {
        system: SYS,
        owner: me,
        modules: modules.clone(),
    }];
    for e in &mut s.diplomacy.empires {
        if e.header.country.0 == host {
            e.station_income = [
                [("alloys".to_string(), 198.5975)].into(),
                Default::default(),
            ];
        }
        if e.header.country.0 == me {
            e.wayline_partners = if pact { vec![host] } else { Vec::new() };
        }
    }
    s.starbases = vec![Starbase {
        id: StarbaseId(1),
        system: Some(SystemRef {
            id: SystemId(SYS),
            name: None,
        }),
        level: Some("starbase_level_waystation_3".into()),
        starbase_type: None,
        modules,
        buildings: Vec::new(),
        station_ship: None,
        defense_platforms: 0,
        defense_platform_power: 0.0,
        construction: Vec::new(),
        stock: Default::default(),
        fill: None,
        network: None,
        star_class: Some("sc_g".into()),
    }];
    host
}

#[test]
fn a_waystation_gathers_what_the_stations_make_times_its_efficiency() {
    let Some(g) = game() else { return };
    for pact in [false, true] {
        let mut s = snap();
        upstoth(&mut s, pact);
        let em = empire_modifiers(&s, g);
        let gather = Gatherer::new(&s, g, &em);
        let first = &s.galaxy_bodies[0];
        // the owner's bonus is what its income shows; the furnace adds 100% and a foreign
        // waystation without a pact takes 25 points off
        let own = 198.5975 / 57.0 - 2.0;
        assert!((gather.owner_bonus(first, "alloys", false) - own).abs() < 1e-9);
        let made: f64 = (s.galaxy_bodies.iter())
            .map(|b| gather.body_makes(b).get("alloys").copied().unwrap_or(0.0))
            .sum();
        assert!(
            (made - 198.5975).abs() < 1e-6,
            "{made}: only the 19 worked bodies"
        );
        let month = &gather.month()[&1];
        let at = |k: &str| month.get(k).copied().unwrap_or(0.0);
        assert!((at("alloys") - made * gather.share(SYS, "alloys")).abs() < 1e-6);
        assert!(
            gather.share(SYS, "alloys") >= 1.25,
            "level 3 collects a quarter more"
        );
        // the modules' own: food from hydroponics, a point of physics from a G star
        assert!((at("food") - 10.0 * gather.share(SYS, "food")).abs() < 1e-6);
        let physics = gather.share(SYS, "physics_research");
        assert!((at("physics_research") - physics).abs() < 1e-6, "{month:?}");
        assert_eq!(gather.by_system()[&SYS], *month);
    }
}

#[test]
fn a_pact_ends_the_cut() {
    let Some(g) = game() else { return };
    // another nomad's waystation takes its share in your space too, unless you have a pact
    let bonus = |pact: bool| {
        let mut s = snap();
        let host = upstoth(&mut s, pact);
        // a second system the waystation doesn't touch: it fixes the owner's bonus
        let mut far = body(500, host, &["d_arc_furnace_4"], true);
        far.system.as_mut().unwrap().id = SystemId(7);
        far.overclock = Some("overclock_arc_furnace_4_alloys".into());
        let far_id = far.id;
        s.galaxy_bodies.push(far);
        let em = empire_modifiers(&s, g);
        let gather = Gatherer::new(&s, g, &em);
        let far = s.galaxy_bodies.iter().find(|b| b.id == far_id).unwrap();
        gather.owner_bonus(far, "alloys", false)
            - gather.owner_bonus(&s.galaxy_bodies[0], "alloys", false)
    };
    assert!((bonus(false) - 0.25).abs() < 1e-9);
    assert!(bonus(true).abs() < 1e-9);
}

#[test]
fn energy_and_minerals_are_one_store_for_a_nomad() {
    let Some(g) = game() else { return };
    let mut s = snap();
    upstoth(&mut s, false);
    s.situations = vec![Situation {
        kind: "situation_nomad_economy".into(),
        stage: 3,
        approach: None,
        progress: 136_000.0,
        size: Some(136_000.0),
    }];
    let r = stellaris_export::build(&s, g, &ExportConfig::default());
    let e = r.economy.as_ref().unwrap();
    let row = |k: &str| e.resources.iter().find(|r| r.key == k).unwrap();
    let both = row(RESERVES);
    assert_eq!(e.resources[0].key, RESERVES);
    assert_eq!(both.stockpile, Some(136_000.0));
    assert_eq!(both.capacity, Some(136_000.0));
    assert_eq!(both.level.as_ref().map(|l| l.stage), Some(3));
    for k in ["energy", "minerals"] {
        assert!(row(k).pooled && row(k).stockpile.is_none(), "{k}");
    }
    let sum = row("energy").net.unwrap() + row("minerals").net.unwrap();
    assert!((both.net.unwrap() - sum).abs() < 1e-9);
    assert!(row("alloys").gathers.unwrap() > 198.0);
    let w = e.waystations.as_ref().unwrap();
    assert_eq!(w.gathers, w.stations[0].gathers);
}

#[test]
fn monthly_trades_count_in_the_month() {
    let Some(g) = game() else { return };
    let trade = |buys, amount, limit| MonthlyTrade {
        resource: "consumer_goods".into(),
        amount,
        buys,
        limit,
    };
    let run = |trades: Vec<MonthlyTrade>| {
        let mut s = snap();
        s.market.as_mut().unwrap().monthly = trades;
        let was = s.economy.net.clone();
        let price = stellaris_export::world::market_prices(&s, g)["consumer_goods"];
        let fee = stellaris_export::monthly::fee(&s, g);
        stellaris_export::monthly::complete(&mut s, g);
        let moved = |k: &str| {
            s.economy.net.get(k).copied().unwrap_or(0.0) - was.get(k).copied().unwrap_or(0.0)
        };
        (moved("consumer_goods"), moved("trade"), price, fee)
    };
    let (goods, paid, price, fee) = run(vec![trade(true, 100.0, None)]);
    assert!((0.05..=0.3).contains(&fee), "{fee}");
    assert!((goods - 100.0).abs() < 1e-9);
    assert!((paid + 100.0 * price * (1.0 + fee)).abs() < 1e-6);
    let (goods, got, ..) = run(vec![trade(false, 50.0, None)]);
    assert!((goods + 50.0).abs() < 1e-9);
    assert!((got - 50.0 * price * (1.0 - fee)).abs() < 1e-6);
    // a limit that isn't met: no trade
    let (goods, paid, ..) = run(vec![trade(true, 100.0, Some(price * 0.5))]);
    assert_eq!((goods, paid), (0.0, 0.0));
}

#[test]
fn an_arkships_figures_are_the_games() {
    let Some(g) = game() else { return };
    let mut s = snap();
    s.empire.nomadic = true;
    s.empire.capital = Some(s.planets[0].colony_id);
    s.economy.income_by_category = vec![(
        "country_base".into(),
        [("energy".to_string(), 20.0), ("alloys".to_string(), 5.0)].into(),
    )];
    let net = |s: &Snapshot, i: usize, k: &str| {
        (s.planets[i].profits.as_ref().unwrap().get(k).copied()).unwrap_or(0.0)
    };
    // the capital tooltip of 2376.10.16: 430 energy and 539 consumer goods short
    let p = s.planets[0].profits.as_mut().unwrap();
    p.clear();
    p.insert("energy".into(), -430.0);
    p.insert("consumer_goods".into(), -540.0);
    p.insert("alloys".into(), -40.0);
    p.insert("trade".into(), 16_000.0);
    stellaris_export::monthly::complete(&mut s, g);
    assert_eq!(net(&s, 0, "energy"), -410.0);
    assert_eq!(net(&s, 0, "alloys"), -35.0);
    let short = 430.0 * 0.125 + 540.0 * 0.25 + 40.0 * 0.5;
    assert_eq!(net(&s, 0, "trade"), 16_000.0 - short);
}

#[test]
fn a_furnace_of_others_is_worth_its_best_process_not_the_one_it_runs() {
    let Some(g) = game() else { return };
    let at = ("orbital_arc_furnace".to_string(), SYS);
    let stage4 = |s: &Snapshot, running: bool| {
        let m = stellaris_export::world::megastructures(s, g);
        let l = if running {
            &m.site_running
        } else {
            &m.site_ladders
        };
        l[&at].iter().find(|r| r.stage == 4).unwrap().clone()
    };
    let mut s = snap();
    upstoth(&mut s, false);
    s.starbases.clear();
    s.empire.nomadic = false;
    s.galaxy_bodies[0].class = Some("pc_molten".into());
    s.galaxy_bodies[0].mega_kinds = vec!["orbital_arc_furnace_4".into()];
    s.galaxy_bodies[0].overclock = Some("overclock_arc_furnace_4_minerals".into());
    // you could switch it once it is yours; until then it makes what its owner set
    let (now, worth) = (stage4(&s, true), stage4(&s, false));
    assert!(now.process.is_some() && now.process != worth.process);
    assert!(now.makes["minerals"] > 0.0 && !now.makes.contains_key("alloys"));
    // the upkeep its owner pays, by the game files and without your discounts
    let base = g.defs.megastructures["orbital_arc_furnace_4"].upkeep["energy"];
    let mult: f64 = (g.world.overclocks["overclock_arc_furnace_4_minerals"].iter())
        .filter(|(k, _)| k == "megastructures_energy_upkeep_mult")
        .map(|(_, v)| v)
        .sum();
    assert!((now.upkeep["energy"] - base * (1.0 + mult)).abs() < 1e-9);
    assert!(worth.makes["alloys"] > 0.0 && worth.net_value > now.net_value);
    // a nomad never gets to choose
    s.empire.nomadic = true;
    assert_eq!(stage4(&s, false).process, stage4(&s, true).process);
}
