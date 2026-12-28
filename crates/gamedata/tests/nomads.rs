//! What the game files say about nomads, read from the real install (skipped without one).
//! Values are the game's own (4.6.2).

use std::path::PathBuf;

use stellaris_gamedata::GameData;

fn game_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("STELLARIS_GAME_PATH") {
        return Some(PathBuf::from(p));
    }
    let cfg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stellaris-overseer.toml");
    stellaris_core::Config::resolve(Some(&cfg))
        .ok()
        .and_then(|r| r.game_path)
        .or_else(stellaris_core::paths::detect_game_path)
}

#[test]
fn nomads_build_on_waylines_and_collect_by_module() {
    let Some(game) = game_path().filter(|p| p.join("common/technology").is_dir()) else {
        return;
    };
    let g = GameData::load(&game).expect("game data loads");
    let m = |k: &str| &g.defs.megastructures[k];
    for k in [
        "orbital_arc_furnace_1",
        "dyson_swarm_1",
        "hyper_relay",
        "quantum_catapult_0",
    ] {
        assert!(!m(k).settled_only, "{k}: nomads can build it");
        assert!(m(k).needs_wayline, "{k}: on a wayline");
    }
    for k in [
        "ring_world_1",
        "dyson_sphere_0",
        "mega_shipyard_0",
        "think_tank_0",
    ] {
        assert!(m(k).settled_only, "{k}: only inside borders");
    }
    let mining = &g.world.station_collects["waystation_mining_module"];
    assert_eq!(
        mining.keys().map(String::as_str).collect::<Vec<_>>(),
        ["alloys", "consumer_goods", "food", "minerals"]
    );
    assert!(g.world.station_collects["waystation_energy_module"].contains_key("energy"));
    assert!(!g.world.station_collects.contains_key("shipyard"));
}
