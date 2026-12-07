//! In-run level-up upgrade cards and deterministic shuffle selection.

use crate::rng::GameRng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpgradeCard {
    pub id: u8,
    pub title: &'static str,
    pub desc: &'static str,
}

pub const ALL_UPGRADES: [UpgradeCard; 12] = [
    UpgradeCard {
        id: 0,
        title: "ROZDZIELACZ LUF",
        desc: "+1 Pocisk na salwe",
    },
    UpgradeCard {
        id: 1,
        title: "PLAZMA OVERCHARGE",
        desc: "+25% Obrazen broni",
    },
    UpgradeCard {
        id: 2,
        title: "CEWKI CYKLERA",
        desc: "+20% Szybkostrzelnosci",
    },
    UpgradeCard {
        id: 3,
        title: "PENETRATOR",
        desc: "+1 Przebicie wrogow",
    },
    UpgradeCard {
        id: 4,
        title: "PILA ORBITALNA",
        desc: "+1 Wirujace ostrze",
    },
    UpgradeCard {
        id: 5,
        title: "LUK TESLI",
        desc: "Blyskawice lancuchowe",
    },
    UpgradeCard {
        id: 6,
        title: "IMPULS EMP",
        desc: "Radialna fala uderzeniowa",
    },
    UpgradeCard {
        id: 7,
        title: "CHLODZENIE DASH",
        desc: "-25% Cooldownu uniku",
    },
    UpgradeCard {
        id: 8,
        title: "NANONAPRAWA",
        desc: "+40% HP i +25 Max HP",
    },
    UpgradeCard {
        id: 9,
        title: "MAGNES RDZENIA",
        desc: "+45% Zasieg zbierania",
    },
    UpgradeCard {
        id: 10,
        title: "TURBO KRYTYK",
        desc: "+15% Szansy na CRIT 2x",
    },
    UpgradeCard {
        id: 11,
        title: "AUTONAPRAWA",
        desc: "+3 HP/s regeneracji",
    },
];

/// Minimum in-run rank required in both prerequisite upgrades to unlock an Evolution card.
pub const EVOLUTION_REQ_LVL: u8 = 2;

/// Overclocked / Evolved max-synergy cards (`id` 12..=14).
pub const EVOLUTION_UPGRADES: [UpgradeCard; 3] = [
    UpgradeCard {
        id: 12,
        title: "HIPER-PLAZMA OVERCLOCK",
        desc: "EWOLUCJA: Super-plazma +35% DMG, +1 Przebicie",
    },
    UpgradeCard {
        id: 13,
        title: "BURZA ORBITALNA",
        desc: "EWOLUCJA: +2 Ostrza, +50% DMG i luk blyskawic",
    },
    UpgradeCard {
        id: 14,
        title: "SINGULARNOSC EMP",
        desc: "EWOLUCJA: Krytyczna Supernova +45% zasiegu",
    },
];

/// Returns all currently unlocked (and not yet acquired) Evolution cards for the player's build.
pub fn available_evolutions(
    upgrade_lvls: &[u8; 12],
    evolutions_mask: u8,
) -> ([Option<UpgradeCard>; 3], usize) {
    let mut out = [None; 3];
    let mut len = 0_usize;

    // 0: ROZDZIELACZ LUF (0) + PLAZMA OVERCHARGE (1) -> HIPER-PLAZMA OVERCLOCK
    if (evolutions_mask & (1 << 0)) == 0
        && upgrade_lvls[0] >= EVOLUTION_REQ_LVL
        && upgrade_lvls[1] >= EVOLUTION_REQ_LVL
    {
        out[len] = Some(EVOLUTION_UPGRADES[0]);
        len += 1;
    }
    // 1: PILA ORBITALNA (4) + LUK TESLI (5) -> BURZA ORBITALNA
    if (evolutions_mask & (1 << 1)) == 0
        && upgrade_lvls[4] >= EVOLUTION_REQ_LVL
        && upgrade_lvls[5] >= EVOLUTION_REQ_LVL
    {
        out[len] = Some(EVOLUTION_UPGRADES[1]);
        len += 1;
    }
    // 2: IMPULS EMP (6) + TURBO KRYTYK (10) -> SINGULARNOSC EMP
    if (evolutions_mask & (1 << 2)) == 0
        && upgrade_lvls[6] >= EVOLUTION_REQ_LVL
        && upgrade_lvls[10] >= EVOLUTION_REQ_LVL
    {
        out[len] = Some(EVOLUTION_UPGRADES[2]);
        len += 1;
    }
    (out, len)
}

/// Draws 3 distinct upgrade cards using Fisher-Yates shuffle.
pub fn roll_three_upgrades(rng: &mut GameRng) -> [UpgradeCard; 3] {
    let mut pool = ALL_UPGRADES;
    for i in (1..pool.len()).rev() {
        let j = rng.range_usize(0, i + 1);
        pool.swap(i, j);
    }
    [pool[0], pool[1], pool[2]]
}

/// Draws 3 distinct upgrade cards, guaranteeing an unlocked Evolution card in slot 0 when available.
pub fn roll_three_upgrades_for_player(
    upgrade_lvls: &[u8; 12],
    evolutions_mask: u8,
    rng: &mut GameRng,
) -> [UpgradeCard; 3] {
    let mut base = roll_three_upgrades(rng);
    let (evos, evo_len) = available_evolutions(upgrade_lvls, evolutions_mask);
    if evo_len > 0 {
        let pick_idx = rng.range_usize(0, evo_len);
        if let Some(evo_card) = evos[pick_idx] {
            base[0] = evo_card;
        }
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_three_upgrades_always_returns_three_distinct_cards() {
        let mut rng = GameRng::seeded(999);
        for _ in 0..50 {
            let cards = roll_three_upgrades(&mut rng);
            assert_ne!(cards[0].id, cards[1].id);
            assert_ne!(cards[1].id, cards[2].id);
            assert_ne!(cards[0].id, cards[2].id);
        }
    }
}
