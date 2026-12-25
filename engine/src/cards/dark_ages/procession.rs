//! An Action card of the hand that is no Duration may be played twice. Then it is trashed, and an
//! Action costing exactly one coin more is gained, if there is one. The gain comes also when the
//! card has left play before the trash (DA p.8-9).

use crate::card::prelude::*;

pub(crate) struct Procession;

impl Behavior for Procession {
    const ID: CardId = id::PROCESSION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Procession {}

fn play(h: Hook<'_, Procession>, me: Me) {
    h.plan().ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Procession> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.map(|card| s.types_of(card)).is_none_or(|t| t.has(Types::ACTION) && !t.has(Types::DURATION))
    }

    fn resume(self, h: Hook<'_, Procession>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2).after(PlayedTwice { owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayedTwice {
    owner: Player,
}

impl After<Procession> for PlayedTwice {
    fn resume(self, h: Hook<'_, Procession>, o: Outcome) {
        let Some(play) = o.play else { return };
        let mut p = h.plan();
        p.trash_played(play);
        p.ask(GainOneMore { owner: self.owner, card: play.card() });
    }
}

/// Costs are read at the gain, after what the trash set off (DA p.8-9): the played card's too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainOneMore {
    owner: Player,
    card: Slot,
}

impl Decide<Procession> for GainOneMore {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION) && s.cost_of(card) == s.cost_of(self.card).plus(1)
    }

    fn resume(self, h: Hook<'_, Procession>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Procession => enum Frame {
    ask Choose(Choose),
    after PlayedTwice(PlayedTwice),
    ask GainOneMore(GainOneMore),
});
holds!(Choose { me });
holds!(PlayedTwice { owner });
holds!(GainOneMore { owner } cards { card });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 10] = [
        "Procession",
        "Village",
        "Mining Village",
        "Smithy",
        "Laboratory",
        "Royal Carriage",
        "Caravan",
        "Supplies",
        "Bridge",
        "Possession",
    ];
    const GAIN: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::PROCESSION), 2));

    fn ready(piles: &[&str], landscapes: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::traits(piles, landscapes, &[]);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// The new cards of the trash since `before`.
    fn trashed(g: &Game, before: &Game, c: CardId) -> u8 {
        g.count(Loc::Trash, c) - before.count(Loc::Trash, c)
    }

    /// DA p.8: an Action that is no Duration, twice; then it is trashed, and an Action costing
    /// exactly one more must be gained.
    #[test]
    fn plays_twice_trashes_and_gains_one_that_costs_one_more() {
        let hand = [id::PROCESSION, id::VILLAGE, id::CARAVAN, id::SILVER];
        let mut g = ready(&PILES, &[], &hand, &[id::COPPER; 2]);
        let start = g;
        g.play(id::PROCESSION);
        assert_eq!(offered(&g.legal()), [None, Some("Village")]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.played(id::VILLAGE), trashed(&g, &start, id::VILLAGE)), (4, 2, 1));
        assert_eq!(g.asks(), GAIN);
        let four = [Some("Procession"), Some("Mining Village"), Some("Smithy"), Some("Caravan"), Some("Bridge")];
        let mut names = offered(&g.legal());
        names.sort_unstable();
        let mut four = four.to_vec();
        four.sort_unstable();
        assert_eq!(names, four);
        g.step(card(id::CARAVAN));
        assert_eq!(g.top_of_discard(P0), Some(id::CARAVAN));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::PROCESSION), 0);
    }

    /// Choosing no card plays, trashes and gains nothing.
    #[test]
    fn may_play_nothing() {
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::VILLAGE], &[]);
        let start = g;
        g.play(id::PROCESSION);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P0))), (start.size(Loc::Trash), 0));
        assert_eq!((g.played(id::VILLAGE), g.past_actions()), (0, true));
    }

    /// DA p.8-9: a card that has left play is played the second time all the same, its trash fails,
    /// and the gain comes: a Mining Village trashed in its first play, a Horse back on its pile.
    #[test]
    fn a_card_that_left_play_is_played_again_not_trashed_and_the_gain_comes() {
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::MINING_VILLAGE], &[id::COPPER; 2]);
        let start = g;
        g.play(id::PROCESSION);
        g.step(card(id::MINING_VILLAGE));
        g.step(Choice::Mode(1));
        assert_eq!((g.played(id::MINING_VILLAGE), g.coins(), g.actions()), (2, 2, 4), "{:?}", g.asks());
        assert_eq!((g.asks(), trashed(&g, &start, id::MINING_VILLAGE)), (GAIN, 1));
        assert_eq!(offered(&g.legal()), [Some("Laboratory"), Some("Royal Carriage")]);

        let mut g = ready(&PILES, &[], &[id::PROCESSION], &[id::COPPER; 4]);
        g.to_hand(P0, id::HORSE);
        let start = g;
        g.play(id::PROCESSION);
        g.step(card(id::HORSE));
        assert_eq!((g.played(id::HORSE), g.size(Loc::Hand(P0)), g.actions()), (2, 4, 2));
        assert_eq!((g.asks(), trashed(&g, &start, id::HORSE)), (GAIN, 0));
        assert_eq!(g.count(Loc::Supply, id::HORSE), start.count(Loc::Supply, id::HORSE) + 1);
    }

    /// Costs are read at the gain: two Bridges take two coins off, so the Bridge costs two and an
    /// Action printed at five costs the three that is one more.
    #[test]
    fn reads_the_costs_at_the_gain() {
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::BRIDGE], &[]);
        g.play(id::PROCESSION);
        g.step(card(id::BRIDGE));
        assert_eq!((g.asks(), offered(&g.legal())), (GAIN, vec![Some("Laboratory"), Some("Royal Carriage")]));
    }

    /// Exactly one coin more with the Potion kept: a University (2 and a Potion) brings a Familiar
    /// (3 and a Potion) and no card of three coins. Without such a card nothing is gained.
    #[test]
    fn keeps_the_potion_of_a_cost_and_gains_nothing_without_a_match() {
        let piles = ["Procession", "University", "Familiar", "Village"];
        let mut g = ready(&piles, &[], &[id::PROCESSION, id::UNIVERSITY], &[]);
        g.play(id::PROCESSION);
        g.step(card(id::UNIVERSITY));
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        // The one card there is, so the engine takes it.
        assert_eq!(g.top_of_discard(P0), Some(id::FAMILIAR));
        let mut g = ready(&["Procession", "Smithy", "Village"], &[], &[id::PROCESSION, id::SMITHY], &[]);
        g.play(id::PROCESSION);
        g.step(card(id::SMITHY));
        assert_eq!((g.played(id::SMITHY), g.size(Loc::Discard(P0))), (2, 0));
    }

    /// The Adventures rulebook's order (`docs/rules/cards/dark_ages.md`): a Royal Carriage may be
    /// called after each of the two plays, and the trash comes after both.
    #[test]
    fn royal_carriage_comes_between_the_plays_and_the_trash() {
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::VILLAGE], &[id::COPPER; 6]);
        for _ in 0..2 {
            g.to_mat(P0, id::ROYAL_CARRIAGE);
        }
        let start = g;
        g.play(id::PROCESSION);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.played(id::VILLAGE), trashed(&g, &start, id::VILLAGE)), (2, 0));
        g.step(Choice::Stop);
        assert_eq!((g.played(id::VILLAGE), trashed(&g, &start, id::VILLAGE)), (3, 0), "{:?}", g.asks());
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.played(id::VILLAGE), trashed(&g, &start, id::VILLAGE)), (4, 1));
        assert_eq!(g.asks(), GAIN);
        g.step(card(id::SMITHY));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::ROYAL_CARRIAGE), 0, "nothing in play keeps the Carriages");
    }

    /// DA p.8-9: a Procession on a Procession plays two cards twice each, trashes and gains for
    /// each, and then trashes the inner Procession for an Action of five.
    #[test]
    fn a_procession_on_a_procession_trashes_the_inner_one_last() {
        let hand = [id::PROCESSION, id::PROCESSION, id::VILLAGE, id::SMITHY];
        let mut g = ready(&PILES, &[], &hand, &[id::COPPER; 8]);
        let start = g;
        for c in [id::PROCESSION, id::PROCESSION, id::VILLAGE, id::SMITHY] {
            g.step(card(c));
        }
        // The Village's gain, then the second pick, the Smithy's gain, then the inner Procession's.
        assert_eq!((g.asks(), g.played(id::SMITHY)), (Some((P0, Asker::Card(id::PROCESSION), 0)), 0));
        g.step(card(id::SMITHY));
        assert_eq!((g.asks(), trashed(&g, &start, id::PROCESSION)), (GAIN, 0));
        g.step(card(id::LABORATORY));
        assert_eq!((g.asks(), trashed(&g, &start, id::PROCESSION)), (GAIN, 1));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!([id::VILLAGE, id::SMITHY].map(|c| trashed(&g, &start, c)), [1, 1]);
        assert_eq!((g.count(Loc::InPlay(P0), id::PROCESSION), g.size(Loc::Discard(P0))), (1, 3));
        let (stack, _, pinned) = g.bounds(&PILES);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned, "{:?}", g.max);
    }

    /// The trash's window comes before the gain (Tomb's token), and a Reckless pile takes back only
    /// what is discarded from play: its card, followed twice in each play, goes to the trash.
    #[test]
    fn the_trash_window_comes_first_and_reckless_does_not_save_the_card() {
        let mut g = Game::traits(&PILES, &["Tomb"], &[("Reckless", "Village")]);
        g.arrange(P0, &[id::PROCESSION, id::VILLAGE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        let start = g;
        g.play(id::PROCESSION);
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.size(Loc::Hand(P0)), g.actions()), (GAIN, 4, 8));
        assert_eq!((g.vp()[0] - start.vp()[0], trashed(&g, &start, id::VILLAGE)), (1, 1));
        g.step(card(id::SMITHY));
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::VILLAGE), start.count(Loc::Supply, id::VILLAGE));
    }

    /// In a possessed turn the possessor picks, gains the card, and the trashed one comes back at
    /// the turn's end.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_and_the_trashed_card_returns() {
        let mut g = ready(&PILES, &[], &[id::POSSESSION], &[]);
        g.arrange(P1, &[id::PROCESSION, id::VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.play(id::POSSESSION);
        g.until(P1, Phase::Action);
        g.play(id::PROCESSION);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::VILLAGE), 1);
        g.step(card(id::SMITHY));
        assert_eq!((g.top_of_discard(P0), g.count(Loc::Discard(P1), id::SMITHY)), (Some(id::SMITHY), 0));
        g.next_turn();
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::VILLAGE), 0);
        assert_eq!(g.s.owned_of(P1, g.slot(id::VILLAGE)), 1);
    }

    /// A Way takes the place of either play, not of the trash: a Smithy that plays the card of the
    /// Mouse in both plays is trashed and brings a card of five.
    #[test]
    fn a_way_replaces_the_plays_and_not_the_trash() {
        let mut g = Game::mouse(&["Procession", "Smithy", "Laboratory"], "Village", Rules::default(), 17);
        g.arrange(P0, &[id::PROCESSION, id::SMITHY], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        let start = g;
        g.play(id::PROCESSION);
        g.step(Choice::Stop);
        g.step(card(id::SMITHY));
        for _ in 0..2 {
            assert_eq!(trashed(&g, &start, id::SMITHY), 0);
            g.step(card(id::WAY_OF_THE_MOUSE));
        }
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (4, 2), "two Villages");
        assert_eq!((trashed(&g, &start, id::SMITHY), g.count(Loc::Discard(P0), id::LABORATORY)), (1, 1));
    }

    /// Played by a Band of Misfits from the Supply it does the same, and stays in the Supply.
    #[test]
    fn works_from_the_supply() {
        let piles = ["Procession", "Village", "Smithy", "Band of Misfits"];
        let mut g = ready(&piles, &[], &[id::BAND_OF_MISFITS, id::VILLAGE], &[id::COPPER; 2]);
        let start = g;
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::PROCESSION));
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.played(id::VILLAGE), trashed(&g, &start, id::VILLAGE)), (GAIN, 2, 1));
        assert_eq!(g.count(Loc::Supply, id::PROCESSION), start.count(Loc::Supply, id::PROCESSION));
    }
}
