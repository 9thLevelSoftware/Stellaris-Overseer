//! What the game's monthly figures count and the ones a save keeps leave out.
//!
//! Monthly market trades are in no budget line, so an empire that buys its consumer goods looks as
//! if it were running out of them. And a nomad's arkships lack what the game's own tooltip counts.

use std::collections::BTreeMap;

use stellaris_gamedata::GameData;
use stellaris_save::model::Snapshot;

/// The budget line they get, on both sides: the game's own word for them.
pub const LINE: &str = "monthly_trades";

/// What the market adds to a price when you buy, or takes off when you sell: the game's fee and
/// everything of yours that lowers it.
pub fn fee(snap: &Snapshot, game: &GameData) -> f64 {
    const KEY: &str = "country_trade_fee";
    let d = |k: &str, or: f64| game.world.defines.get(k).copied().unwrap_or(or);
    let held = |kind: &str, k: &String| -> f64 {
        (game.modifiers.held.get(&format!("{kind}:{k}")).into_iter())
            .flat_map(|h| h.fields.iter())
            .filter(|(f, _)| f == KEY)
            .map(|(_, v)| v)
            .sum()
    };
    let stations: f64 = (snap.starbases.iter())
        .map(|s| {
            (s.modules
                .iter()
                .map(|m| held("starbase_module", m))
                .sum::<f64>())
                + (s.buildings
                    .iter()
                    .map(|b| held("starbase_building", b))
                    .sum::<f64>())
        })
        .sum();
    let planets: f64 = (snap.planets.iter())
        .flat_map(|p| p.buildings.iter())
        .map(|b| held("building", b))
        .sum();
    (d("MARKET_TRADE_FEE_BASE", 0.3)
        + crate::mods::empire_modifiers(snap, game).get(KEY)
        + stations
        + planets)
        .max(d("MARKET_TRADE_FEE_MIN", 0.05))
}

/// Fills them in, once, before anything reads the figures.
pub fn complete(snap: &mut Snapshot, game: &GameData) {
    count_monthly_trades(snap, game);
    if snap.empire.nomadic {
        complete_arkships(snap, game);
    }
}

/// An arkship pays trade for every resource it uses more of than it makes, at the game's rate for
/// each (the budget has the sum of them all, `planet_resource_deficit`), and the capital's figures
/// include the empire's base income (`country_base`).
fn complete_arkships(snap: &mut Snapshot, game: &GameData) {
    let base = (snap.economy.income_by_category.iter())
        .find(|(k, _)| k == "country_base")
        .map(|(_, m)| m.clone())
        .unwrap_or_default();
    let capital = snap.empire.capital;
    for p in &mut snap.planets {
        let Some(net) = &mut p.profits else {
            continue;
        };
        let costs: f64 = (net.iter())
            .filter(|(_, v)| **v < 0.0)
            .filter_map(|(k, v)| Some(-v * game.world.deficit_trade.get(k)?))
            .sum();
        if costs > 0.0 {
            *net.entry("trade".into()).or_insert(0.0) -= costs;
            if let Some(u) = &mut p.upkeep {
                *u.entry("trade".into()).or_insert(0.0) += costs;
            }
        }
        if capital == Some(p.colony_id) {
            for (k, v) in &base {
                *net.entry(k.clone()).or_insert(0.0) += v;
                if let Some(m) = &mut p.produces {
                    *m.entry(k.clone()).or_insert(0.0) += v;
                }
            }
        }
    }
}

/// Counts them into the empire's income, expenses and monthly balance, at today's prices. A trade
/// whose price limit isn't met is not made.
fn count_monthly_trades(snap: &mut Snapshot, game: &GameData) {
    let trades = match &snap.market {
        Some(m) if snap.economy.budget_found && !m.monthly.is_empty() => m.monthly.clone(),
        _ => return,
    };
    let prices = crate::world::market_prices(snap, game);
    let fee = fee(snap, game);
    let (mut gets, mut gives) = (BTreeMap::new(), BTreeMap::new());
    let add = |m: &mut BTreeMap<String, f64>, k: &str, v: f64| {
        *m.entry(k.to_string()).or_insert(0.0) += v;
    };
    for t in &trades {
        let Some(price) = prices.get(&t.resource) else {
            continue;
        };
        let each = price * if t.buys { 1.0 + fee } else { 1.0 - fee };
        if (t.limit).is_some_and(|l| if t.buys { each > l } else { each < l }) {
            continue;
        }
        let (goods, trade) = if t.buys {
            (&mut gets, &mut gives)
        } else {
            (&mut gives, &mut gets)
        };
        add(goods, &t.resource, t.amount);
        add(trade, "trade", t.amount * each);
    }
    let e = &mut snap.economy;
    for (m, lines, total, sign) in [
        (gets, &mut e.income_by_category, &mut e.income, 1.0),
        (gives, &mut e.expenses_by_category, &mut e.expenses, -1.0),
    ] {
        if m.is_empty() {
            continue;
        }
        for (k, v) in &m {
            *total.entry(k.clone()).or_insert(0.0) += v;
            *e.net.entry(k.clone()).or_insert(0.0) += sign * v;
        }
        lines.push((LINE.to_string(), m));
    }
}
