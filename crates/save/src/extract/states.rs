//! What the player's empire is going through: its situations, the ideology it adopted and
//! how far it is on a crisis path. Each adds modifiers that aren't listed in the country's
//! `timed_modifier`.

use stellaris_core::clausewitz::{Block, Node};
use stellaris_core::Result;

use super::planets::block_of;
use crate::gamestate::Gamestate;
use crate::model::{Ideology, Situation};

#[derive(Debug, Default)]
pub struct States {
    pub situations: Vec<Situation>,
    pub ideology: Option<Ideology>,
    pub crisis_levels: Vec<String>,
}

pub fn states(gs: &Gamestate, country: &Block, player: u64) -> Result<States> {
    let mut out = States {
        crisis_levels: crisis_levels(country),
        ..Default::default()
    };
    if let Some(db) = gs.optional_database(&["situations", "situations"])? {
        for k in db.keys() {
            let Some(b) = block_of(db.get(k)?) else {
                continue;
            };
            if b.u64("country") != Some(player) {
                continue;
            }
            let Some(kind) = b.string("type") else {
                continue;
            };
            out.situations.push(Situation {
                kind,
                stage: b.u64("stage").unwrap_or(0) as usize,
                approach: b.string("approach").filter(|a| !a.is_empty()),
                progress: b.f64("progress").unwrap_or(0.0),
                size: (b.block("stage_durations"))
                    .and_then(|d| d.items.last()?.as_block()?.f64("end")),
            });
        }
    }
    if let Some(db) = gs.optional_database(&["ideologies", "ideologies"])? {
        for k in db.keys() {
            let Some(b) = block_of(db.get(k)?) else {
                continue;
            };
            let adopted = b
                .block("adopting_countries")
                .is_some_and(|c| c.items_u64().contains(&player));
            if !adopted {
                continue;
            }
            let tenets = gs.optional_database(&["tenets"])?;
            let mut held = Vec::new();
            for id in b
                .get_all("tenet_info")
                .filter_map(Node::as_block)
                .flat_map(|t| t.item_blocks().chain(t.has("tenet").then_some(t)))
                .filter_map(|t| t.u64("tenet"))
            {
                let Some(t) = tenets.as_ref().and_then(|db| block_of(db.get(id).ok()?)) else {
                    continue;
                };
                if let Some(kind) = t.string("type") {
                    held.push((kind, t.i64("tier").unwrap_or(1)));
                }
            }
            out.ideology = Some(Ideology {
                kind: b.string("type").unwrap_or_default(),
                tenets: held,
            });
        }
    }
    Ok(out)
}

/// `crisis_progression.level`, written once for each level reached.
pub fn crisis_levels(country: &Block) -> Vec<String> {
    country
        .block("crisis_progression")
        .map(|c| {
            c.get_all("level")
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAVE: &str = r#"
        situations={ situations={
            24={ country=1 type="situation_nomad_economy" progress=141000 stage=3
                approach="situation_nomad_economy_full_spending" }
            25={ country=2 type="situation_nomad_economy" stage=1 }
            26=none
        } }
        ideologies={ ideologies={
            0={ type="materialist" custodian=1 tenet_info={ { tenet=0 cooldown="2226.11.23" } { tenet=5 } }
                adopting_countries={ 1 } }
            1={ type="egalitarian" tenet_info={ { tenet=4 } } adopting_countries={ 0 4 } }
        } }
        tenets={ 0={ type="tenet_open_sourcing" tier=1 } 2=none 4={ type="tenet_laterality" tier=3 }
            5={ type="tenet_rationality" tier=3 } }
        country={ 1={ crisis_progression={ path="force_of_will_path" level="crisis_force_of_will_level_1"
            level="crisis_force_of_will_level_2" objective={ objective="x" progress=1 } } } }
    "#;

    fn read(player: u64) -> States {
        let gs = Gamestate::new(SAVE.as_bytes().to_vec()).unwrap();
        let c = gs
            .parse_path(&["country", "1"])
            .unwrap()
            .and_then(block_of_node)
            .unwrap();
        states(&gs, &c, player).unwrap()
    }

    fn block_of_node(n: Node) -> Option<Block> {
        match n {
            Node::Block(b) => Some(b),
            _ => None,
        }
    }

    #[test]
    fn reads_only_the_players_own() {
        let s = read(1);
        assert_eq!(s.situations.len(), 1);
        assert_eq!(s.situations[0].stage, 3);
        assert_eq!(
            s.situations[0].approach.as_deref(),
            Some("situation_nomad_economy_full_spending")
        );
        let i = s.ideology.unwrap();
        assert_eq!(i.kind, "materialist");
        assert_eq!(
            i.tenets,
            [
                ("tenet_open_sourcing".to_string(), 1),
                ("tenet_rationality".to_string(), 3)
            ]
        );
        assert_eq!(s.crisis_levels.len(), 2);
        // country 4 adopted the other one; country 9 none
        assert_eq!(read(4).ideology.unwrap().kind, "egalitarian");
        assert!(read(9).ideology.is_none());
    }
}
