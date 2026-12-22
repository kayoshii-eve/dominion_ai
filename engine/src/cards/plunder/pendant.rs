use crate::card::prelude::*;

pub(crate) struct Pendant;

/// Worth more the later it is played, so "play all" leaves it (`docs/rules/cards/plunder.md`,
/// 財宝を出す).
impl Behavior for Pendant {
    const ID: CardId = id::PENDANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// A coin for each differently named Treasure the player has in play at this moment.
fn play(h: Hook<'_, Pendant>, me: Me) {
    let s = h.state();
    let n = s.kinds_passing(Loc::InPlay(me.owner()), &|k| s.types_of(k).has(Types::TREASURE));
    h.plan().add_coins(n);
}

frames!(Pendant => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Pendant", "Astrolabe", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.until(P0, Phase::Treasure);
        g
    }

    /// PL p.6: one coin per name, itself included, not per card.
    #[test]
    fn gives_a_coin_for_each_differently_named_treasure() {
        let mut g = ready(&[id::PENDANT]);
        g.play(id::PENDANT);
        assert_eq!(g.coins(), 1);

        let mut g = ready(&[id::COPPER, id::COPPER, id::SILVER, id::PENDANT]);
        for c in [id::COPPER, id::COPPER, id::SILVER, id::PENDANT] {
            g.play(c);
        }
        assert_eq!(g.coins(), 4 + 3);
    }

    /// A Duration Treasure still in play from the turn before counts; "play all" leaves
    /// Pendant; in a possessed turn the coins are the turn's.
    #[test]
    fn counts_an_earlier_duration_and_is_not_played_by_play_all() {
        let mut g = ready(&[id::ASTROLABE]);
        g.play(id::ASTROLABE);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::PENDANT, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::PENDANT)), (2, 1));
        g.play(id::PENDANT);
        assert_eq!(g.coins(), 2 + 3);

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::PENDANT], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        g.play(id::PENDANT);
        assert_eq!(g.coins(), 1);
    }
}
