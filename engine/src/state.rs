//! The whole game as one `Copy` value, and the reads card code may make of it.

use crate::answers::Answers;
use crate::card::{Me, This, TraitRule};
use crate::cards::Impl;
use crate::decision::{Choice, GameResult};
use crate::frame::Frame;
use crate::ids::{id, info, Artifact, CardId, Cost, Held, Player, Slot, StateCard, Types};
use crate::turn::{ExtraTurns, Flag, Phase, Source, Turn, When, Window};
#[cfg(test)]
use crate::zones::PlayRef;
use crate::zones::{Group, Loc, Zones, IN_PLAY_CAP};

/// Most card kinds one game can hold in its zones. Setup refuses a kingdom that needs more
/// (`SetupError::TooManyKinds`). Landscapes, Boons, Hexes and States do not count. 63, not 64:
/// a deck `Cell` keeps the kind in 6 bits, and the value of slot 63 seen by both players is its
/// unknown marker (`zones::Cell`).
pub(crate) const MAX_KINDS: usize = 63;
/// Deepest stack of paused computations. `Steps::flush` checks it at run time, and setup refuses
/// a kingdom whose `Kingdom::stack_bound` passes it. 800 holds the largest kingdom a search
/// found, 776 frames (docs/design/kernel-extensions.md); no kingdom comes near it in play;
/// the test `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` (`setup.rs`) fails when a
/// card unit's row puts a legal kingdom over it.
pub(crate) const STACK_CAP: usize = 800;
/// Distinct pending effects alive at once. Identical ones merge into one entry with a count,
/// so the bound is the number of distinct (player, timing, frame) values. The setup bound
/// (`Kingdom::pending_bound`) is the kernel unit's work.
pub(crate) const PENDING_CAP: usize = 24;

/// Most plays whose set-aside groups wait at once, both players' together
/// (`Kingdom::groups_bound`): the most any kingdom needs, so setup refuses none for it.
pub(crate) const GROUPS_CAP: usize = 120;

/// Most `Share`s of the pending effects at once, both players' together
/// (`Kingdom::shares_bound`): the most any kingdom needs, so setup refuses none for it.
pub(crate) const SHARES_CAP: usize = 300;

pub(crate) type Stack = Inline<Frame, STACK_CAP>;

/// One game. `Copy`, so `let b = a;` is the whole-state clone and it is a `memcpy`. A caller that
/// copies many states into the same place (a search) writes `b.clone_from(&a)`: the same value,
/// without the frames of the stack, the waiting cards and the group effects that neither state
/// uses, more than half of the bytes.
///
/// No field owns heap memory, enforced by the derive: a `Vec` or `Box` field is not `Copy`.
/// No field holds a random generator or a deck order: every random outcome is pulled from the
/// `Chance` passed to `step`, so a clone or a determinized state carries no hidden future.
///
/// The fields are hidden from `cards/` (B6); card code reads through the methods below.
#[derive(Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub(in crate::kernel) kinds: KindTable,
    /// Every card in the game and where it is. The only owner of card locations.
    pub(in crate::kernel) zones: Zones,
    pub(in crate::kernel) turn: Turn,
    pub(in crate::kernel) extra: ExtraTurns,
    /// Effects that run later. Each holds the paused computation to resume and the in-play
    /// cards that stay in play while it waits.
    pub(in crate::kernel) pending: Pending,
    /// The paused position (ADR 0004). A frame can hold a card some player does not know, such as
    /// the card Library drew. Each frame type declares what it holds (`frame::Holds`), and the
    /// observation hides what the declaration says (design document, "フレームが持つ札").
    pub(in crate::kernel) stack: Stack,
    /// The modes chosen in the effects on `stack`.
    pub(in crate::kernel) answers: Answers,
    pub(in crate::kernel) landscapes: Landscapes,
    pub(in crate::kernel) fate: FateDecks,
    pub(in crate::kernel) tokens: [Tokens; Player::COUNT],
    pub(in crate::kernel) rules: Rules,
    pub(in crate::kernel) result: Option<GameResult>,
}

impl Clone for State {
    fn clone(&self) -> State {
        *self
    }

    fn clone_from(&mut self, from: &State) {
        let State { kinds, zones, turn, extra, pending, stack, answers, landscapes, fate, tokens, rules, result } =
            from;
        self.kinds = *kinds;
        self.zones.copy_live(zones);
        self.turn = *turn;
        self.extra = *extra;
        self.pending.copy_live(pending);
        self.stack.copy_live(stack);
        self.answers = *answers;
        self.landscapes = *landscapes;
        self.fate = *fate;
        self.tokens = *tokens;
        self.rules = *rules;
        self.result = *result;
    }
}

/// Options that are part of a game's identity: a log stores them and replay uses them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    /// The engine takes a decision that has exactly one legal choice and does not return it,
    /// with one exception: the first decision of a turn that follows a turn which returned no
    /// decision is returned even when it has one legal choice, so `step` returns within two
    /// turns. That happens at most once per turn (rule A1 in `docs/rules/turn-structure.md`).
    /// On by default. A decision with no legal choice is never returned either way.
    pub auto_single: bool,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { auto_single: true }
    }
}

/// Reads for card code. Each answers from the true state; what a player may know is the
/// business of `observe`, and a card asks only on behalf of the player whose effect it runs.
impl State {
    /// The play the next copy of the pending effect `i` hangs on (`Fired::me`).
    pub(in crate::kernel) fn hanging_on(&self, i: usize) -> Option<Me> {
        let (host, by) = self.pending.host_of(i)?;
        let host = self.zones.handle(host);
        let r = self.zones.find(host)?;
        Some(Me::new(r.owner(), host, This::InPlay, r.card()).repeated_by(Some(self.zones.handle(by))))
    }

    pub(crate) fn id(&self, s: Slot) -> CardId {
        self.kinds.ids[s.index()]
    }

    /// The printed kind's behavior. An Estate under Inheritance keeps its own: its play plays
    /// the set-aside card (`Estate`), and it gains none of that card's abilities.
    pub(crate) fn behavior(&self, s: Slot) -> Impl {
        self.kinds.impls[s.index()]
    }

    /// The slot of a kind in this game, if it is in the game.
    pub(crate) fn slot_of(&self, c: CardId) -> Option<Slot> {
        let i = self.kinds.ids[..self.kinds.len as usize].iter().position(|&k| k == c)?;
        Slot::new(i)
    }

    /// Types right now of a card of kind `s`, wherever it is and whoever owns it: the printed
    /// types, and during the turn of a player who bought Inheritance an Estate is also an Action
    /// and a Command card (a possessed turn is the possessed player's). The one place that
    /// answers for a card. A question about a Supply pile rather than its cards, or one asked at
    /// the end of the game, which is nobody's turn, reads the printed types (`info`): the Estate
    /// pile is never an Action pile (`docs/rules/cards/adventures.md`, Inheritance).
    pub(crate) fn types_of(&self, s: Slot) -> Types {
        let printed = info(self.id(s)).types;
        if self.id(s) == id::ESTATE && self.estates_are_actions() {
            printed.with(Types::ACTION.with(Types::COMMAND))
        } else {
            printed
        }
    }

    /// Whether the turn in progress is that of a player who bought Inheritance.
    fn estates_are_actions(&self) -> bool {
        self.result.is_none() && self.tokens[self.turn.player.index()].inherited != Heir::NotBought
    }

    /// Cost right now: printed cost, then a Trait on its pile (Cheap) and the turn's reductions
    /// (Highway), never below 0.
    pub(crate) fn cost_of(&self, s: Slot) -> Cost {
        let printed = info(self.id(s)).cost.unwrap_or_default();
        let traits = self.traits_of(s).map(|t| t.cheaper).fold(0u8, u8::saturating_add);
        let cheaper = traits.saturating_add(self.turn.cheaper);
        Cost { coins: printed.coins.saturating_sub(cheaper), ..printed }
    }

    /// Test setup: the `i`-th Trait goes onto pile `to`, past setup's checks.
    #[cfg(test)]
    pub(crate) fn move_trait(&mut self, i: usize, to: Slot) {
        self.landscapes.traits.items[i].0 = to;
    }

    /// The rules of the Traits on the pile of `s`, for a card of kind `s` wherever it is and whoever has
    /// it, also when the pile is empty (DomPlunder p.4).
    pub(crate) fn traits_of(&self, s: Slot) -> impl Iterator<Item = TraitRule> + '_ {
        let on = self.landscapes.traits.as_slice().iter().filter(move |&&(pile, _)| pile == self.pile_of(s));
        on.filter_map(|&(_, i)| Impl::of(self.landscape_id(i)).and_then(Impl::trait_rule))
    }

    /// Whether some kind present in `at` passes `f` (Bureaucrat: a Victory card in hand).
    pub(crate) fn any(&self, at: Loc, f: &dyn Fn(Slot) -> bool) -> bool {
        let mut found = false;
        self.zones.kinds_in(at, Slot::FIRST, &mut |k| found |= f(k));
        found
    }

    /// The number of kinds present in `at` that pass `f` (Pendant: differently named Treasures
    /// in play).
    pub(crate) fn kinds_passing(&self, at: Loc, f: &dyn Fn(Slot) -> bool) -> u8 {
        let mut n = 0;
        self.zones.kinds_in(at, Slot::FIRST, &mut |k| n += u8::from(f(k)));
        n
    }

    pub(crate) fn count(&self, at: Loc, card: Slot) -> u8 {
        self.zones.count(at, card)
    }

    /// Cards of `at` that have type `t` now, at most 255 (City Quarter the Actions, Crossroads the
    /// Victory cards and Magnate the Treasures held, Bank the Treasures in play).
    pub(crate) fn count_of(&self, at: Loc, t: Types) -> u8 {
        let of_type = self.kinds.slots().filter(|&k| self.types_of(k).has(t));
        of_type.fold(0, |n: u8, k| n.saturating_add(self.count(at, k)))
    }

    /// The types and the cost, as they are now, of the card the choice names.
    pub(crate) fn named(&self, c: Choice) -> Option<(Types, Cost)> {
        let Choice::Card(card) = c else { return None };
        self.slot_of(card).map(|k| (self.types_of(k), self.cost_of(k)))
    }

    /// Calls `f` once for each kind with a card in `at` (Forager, Poor House).
    pub(crate) fn each_kind(&self, at: Loc, f: &mut dyn FnMut(Slot)) {
        self.zones.kinds_in(at, Slot::FIRST, f);
    }

    /// The group a play of `p`'s card takes for what it sets aside: one that holds no card.
    pub(crate) fn free_group(&self, p: Player) -> Group {
        self.zones.free_group(p)
    }

    pub(crate) fn size(&self, at: Loc) -> u16 {
        self.zones.size(at)
    }

    /// The cards of `at`, one entry a copy, by kind.
    pub(crate) fn cards_in(&self, at: Loc) -> Vec<Slot> {
        let mut cards = Vec::new();
        self.zones.kinds_in(at, Slot::FIRST, &mut |k| cards.extend((0..self.count(at, k)).map(|_| k)));
        cards
    }

    /// The kind of every card of `at`, when they are all of one.
    pub(crate) fn only_kind(&self, at: Loc) -> Option<Slot> {
        let mut first = None;
        self.zones.kinds_in(at, Slot::FIRST, &mut |k| first = first.or(Some(k)));
        first.filter(|&k| u16::from(self.count(at, k)) == self.size(at))
    }

    /// The coins in the costs of the cards `p`'s set pick has marked (Forge).
    pub(crate) fn selected_coins(&self, p: Player) -> u8 {
        let marked = self.zones.selected(p).iter();
        marked.fold(0, |sum: u8, (k, n)| sum.saturating_add(self.cost_of(k).coins.saturating_mul(n)))
    }

    /// How many of the cards `p`'s set pick has marked have type `t` (Witch's Hut).
    pub(crate) fn selected_of(&self, p: Player, t: Types) -> u8 {
        self.zones.selected(p).iter().filter(|&(k, _)| self.types_of(k).has(t)).map(|(_, n)| n).sum()
    }

    /// Different names among the cards in `at`: one kind, one name (Horn of Plenty).
    pub(crate) fn names(&self, at: Loc) -> u8 {
        let mut n = 0;
        self.zones.kinds_in(at, Slot::FIRST, &mut |_| n += 1);
        n
    }

    /// Different names among all of `p`'s cards, those `owned` counts (Fairgrounds).
    pub(crate) fn owned_names(&self, p: Player) -> u16 {
        self.zones.owned(p).iter().count() as u16
    }

    /// The `i`-th card from the top of `p`'s deck when `p` knows it (after a look or a reveal).
    pub(crate) fn known_top(&self, p: Player, i: u8) -> Option<Slot> {
        self.zones.known_top(p, i)
    }

    /// How many of the cards the resolving card looked at on top of `p`'s deck are still there.
    pub(crate) fn looked(&self, p: Player) -> u8 {
        crate::turn::own_look(self, p).map_or(0, |(_, n)| n)
    }

    /// Every card `p` has, wherever it is: hand, deck, discard pile, in play, Tavern mat, set
    /// aside with an owner, Inheritance's card. For end-of-game counts (Gardens).
    pub(crate) fn owned(&self, p: Player) -> u16 {
        self.zones.owned(p).total()
    }

    /// Whether `p`'s hand holds a card that has type `t` right now (Shanty Town).
    pub(crate) fn hand_has(&self, p: Player, t: Types) -> bool {
        let mut any = false;
        self.zones.kinds_in(Loc::Hand(p), Slot::FIRST, &mut |k| any |= self.types_of(k).has(t));
        any
    }

    /// `owned`'s cards of the kind `k` (Duke).
    pub(crate) fn owned_of(&self, p: Player, k: Slot) -> u16 {
        u16::from(self.zones.owned(p).get(k))
    }

    /// `owned`'s cards from the pile that `pile` names, of every kind it holds (Obelisk).
    pub(crate) fn owned_of_pile(&self, p: Player, pile: Slot) -> u16 {
        self.zones.kinds_of_pile(pile).map(|k| self.owned_of(p, k)).sum()
    }

    /// `owned`'s cards with type `t` as printed, whatever the turn in progress makes of them
    /// (Vineyard: an Estate under Inheritance is no Action at the end of the game).
    pub(crate) fn owned_printed(&self, p: Player, t: Types) -> u16 {
        let owned = self.zones.owned(p);
        let of_type = owned.iter().filter(|&(k, _)| info(self.id(k)).types.has(t));
        of_type.map(|(_, n)| u16::from(n)).sum()
    }

    /// Copies of `c` among `p`'s cards, those `owned` counts (Fountain, Palace).
    pub(crate) fn owned_named(&self, p: Player, c: CardId) -> u16 {
        self.slot_of(c).map_or(0, |k| self.owned_of(p, k))
    }

    /// Calls `f` once for each name among `p`'s cards, with its printed types and copies
    /// (Keep, Orchard). Printed: no one's turn is in progress at the end of the game.
    pub(crate) fn each_owned(&self, p: Player, f: &mut dyn FnMut(Slot, Types, u8)) {
        self.zones.owned(p).iter().for_each(|(k, n)| f(k, info(self.id(k)).types, n));
    }

    /// Whether kind `k` comes from a Supply pile that has no card left (Tower).
    pub(crate) fn from_empty_pile(&self, k: Slot) -> bool {
        self.zones.from_empty_supply_pile(k)
    }

    /// Obelisk's pile, chosen at setup and public; `None` without Obelisk or an Action pile.
    pub(crate) fn obelisk_pile(&self) -> Option<Slot> {
        self.landscapes.obelisk
    }

    /// Empty Supply piles. A pile counts once however many kinds it holds; kinds outside the
    /// Supply (Cursed Gold, the Mouse's card) are not piles (Poacher, Dominion2nd p.13).
    pub(crate) fn empty_supply_piles(&self) -> u8 {
        self.zones.empty_supply_piles()
    }

    pub(crate) fn phase(&self) -> Phase {
        self.turn.phase
    }

    pub(crate) fn turn_has(&self, f: Flag) -> bool {
        self.turn.has(f)
    }

    /// Whether the turn before this one was taken by the same player (Outpost).
    pub(crate) fn previous_turn_was_mine(&self) -> bool {
        self.turn.previous_was_mine
    }

    /// Plays of kind `card` this turn so far, the current play included.
    pub(crate) fn played_this_turn(&self, card: Slot) -> u8 {
        self.turn.played.get(card)
    }

    /// Whether `p` is in their turn and has played no Action in it: asked of a card about to be
    /// played, whether it is the turn's first. A play before an effect was registered counts too
    /// (Q-0321).
    pub(crate) fn first_action(&self, p: Player) -> bool {
        self.turn.player == p && !self.turn.has(Flag::ActionPlayed)
    }

    pub(crate) fn landscape_id(&self, i: u8) -> CardId {
        self.landscapes.ids.as_slice()[i as usize]
    }

    /// Way of the Mouse's card, set aside at setup.
    pub(crate) fn mouse_card(&self) -> Option<Slot> {
        self.landscapes.mouse
    }

    /// `p`'s Inheritance: bought or not, and the card under `p`'s Estate token.
    pub(crate) fn inherited(&self, p: Player) -> Heir {
        self.tokens[p.index()].inherited
    }

    /// Whether `k` can be had from the Supply, while a copy is left: the kind of a Supply pile, not
    /// one beside it, and of a pile of several kinds only the card on top now. Every choice of a
    /// card or a pile of the Supply asks this.
    pub(crate) fn in_supply(&self, k: Slot) -> bool {
        self.zones.in_supply(k)
    }

    /// The Ruins that can be gained now: the card on top of their pile, `None` when it is empty or not
    /// in the game. Every gain of one turns up the next, so a card that gives two asks again after
    /// the first (`Plan::then`).
    pub(crate) fn top_ruins(&self) -> Option<Slot> {
        self.zones.column(self.slot_of(id::ABANDONED_MINE)?)?.last().copied()
    }

    /// The kind that names the pile of `k`, for what belongs to the whole pile (a Trait, Obelisk's
    /// choice, a pile gained from already): of a split pile the card on top as the game starts.
    pub(crate) fn pile_of(&self, k: Slot) -> Slot {
        self.zones.pile_of(k)
    }

    /// The printed types of the pile of `k` itself, not of its card on top now: those of the
    /// pile's heading card (Dominion-Empires-Rules p.5).
    pub(crate) fn pile_types(&self, k: Slot) -> Types {
        crate::setup::pile_types(self.id(self.pile_of(k)))
    }

    /// Whether this is the Buy phase of `p`'s own turn, the playing of Treasures included.
    pub(crate) fn in_buy_phase_of(&self, p: Player) -> bool {
        p == self.turn.player && matches!(self.turn.phase, Phase::Treasure | Phase::Buy)
    }

    /// Whether the turn's coins and Potions cover a cost. Its Debt needs nothing.
    pub(crate) fn affords(&self, c: Cost) -> bool {
        u16::from(c.coins) <= self.turn.coins && (!c.potion || self.turn.potions > 0)
    }

    /// The coins the turn has left to spend.
    pub(crate) fn coins(&self) -> u16 {
        self.turn.coins
    }

    /// Cards the turn's player gained in the Buy phase in progress; in the window of its end, in the
    /// one that ends (Merchant Guild, Exploration, Hermit). In a possessed turn the possessor gains,
    /// and it stays 0.
    #[allow(dead_code, reason = "for the card units that wait for it (Merchant Guild, Exploration, Hermit)")]
    pub(crate) fn gained_in_buy_phase(&self) -> u8 {
        self.turn.gained
    }

    /// The player whose turn it is; of a possessed turn, the possessed player.
    pub(crate) fn turn_player(&self) -> Player {
        self.turn.player
    }

    /// Whether "this" is still in play as this play left it (Small Castle, Mining Village): never
    /// for a card played where it lies.
    pub(crate) fn still_in_play(&self, me: Me) -> bool {
        me.in_play().is_some_and(|r| self.zones.find(r).is_some())
    }

    /// Whether "this" can go back to its pile: still in play as this play left it, and of a kind
    /// that has a pile.
    pub(crate) fn can_return(&self, me: Me) -> bool {
        let Some(r) = me.in_play() else { return false };
        self.zones.find(r).is_some_and(|rec| self.zones.has_pile(rec.card()))
    }

    /// Whether one of the game's landscapes is a Way: then each Action play asks the Way choice.
    pub(crate) fn has_way(&self) -> bool {
        self.landscapes.ids.as_slice().iter().any(|&id| info(id).types.has(Types::WAY))
    }

    /// The card number that names `src` in a decision. A pending effect is named by the card
    /// whose code registered it: a kind, a Boon, a landscape or a State (B2).
    pub(crate) fn source_id(&self, src: Source) -> CardId {
        match src {
            Source::Card(c) | Source::Moved(c) => self.id(c),
            Source::Pending(i) => self.pending.card_id(i),
            Source::Group(g) => self.id(self.pending.group(g).expect("a group whose effect waits").card),
            Source::Landscape(i) => self.landscape_id(i),
            Source::Held(h) => h.card(),
            Source::PossessedTrash => id::POSSESSION,
        }
    }

    /// The first Boon a card turned over and still holds.
    pub(crate) fn turned_boon(&self) -> Option<crate::ids::Boon> {
        (0..12).find(|i| self.fate.turned >> i & 1 != 0).map(crate::ids::Boon)
    }

    pub(crate) fn coffers(&self, p: Player) -> u16 {
        self.tokens[p.index()].coffers
    }

    pub(crate) fn villagers(&self, p: Player) -> u16 {
        self.tokens[p.index()].villagers
    }

    /// What `p` can pay the Ally (`Plan::spend_favors`): an Ally's `WANTS` asks it, so that the
    /// window offers the Ally only to a player who can.
    pub(crate) fn favors(&self, p: Player) -> u16 {
        self.tokens[p.index()].favors
    }

    pub(crate) fn has_minus_card(&self, p: Player) -> bool {
        self.tokens[p.index()].marks & Tokens::MINUS_CARD != 0
    }

    pub(crate) fn has_minus_coin(&self, p: Player) -> bool {
        self.tokens[p.index()].marks & Tokens::MINUS_COIN != 0
    }

    pub(crate) fn journey_face_down(&self, p: Player) -> bool {
        self.tokens[p.index()].marks & Tokens::JOURNEY_DOWN != 0
    }

    pub(crate) fn holds_state(&self, p: Player, st: StateCard) -> bool {
        self.tokens[p.index()].states & st.bit() != 0
    }

    /// Who holds an Artifact, public to both players.
    pub(crate) fn holder(&self, a: Artifact) -> Option<Player> {
        self.landscapes.artifacts[a as usize]
    }

    /// The States and Artifacts `p` holds.
    pub(crate) fn held(&self, p: Player) -> impl Iterator<Item = Held> + '_ {
        let states = StateCard::ALL.into_iter().filter(move |&st| self.holds_state(p, st)).map(Held::State);
        states.chain(Artifact::ALL.into_iter().filter(move |&a| self.holder(a) == Some(p)).map(Held::Artifact))
    }

    /// False only when `held(p)` is empty, at less cost than running it.
    pub(crate) fn holds_any(&self, p: Player) -> bool {
        self.tokens[p.index()].states != 0 || self.landscapes.artifacts != [None; Artifact::COUNT]
    }

    /// The index of a landscape of this game (`Plan::trash_unheard`).
    pub(crate) fn landscape_index(&self, c: CardId) -> Option<u8> {
        self.landscapes.ids.as_slice().iter().position(|&l| l == c).map(|i| i as u8)
    }

    /// Whether `p` has a cube on the landscape at index `l`.
    pub(crate) fn owns(&self, p: Player, l: u8) -> bool {
        self.tokens[p.index()].projects >> l & 1 != 0
    }

    /// Whether `p` owns the Project `c`: for a Project whose rule no window offers (Canal lowers
    /// costs in `cost_of`). A Project with a trigger needs no question: `Live::Owned` asks it.
    #[allow(dead_code, reason = "a read for the card units that wait for the Projects")]
    pub(crate) fn owns_project(&self, p: Player, c: CardId) -> bool {
        self.landscape_index(c).is_some_and(|l| self.owns(p, l))
    }

    /// Cards picked so far by `p`'s set pick in progress.
    pub(crate) fn selected_count(&self, p: Player) -> u8 {
        u8::try_from(self.zones.selected(p).total()).unwrap_or(u8::MAX)
    }
}

/// The card kinds in one game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct KindTable {
    pub(in crate::kernel) len: u8,
    pub(in crate::kernel) ids: [CardId; MAX_KINDS],
    /// Behavior per slot, resolved once at setup. Setup refuses a kingdom with an
    /// unimplemented card, so the engine never meets a kind without behavior.
    pub(in crate::kernel) impls: [Impl; MAX_KINDS],
    /// Some kind has a trigger. Without one, a window lists no card source and skips the scan
    /// of the zones.
    pub(in crate::kernel) triggers: bool,
    /// The timings some kind has a trigger at, a bit for each `When` (`turn::listens`).
    pub(in crate::kernel) heard: u32,
    /// Some kind is a Night card, so the turn has a Night phase decision.
    pub(in crate::kernel) night: bool,
    /// Some kind can be paid for in a way of its own (`card::Price`).
    pub(in crate::kernel) priced: bool,
}

impl KindTable {
    /// The kinds in slot order. `None` for no kind, more than `MAX_KINDS`, or a card without a
    /// card file. Slots past `len` repeat the first kind, so equal kind lists give equal tables.
    pub(in crate::kernel) fn new(ids: &[CardId]) -> Option<KindTable> {
        let first = *ids.first()?;
        if ids.len() > MAX_KINDS {
            return None;
        }
        let mut t = KindTable {
            len: ids.len() as u8,
            ids: [first; MAX_KINDS],
            impls: [Impl::of(first)?; MAX_KINDS],
            triggers: false,
            heard: 0,
            night: false,
            priced: false,
        };
        for (i, &id) in ids.iter().enumerate() {
            t.ids[i] = id;
            t.impls[i] = Impl::of(id)?;
            t.triggers |= t.impls[i].trigger(0).is_some();
            let whens = (0..).map_while(|n| t.impls[i].trigger(n)).map(|t| 1 << t.when as u32);
            t.heard = whens.fold(t.heard, |all, bit| all | bit);
            t.night |= info(id).types.has(Types::NIGHT);
            t.priced |= t.impls[i].is_priced();
        }
        Some(t)
    }

    pub(in crate::kernel) fn len(&self) -> usize {
        self.len as usize
    }

    /// The place of kind `k` among the kinds with a trigger that stays (`Impl::stays`), in slot
    /// order: its bit in `Window::used`.
    pub(in crate::kernel) fn staying_place(&self, k: Slot) -> usize {
        self.impls[..k.index()].iter().filter(|i| i.stays()).count()
    }

    /// The slots of this game's kinds, ascending.
    pub(in crate::kernel) fn slots(&self) -> impl Iterator<Item = Slot> {
        Slot::all().take(self.len())
    }

    pub(in crate::kernel) fn id_of(&self, s: Slot) -> CardId {
        self.ids[s.index()]
    }
}

/// A set of in-play records, by index: one bit per record of `InPlay`. Kept as words of bytes,
/// not `u64`s, so that it adds no alignment to `Listener` and `Move`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HostSet(pub(in crate::kernel) [[u8; 8]; HOST_WORDS]);

const HOST_WORDS: usize = IN_PLAY_CAP / 64;
const _: () = assert!(IN_PLAY_CAP % 64 == 0, "a HostSet is whole words");

impl Default for HostSet {
    fn default() -> HostSet {
        HostSet::EMPTY
    }
}

impl FromIterator<usize> for HostSet {
    fn from_iter<I: IntoIterator<Item = usize>>(ixs: I) -> HostSet {
        let mut s = HostSet::EMPTY;
        ixs.into_iter().for_each(|ix| s.insert(ix));
        s
    }
}

impl HostSet {
    pub(in crate::kernel) const EMPTY: HostSet = HostSet([[0; 8]; HOST_WORDS]);

    #[cfg(test)]
    pub(crate) fn of(r: Option<PlayRef>) -> HostSet {
        r.map(PlayRef::ix).into_iter().collect()
    }

    fn word(&self, w: usize) -> u64 {
        u64::from_le_bytes(self.0[w])
    }

    pub(in crate::kernel) fn contains(&self, ix: usize) -> bool {
        self.word(ix / 64) >> (ix % 64) & 1 != 0
    }

    pub(in crate::kernel) fn insert(&mut self, ix: usize) {
        self.0[ix / 64] = (self.word(ix / 64) | 1 << (ix % 64)).to_le_bytes();
    }

    pub(in crate::kernel) fn remove(&mut self, ix: usize) {
        self.0[ix / 64] = (self.word(ix / 64) & !(1 << (ix % 64))).to_le_bytes();
    }

    fn zip(self, other: HostSet, f: impl Fn(u64, u64) -> u64) -> HostSet {
        let mut s = HostSet::EMPTY;
        for w in 0..HOST_WORDS {
            s.0[w] = f(self.word(w), other.word(w)).to_le_bytes();
        }
        s
    }

    pub(in crate::kernel) fn union(self, other: HostSet) -> HostSet {
        self.zip(other, |a, b| a | b)
    }

    pub(in crate::kernel) fn and(self, other: HostSet) -> HostSet {
        self.zip(other, |a, b| a & b)
    }

    pub(in crate::kernel) fn minus(self, other: HostSet) -> HostSet {
        self.zip(other, |a, b| a & !b)
    }

    pub(in crate::kernel) fn len(&self) -> usize {
        (0..HOST_WORDS).map(|w| self.word(w).count_ones() as usize).sum()
    }

    /// How many indices of the set are below `ix`.
    pub(in crate::kernel) fn rank(&self, ix: usize) -> usize {
        let (w, bit) = (ix / 64, ix % 64);
        let below: usize = (0..w).map(|i| self.word(i).count_ones() as usize).sum();
        below + (self.word(w) & ((1u64 << bit) - 1)).count_ones() as usize
    }

    /// The lowest index in the set.
    pub(in crate::kernel) fn first(&self) -> Option<usize> {
        (0..HOST_WORDS).find_map(|w| {
            let b = self.word(w);
            (b != 0).then(|| w * 64 + b.trailing_zeros() as usize)
        })
    }

    /// The indices in the set, ascending.
    pub(in crate::kernel) fn iter(self) -> impl Iterator<Item = usize> {
        (0..HOST_WORDS).flat_map(move |w| {
            let mut b = self.word(w);
            core::iter::from_fn(move || {
                (b != 0).then(|| {
                    let i = b.trailing_zeros() as usize;
                    b &= b - 1;
                    w * 64 + i
                })
            })
        })
    }

    /// Test only: the set of the records below 64 named by the bits of `bits`.
    #[cfg(test)]
    pub(in crate::kernel) fn from_bits(bits: u64) -> HostSet {
        let mut s = HostSet::EMPTY;
        s.0[0] = bits.to_le_bytes();
        s
    }

    /// Test only: the records below 64, as bits.
    #[cfg(test)]
    pub(in crate::kernel) fn bits(self) -> u64 {
        self.word(0)
    }
}

/// Whose events a listener hears.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Hears {
    /// Those of the player who registered it.
    #[default]
    Mine,
    /// Those of every other player.
    Others,
}

/// In whose window a listener stands, and so who picks its place among the others.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Acts {
    /// In a window of the player who registered it: for another player's event, a second window
    /// about it (`turn::open_both`).
    #[default]
    Owner,
    /// In the window of the player the event happened to, who picks its place.
    Subject,
}

/// How long a listener lasts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Life {
    /// Until the end of this turn, after the `TurnEnd` window.
    #[default]
    ThisTurn,
    /// A Duration's half that waits for the start of its owner's next turn, and acts there.
    NextStart,
    /// Until its player's next turn starts, whatever the kind of that turn: gone before the
    /// start-of-turn window opens.
    UntilMyTurn,
    /// Nothing ends it but its use: for the rest of the game (Hireling), or until the event it
    /// waits for (Secluded Shrine).
    #[allow(dead_code, reason = "for the card units that wait for it (Hireling, Secluded Shrine)")]
    Game,
}

/// How often each copy of a listener acts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Uses {
    /// For the first event it wants; then the copy is gone.
    #[default]
    Once,
    /// Once for every event it wants that comes after its registration (`Marks`).
    EachTime,
    /// For the first event it wants after its registration, all the copies there are then: they
    /// belong to that event (`Marks`), and one that happens inside its window finds none of them.
    /// The entry stays, with no copy, until its turn is over, so that the places in `Marks` hold.
    Next,
    /// At one event its player chooses: each it wants is offered once, and a copy that is not used
    /// waits for a later one. The entry stays as that of `Next` does.
    Chosen,
    /// It is no effect of a window but a fact that holds while the entry lasts, however many
    /// copies there are. The engine reads it where the fact matters: `Pending::unaffected_by` (an
    /// Attack), `turn::instead` (a play's instructions), and `Pending::hosts` (staying in play).
    Standing,
}

/// What a listener hears, where it acts, how long it lasts and how often it acts. The verbs of
/// `card.rs` ("Later effects") are the combinations a card can register.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Policy {
    pub(crate) hears: Hears,
    pub(crate) acts: Acts,
    pub(crate) life: Life,
    pub(crate) uses: Uses,
}

impl Policy {
    const MINE: Policy = Policy { hears: Hears::Mine, acts: Acts::Owner, life: Life::ThisTurn, uses: Uses::Once };
    pub(crate) const THIS_TURN: Policy = Policy::MINE;
    pub(crate) const NEXT_START: Policy = Policy { life: Life::NextStart, ..Policy::MINE };
    pub(crate) const EACH_TIME: Policy = Policy { uses: Uses::EachTime, ..Policy::MINE };
    pub(crate) const NEXT: Policy = Policy { uses: Uses::Next, ..Policy::MINE };
    pub(crate) const CHOSEN: Policy = Policy { uses: Uses::Chosen, ..Policy::MINE };
    /// `Listener::frame` is `None`: the entry keeps its hosts in play and does nothing else.
    pub(crate) const HOLD: Policy = Policy { life: Life::UntilMyTurn, uses: Uses::Standing, ..Policy::MINE };
    pub(crate) const OTHERS_EACH_TIME: Policy =
        Policy { hears: Hears::Others, acts: Acts::Subject, life: Life::UntilMyTurn, uses: Uses::EachTime };
    pub(crate) const OTHERS_STANDING: Policy = Policy { uses: Uses::Standing, ..Policy::OTHERS_EACH_TIME };
    pub(crate) const WATCH_OTHERS: Policy = Policy { acts: Acts::Owner, ..Policy::OTHERS_EACH_TIME };
    pub(crate) const NEXT_TIME: Policy = Policy { life: Life::Game, ..Policy::MINE };
    pub(crate) const EACH_TURN: Policy = Policy { life: Life::Game, uses: Uses::EachTime, ..Policy::MINE };
}

/// A later effect: run `frame` for `player` at `when`, as `policy` says, `count` times over. The
/// cards of its `Share`s stay in play while it waits (a Duration, and through `Zones::keep`,
/// whatever played it).
///
/// `frame: None` is a standing entry that names no card: one that only keeps its hosts in play
/// (Outpost, `Policy::HOLD`), or whose player no other player's Attack affects (Lighthouse,
/// `Policy::OTHERS_STANDING` at `When::AttackPlayed`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Listener {
    pub(crate) player: Player,
    pub(crate) when: When,
    pub(crate) policy: Policy,
    /// Copies merged into this entry; plays of one kind in one turn stay far below its limit.
    pub(crate) count: u16,
    pub(crate) frame: Option<Frame>,
}

impl Listener {
    /// Whether an event of `w`'s kind and player is one this entry may act on, before its frame's
    /// `wants` is asked.
    pub(in crate::kernel) fn stands_in(&self, w: &Window) -> bool {
        let placed = match self.policy.acts {
            Acts::Owner => w.player == self.player,
            Acts::Subject => w.player == w.happened_to(),
        };
        self.when == w.when && self.frame.is_some() && self.hears(w.happened_to()) && placed
    }

    /// Whether it hears the events of `p`.
    pub(in crate::kernel) fn hears(&self, p: Player) -> bool {
        match self.policy.hears {
            Hears::Mine => p == self.player,
            Hears::Others => p != self.player,
        }
    }

    /// Whether this entry stands in windows of `p`: for the entry of one frame of one card, true of
    /// one player only, so the entries of one player's windows are at most one a frame
    /// (`Kingdom::each_time_bound`).
    pub(in crate::kernel) fn acts_for(&self, p: Player) -> bool {
        match self.policy.acts {
            Acts::Owner => p == self.player,
            Acts::Subject => self.hears(p),
        }
    }

    /// Whether `Marks` below a window of `p` at `when` hold a place for this entry.
    pub(in crate::kernel) fn has_place(&self, when: When, p: Player) -> bool {
        let marked = matches!(self.policy.uses, Uses::EachTime | Uses::Next | Uses::Chosen);
        marked && self.when == when && self.acts_for(p)
    }
}

/// Most distinct listeners with a place in the `Marks` below one window
/// (`Kingdom::each_time_bound`): seven bits each, in a frame.
pub(crate) const EACH_TIME_CAP: usize = 12;

/// For one event, the copies of each `EachTime` and `Next` listener that have not acted on it, and
/// whether a `Chosen` one is still to be offered, by the entry's place among those of the table for
/// that timing and player. Taken when the event happens and
/// kept in the frame right below its window: a listener registered later is not in it, and a
/// gain inside the window has its own. These entries leave the table only between two turns
/// (`Pending::end_turn`, `Pending::start_turn`), when no window is open, so a place names the same
/// entry while a window is. Seven bits hold
/// 127 copies: an event that would owe a listener more panics, and no accepted kingdom is known
/// to get there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Marks([u8; Marks::BYTES]);

impl Marks {
    const BITS: usize = 7;
    const BYTES: usize = (EACH_TIME_CAP * Marks::BITS).div_ceil(8);
    const MOST: u8 = (1 << Marks::BITS) - 1;
    pub(in crate::kernel) const NONE: Marks = Marks([0; Marks::BYTES]);

    fn bits(&self) -> u128 {
        let mut all = [0; 16];
        all[..Marks::BYTES].copy_from_slice(&self.0);
        u128::from_le_bytes(all)
    }

    pub(in crate::kernel) fn left(&self, place: usize) -> u8 {
        (self.bits() >> (place * Marks::BITS)) as u8 & Marks::MOST
    }

    fn set(&mut self, place: usize, n: u8) {
        assert!(place < EACH_TIME_CAP, "the each_time_bound row of the capacity table is wrong");
        let at = place * Marks::BITS;
        let bits = self.bits() & !(u128::from(Marks::MOST) << at) | u128::from(n) << at;
        self.0.copy_from_slice(&bits.to_le_bytes()[..Marks::BYTES]);
    }

    /// One copy of the listener at `place` acts.
    pub(in crate::kernel) fn take(&mut self, place: usize) {
        self.set(place, self.left(place) - 1);
    }

    /// The listener at `place` has no copy left that heard the event.
    pub(in crate::kernel) fn forget(&mut self, place: usize) {
        self.set(place, 0);
    }
}

/// Copies of one entry of `Pending` that share one fate: those one card in play registered by the
/// plays no card repeated, or by the plays one other card in play repeated. They are lost when, at
/// the end of the turn, either card is not in play (the supplied page on the February 2025 errata,
/// `docs/rules/cards/seaside.md`). Until then they work: a share is marked lost as the card leaves
/// play, and Clean-up takes its copies from the entry (`Pending::next_lost`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Share {
    /// The entry in the low `ENTRY_BITS`, the copies above.
    copies: u8,
    /// The record of the card that registered them, and of the card that repeated its plays: `host`
    /// again when none did. A lost share names neither.
    host: u8,
    by: u8,
    /// The card this copy's play set aside in the group its card's plays share (Haven), as its `Slot`, or
    /// `NO_CARD`; `HIDDEN` in the observation of a player who may not know it; `LOST`.
    aside: u8,
}

/// The value of an unused entry of `Pending::shares`.
impl Default for Share {
    fn default() -> Share {
        Share { copies: 0, host: 0, by: 0, aside: Share::NO_CARD }
    }
}

impl Share {
    const ENTRY_BITS: u32 = 5;
    const ONE: u8 = 1 << Share::ENTRY_BITS;
    const NO_CARD: u8 = Share::HIDDEN - 1;
    const HIDDEN: u8 = 1 << 6;
    const LOST: u8 = 1 << 7;

    /// One copy, registered by the play `me`. `in_play`: its card is; when not, the copy is lost already.
    pub(in crate::kernel) fn of(me: Me, aside: Option<Slot>, in_play: bool) -> Share {
        let (host, by) = me.hangs_on();
        let aside = aside.map_or(Share::NO_CARD, |k| k.index() as u8);
        let share = Share { copies: Share::ONE, host: host.ix() as u8, by, aside };
        if in_play {
            share
        } else {
            share.lost()
        }
    }

    pub(in crate::kernel) fn entry(self) -> usize {
        (self.copies & (Share::ONE - 1)).into()
    }

    fn count(self) -> u16 {
        (self.copies >> Share::ENTRY_BITS).into()
    }

    fn is_lost(self) -> bool {
        self.aside & Share::LOST != 0
    }

    fn lost(self) -> Share {
        Share { host: 0, by: 0, aside: self.aside | Share::LOST, ..self }
    }

    fn aside(self) -> Option<Slot> {
        let k = self.aside & !Share::LOST;
        Slot::new(k.into()).filter(|_| k < Share::NO_CARD)
    }
}

const _: () = assert!(PENDING_CAP <= 1 << Share::ENTRY_BITS, "`Share::copies` names an entry");
const _: () = assert!(MAX_KINDS <= Share::NO_CARD as usize, "`Share::aside` names a kind");

/// What a loss at the end of a turn leaves to do.
pub(in crate::kernel) enum Lost {
    /// Nothing brings the cards of this group back.
    Group(Group),
    /// Nor this card of the group the plays of its card share.
    Aside(Player, Slot),
    Effect,
}

/// The pending effects. Two registrations with the same player, timing, policy and frame are
/// one entry, and the count goes up: they run in the same window and release their cards at the same
/// Clean-up (B4). Whose copies they are, `shares` says. In a window an
/// entry is named by its index (`Source::Pending`), shown as the card that registered it.
/// The effects that give set-aside groups back are apart (`GroupEffect`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Pending {
    listeners: Inline<Listener, PENDING_CAP>,
    shares: Inline<Share, SHARES_CAP>,
    groups: Inline<GroupEffect, GROUPS_CAP>,
}

/// The effect of a play that set a group of cards aside: at the start of each turn of the group's
/// owner it runs the card's `GROUP` hook, and it lasts while the group holds a card
/// (`Pending::release`). Two of them never merge, so it is no `Listener`, which takes nine times
/// the bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GroupEffect {
    pub(crate) group: Group,
    pub(crate) card: Slot,
    /// As in `Share`: the card that stays in play while the group holds a card, and the one that
    /// repeated its play.
    host: u8,
    by: u8,
    marks: u8,
}

impl GroupEffect {
    /// Has run, or was set up, in the turn in progress: it waits for a later one.
    const DONE: u8 = 1;
    /// One of its two cards has left play: it is over at the end of the turn.
    const LOST: u8 = 2;

    /// The effect the play `me` sets up.
    pub(crate) fn new(group: Group, me: Me) -> GroupEffect {
        let (host, by) = me.hangs_on();
        GroupEffect { group, card: me.card(), host: host.ix() as u8, by, marks: GroupEffect::DONE }
    }

    pub(crate) fn done(&self) -> bool {
        self.marks & GroupEffect::DONE != 0
    }

    /// The index of the record that stays in play for it.
    #[cfg(test)]
    pub(in crate::kernel) fn host(&self) -> usize {
        self.host.into()
    }

    fn is_lost(&self) -> bool {
        self.marks & GroupEffect::LOST != 0
    }

    pub(in crate::kernel) fn lose(&mut self) {
        (self.host, self.by) = (0, 0);
        self.marks |= GroupEffect::LOST;
    }
}

/// The value of an unused entry of `Pending::groups`.
impl Default for GroupEffect {
    fn default() -> GroupEffect {
        GroupEffect { group: Group::haven(Player::P0), card: Slot::FIRST, host: 0, by: 0, marks: 0 }
    }
}

impl Pending {
    pub(in crate::kernel) fn add_group(&mut self, e: GroupEffect) {
        assert!(
            !self.groups.is_full(),
            "set-aside groups would pass GROUPS_CAP: the groups_bound row of the capacity table is wrong"
        );
        debug_assert!(self.group(e.group).is_none(), "{:?} is taken", e.group);
        self.groups.push(e);
    }

    pub(crate) fn groups(&self) -> &[GroupEffect] {
        self.groups.as_slice()
    }

    pub(crate) fn group(&self, g: Group) -> Option<&GroupEffect> {
        self.groups().iter().find(|e| e.group == g)
    }

    /// The effect of group `g` runs now, and not again before a later turn.
    pub(in crate::kernel) fn run_group(&mut self, g: Group) {
        for e in self.groups.as_mut_slice().iter_mut().filter(|e| e.group == g) {
            e.marks |= GroupEffect::DONE;
        }
    }

    /// Group `g` holds no card any more: its effect is over, and its number is free.
    pub(in crate::kernel) fn release(&mut self, g: Group) {
        self.groups.retain(|e| e.group != g);
    }

    /// The effects of groups of `p` that wait in the start-of-turn window.
    pub(in crate::kernel) fn groups_waiting(&self, p: Player) -> impl Iterator<Item = &GroupEffect> {
        self.groups().iter().filter(move |e| e.group.owner() == p && !e.done())
    }

    /// The next group after `g`, in the order they were set aside, whose effect waits and is of
    /// the same card: a window's answer, which names the card, does not tell the two apart.
    pub(in crate::kernel) fn another(&self, g: Group) -> Option<Group> {
        let mut from = self.groups_waiting(g.owner()).skip_while(|e| e.group != g);
        let card = from.next()?.card;
        from.find(|e| e.card == card).map(|e| e.group)
    }

    /// The turn is over: its entries go, and every group's effect waits for a turn's start.
    pub(in crate::kernel) fn end_turn(&mut self) {
        self.retain(|e| e.policy.life != Life::ThisTurn);
        for e in self.groups.as_mut_slice() {
            e.marks &= !GroupEffect::DONE;
        }
    }

    /// A turn of `p` starts, before its first window: what lasted until then is over, and the
    /// cards it kept in play stay only for what else waits.
    pub(in crate::kernel) fn start_turn(&mut self, p: Player) {
        self.retain(|e| !(e.policy.life == Life::UntilMyTurn && e.player == p));
    }

    /// Whether an Attack `attacker` plays now leaves `p` unaffected (`Plan::unaffected_until_next_turn`).
    pub(in crate::kernel) fn unaffected_by(&self, attacker: Player, p: Player) -> bool {
        let shields = |e: &Listener| e.when == When::AttackPlayed && e.policy.uses == Uses::Standing;
        self.entries().iter().any(|e| shields(e) && e.player == p && e.hears(attacker))
    }

    /// Merges into the entry with equal (player, timing, policy, frame), or adds one. Setup's
    /// `pending_bound` keeps the table from filling; a full table here means that bound is wrong.
    pub(crate) fn add(
        &mut self,
        player: Player,
        when: When,
        policy: Policy,
        share: Option<Share>,
        frame: Option<Frame>,
    ) {
        let same = |e: &Listener| e.player == player && e.when == when && e.policy == policy && e.frame == frame;
        let entry = match self.listeners.as_slice().iter().position(same) {
            Some(i) => {
                let e = &mut self.listeners.as_mut_slice()[i];
                e.count = e.count.saturating_add(1);
                i
            }
            None => {
                assert!(
                    !self.listeners.is_full(),
                    "pending effects would pass PENDING_CAP: the pending_bound row of the capacity table is wrong"
                );
                self.listeners.push(Listener { player, when, policy, count: 1, frame });
                self.listeners.len() - 1
            }
        };
        if let Some(share) = share {
            self.hold(Share { copies: share.copies | entry as u8, ..share });
        }
    }

    /// A copy that set a card aside is a share of its own: a loss leaves one card for each, and a share
    /// of two copies would tell the other player that their cards are the same.
    fn hold(&mut self, one: Share) {
        let alone = one.aside().is_some();
        let same = |e: &Share| !alone && Share { copies: one.copies, ..*e } == one && e.entry() == one.entry();
        let room = |e: &Share| e.copies.checked_add(Share::ONE).is_some();
        if let Some(e) = self.shares.as_mut_slice().iter_mut().find(|e| same(e) && room(e)) {
            e.copies += Share::ONE;
            return;
        }
        assert!(
            !self.shares.is_full(),
            "shares of pending effects would pass SHARES_CAP: the shares_bound row of the capacity table is wrong"
        );
        self.shares.push(one);
    }

    /// Cards left play: what hangs on one that is not `live` any more is lost at the end of the turn,
    /// whoever's turn it is.
    /// Called before a record can be used again, so that an index names one card.
    pub(in crate::kernel) fn left_play(&mut self, live: impl Fn(usize) -> bool) {
        let gone = |host: u8, by: u8| !live(host.into()) || !live(by.into());
        for e in self.shares.as_mut_slice().iter_mut().filter(|e| !e.is_lost() && gone(e.host, e.by)) {
            *e = e.lost();
        }
        for e in self.groups.as_mut_slice().iter_mut().filter(|e| !e.is_lost() && gone(e.host, e.by)) {
            e.lose();
        }
    }

    /// Whether every card that something not lost hangs on is `live`.
    pub(in crate::kernel) fn held_by(&self, live: impl Fn(usize) -> bool) -> bool {
        self.handles().all(|(_, ix)| live(ix))
    }

    /// Test only: what a card that left play takes with it is not lost after all, as an engine without the
    /// rule would leave it, and hangs on the record `host`. How many it was.
    #[cfg(test)]
    pub(crate) fn keep_the_lost(&mut self, host: usize) -> usize {
        let shares = self.shares.as_mut_slice().iter_mut().filter(|e| e.is_lost());
        let shares = shares.map(|e| (e.host, e.by, e.aside) = (host as u8, host as u8, e.aside & !Share::LOST)).count();
        let groups = self.groups.as_mut_slice().iter_mut().filter(|e| e.is_lost());
        shares
            + groups.map(|e| (e.host, e.by, e.marks) = (host as u8, host as u8, e.marks & !GroupEffect::LOST)).count()
    }

    /// The turn ends: takes out one group or one share that is lost, and says what is left to do.
    pub(in crate::kernel) fn next_lost(&mut self) -> Option<Lost> {
        if let Some(group) = self.groups().iter().find(|e| e.is_lost()).map(|e| e.group) {
            self.release(group);
            return Some(Lost::Group(group));
        }
        let at = self.shares.as_slice().iter().position(|e| e.is_lost())?;
        let share = self.shares.as_slice()[at];
        debug_assert_eq!(
            self.shares.as_slice().iter().filter(|e| e.entry() == share.entry()).map(|e| e.count()).sum::<u16>(),
            self.entries()[share.entry()].count,
            "the shares of an entry are not its copies"
        );
        self.shares.remove(at);
        let e = &mut self.listeners.as_mut_slice()[share.entry()];
        let player = e.player;
        e.count = e.count.saturating_sub(share.count());
        if e.count == 0 {
            self.drop_entry(share.entry());
        }
        Some(share.aside().map_or(Lost::Effect, |k| Lost::Aside(player, k)))
    }

    fn drop_entry(&mut self, i: usize) {
        self.listeners.remove(i);
        self.shares.retain(|e| e.entry() != i);
        // The entries after it move down by one, and the entry is in the low bits.
        for e in self.shares.as_mut_slice().iter_mut().filter(|e| e.entry() > i) {
            e.copies -= 1;
        }
    }

    /// `*self = *from`, writing of the groups only the items live in one of the two.
    fn copy_live(&mut self, from: &Pending) {
        let Pending { listeners, shares, groups } = from;
        self.listeners = *listeners;
        self.shares.copy_live(shares);
        self.groups.copy_live(groups);
    }

    /// Every in-play card a pending effect keeps in play: one of this turn alone keeps none
    /// (`Plan::once_this_turn_for`).
    pub(crate) fn hosts(&self) -> HostSet {
        self.hosts_of(|e| e.policy.life != Life::ThisTurn)
    }

    /// Every in-play card a pending effect names, whether or not it keeps it there: its record holds.
    pub(crate) fn named(&self) -> HostSet {
        self.hosts_of(|_| true)
    }

    fn hosts_of(&self, of: impl Fn(&Listener) -> bool) -> HostSet {
        let shares = self.shares.as_slice().iter().filter(|e| !e.is_lost() && of(&self.entries()[e.entry()]));
        let groups = self.groups().iter().filter(|e| !e.is_lost()).map(|e| e.host);
        shares.map(|e| e.host).chain(groups).map(usize::from).collect()
    }

    /// The share whose copy of entry `i` acts next: one whose cards are in play, if there is one.
    fn next_share(&self, i: usize) -> Option<usize> {
        let of = |lost: bool| self.shares.as_slice().iter().position(|e| e.entry() == i && e.is_lost() == lost);
        of(false).or_else(|| of(true))
    }

    /// The card in play that registered the copy of entry `i` that acts next, and the one that repeated
    /// its play, by the indices of their records. `None` for an entry that hangs on no card, and once
    /// either has left play.
    pub(in crate::kernel) fn host_of(&self, i: usize) -> Option<(usize, usize)> {
        let e = self.shares.as_slice()[self.next_share(i)?];
        (!e.is_lost()).then(|| (e.host.into(), e.by.into()))
    }

    /// A copy of entry `i` has acted.
    fn take_share(&mut self, i: usize) {
        let Some(at) = self.next_share(i) else { return };
        let e = &mut self.shares.as_mut_slice()[at];
        if e.count() > 1 {
            e.copies -= Share::ONE;
        } else {
            self.shares.remove(at);
        }
    }

    /// The indices of the records that shares and groups name, with what tells one place from another: the
    /// same for every order of the table, and nothing of a card set aside.
    pub(in crate::kernel) fn handles(&self) -> impl Iterator<Item = (u64, usize)> + '_ {
        let place = |what: usize, copies: u8, host: u8, by: u8| {
            let place = (what as u64) << 16 | u64::from(copies) << 8 | u64::from(host == by) << 1;
            [(place, host.into()), (place | 1, by.into())]
        };
        let shares = self.shares.as_slice().iter().filter(|e| !e.is_lost());
        let shares = shares.flat_map(move |e| place(0, e.copies, e.host, e.by));
        let groups = self.groups().iter().filter(|e| !e.is_lost());
        shares.chain(groups.flat_map(move |e| place(1 + usize::from(e.group.number()), 0, e.host, e.by)))
    }

    /// In an observation's copy: which play of `p` set which card aside is not to be known.
    pub(in crate::kernel) fn hide_aside(&mut self, p: Player) {
        for e in self.shares.as_mut_slice().iter_mut().filter(|e| e.aside().is_some()) {
            if self.listeners.as_slice()[e.entry()].player == p {
                e.aside = e.aside & Share::LOST | Share::HIDDEN;
            }
        }
    }

    /// In a copy whose records moved: each index becomes what `moved` says, and the shares go in an
    /// order that does not say which was registered first.
    pub(in crate::kernel) fn moved(&mut self, moved: impl Fn(u8) -> u8) {
        for e in self.shares.as_mut_slice().iter_mut().filter(|e| !e.is_lost()) {
            (e.host, e.by) = (moved(e.host), moved(e.by));
        }
        self.shares.as_mut_slice().sort_unstable();
        for e in self.groups.as_mut_slice().iter_mut().filter(|e| !e.is_lost()) {
            (e.host, e.by) = (moved(e.host), moved(e.by));
        }
    }

    /// A sampled state: each card `hide_aside` hid becomes the next one `aside` gives for its player. With
    /// none left, its effect has already given another card back, and no card is as good as any.
    pub(in crate::kernel) fn reveal(&mut self, mut aside: impl FnMut(Player) -> Option<Slot>) {
        for e in self.shares.as_mut_slice().iter_mut().filter(|e| e.aside & Share::HIDDEN != 0) {
            let card = aside(self.listeners.as_slice()[e.entry()].player);
            e.aside = e.aside & Share::LOST | card.unwrap_or(Slot::FIRST).index() as u8;
        }
    }

    /// The card that registered entry `i`. Only an entry with a frame is named in a window.
    pub(crate) fn card_id(&self, i: u8) -> CardId {
        match self.listeners.as_slice()[i as usize].frame {
            Some(f) => f.card().expect("only a card's frame waits"),
            None => unreachable!("a window names only entries with a card's frame"),
        }
    }

    /// What the listeners with a place in `Marks` owe the event of `w`, which happens now. `None` when
    /// none of them may act on it: then the window has no `Marks` below it.
    pub(in crate::kernel) fn marks(&self, w: &Window) -> Option<Marks> {
        let mut marks = Marks::NONE;
        let marked = self.entries().iter().filter(|e| e.has_place(w.when, w.player));
        for (place, e) in marked.enumerate().filter(|(_, e)| e.stands_in(w)) {
            let owed = if e.policy.uses == Uses::Chosen { e.count.min(1) } else { e.count };
            let owed = u8::try_from(owed).ok().filter(|&n| n <= Marks::MOST);
            marks.set(place, owed.expect("more copies of a listener than `Marks` holds"));
        }
        (marks != Marks::NONE).then_some(marks)
    }

    /// The copies of the `Next` entry `i` belong to the event that happens now.
    pub(in crate::kernel) fn give_up(&mut self, i: usize) {
        self.listeners.as_mut_slice()[i].count = 0;
    }

    /// The place of entry `i` in the `Marks` below a window of `p` at its timing.
    pub(in crate::kernel) fn place(&self, i: usize, p: Player) -> usize {
        let when = self.entries()[i].when;
        self.entries()[..i].iter().filter(|e| e.has_place(when, p)).count()
    }

    pub(crate) fn entries(&self) -> &[Listener] {
        self.listeners.as_slice()
    }

    /// The entries, to be rewritten in an observation's copy of the state (`State::observe`).
    pub(in crate::kernel) fn entries_mut(&mut self) -> &mut [Listener] {
        self.listeners.as_mut_slice()
    }

    /// The effects that wait: distinct entries, and one for each group.
    pub(crate) fn len(&self) -> usize {
        self.listeners.len() + self.groups.len()
    }

    /// One copy of the `Once` entry `i` resolves: the count drops, and the entry goes at zero.
    pub(in crate::kernel) fn take_one(&mut self, i: usize) -> Listener {
        let e = self.listeners.as_mut_slice()[i];
        if e.count > 1 {
            self.use_one(i);
        } else {
            self.drop_entry(i);
        }
        e
    }

    /// One copy of entry `i` is used, and the entry stays. Whether a copy is left.
    pub(in crate::kernel) fn use_one(&mut self, i: usize) -> bool {
        self.take_share(i);
        let e = &mut self.listeners.as_mut_slice()[i];
        e.count -= 1;
        e.count > 0
    }

    /// Drops the entries `keep` refuses, keeping the order of the rest.
    pub(in crate::kernel) fn retain(&mut self, keep: impl Fn(&Listener) -> bool) {
        while let Some(i) = self.entries().iter().position(|e| !keep(e)) {
            self.drop_entry(i);
        }
    }
}

/// Landscapes in this game (Events, Landmarks, Ways, Traits, ...) and their state. Named by
/// `CardId` and by their index here, never by `Slot`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Landscapes {
    pub(crate) ids: Inline<CardId, 6>,
    /// A bit per landscape index, set at setup for one with a trigger.
    pub(crate) triggers: u8,
    /// Way of the Mouse's set-aside card. The card itself is an identity record in the
    /// set-aside zone, seen by both players.
    pub(crate) mouse: Option<Slot>,
    /// Traits on kingdom piles, set at setup: (pile's kind, landscape index). Setup refuses a
    /// kingdom with more (`SetupError::Capacity`).
    pub(crate) traits: Inline<(Slot, u8), 2>,
    /// Obelisk's pile, by its kind, chosen at setup.
    pub(crate) obelisk: Option<Slot>,
    /// Who holds each Artifact, by `Artifact`: one player or nobody. One that is not in the game
    /// is held by nobody.
    pub(crate) artifacts: [Option<Player>; Artifact::COUNT],
}

impl Landscapes {
    pub(in crate::kernel) const NONE: Landscapes = Landscapes {
        ids: Inline::filled(CardId(0)),
        triggers: 0,
        mouse: None,
        traits: Inline::filled((Slot::FIRST, 0)),
        obelisk: None,
        artifacts: [None; Artifact::COUNT],
    };
}

/// Boons and Hexes are not cards (Dominion-Nocturne-Rules p.3), so they take no `Slot`.
/// Each deck holds one of each of 12, so a deck is a 12-bit set of `Boon` or `Hex` indices;
/// drawing from it is a chance event like drawing a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct FateDecks {
    pub(crate) boons: u16,
    pub(crate) boons_discard: u16,
    pub(crate) hexes: u16,
    pub(crate) hexes_discard: u16,
    /// Boons a card turned over and still holds (Pixie, Fool): in neither pile.
    pub(crate) turned: u16,
    /// Druid's three Boons, dealt face up at setup and out of the Boon deck for the game.
    pub(crate) druid: Option<[crate::ids::Boon; 3]>,
}

/// Per-player counters that are not cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Tokens {
    pub(crate) vp: i16,
    /// Having any blocks buying cards and Events (Dominion-Empires-Rules p.4). Cards give it
    /// with no limit, and a player who never pays gathers it for a whole game.
    pub(crate) debt: u32,
    /// Coffers: a token is one coin, returned at any decision of its player's own turn.
    pub(crate) coffers: u16,
    /// Villagers: a token is one Action, returned in its player's own Action phase.
    pub(crate) villagers: u16,
    /// Favors: what the game's Ally is paid with, and nothing else. Without an Ally nobody has any.
    pub(crate) favors: u16,
    /// The tokens a player has one of at most, a bit each: `MINUS_CARD`, `MINUS_COIN`,
    /// `JOURNEY_DOWN`.
    pub(crate) marks: u8,
    /// States held, a bit per `StateCard`.
    pub(crate) states: u8,
    /// Boons kept until Clean-up (`Behavior::KEEP_UNTIL_CLEANUP`), a bit per Boon. Clean-up
    /// returns them to the Boon discard pile.
    pub(crate) kept_boons: u16,
    /// Inheritance: whether this player bought it, and what lies under their Estate token.
    pub(crate) inherited: Heir,
    /// Events used up, a bit per landscape index: once-per-game ones for good, once-per-turn
    /// ones until the turn ends.
    pub(crate) events_used: u8,
    /// Projects with this player's cube, a bit per landscape index: for good.
    pub(crate) projects: u8,
    /// Turns taken that count for the tie-breaker: extra turns do not
    /// (Dominion2nd p.6, Dominion-Alchemy-Rules p.6).
    pub(crate) normal_turns: u16,
}

impl Tokens {
    /// The -1 Card token: the next instruction to draw draws one card less.
    pub(crate) const MINUS_CARD: u8 = 1;
    /// The -1 coin token: the next coins got are one less.
    pub(crate) const MINUS_COIN: u8 = 2;
    /// The Journey token lies face down. It starts face up.
    pub(crate) const JOURNEY_DOWN: u8 = 4;
    /// Cubes a player has for the whole game, however many Projects are in it
    /// (Dominion-Renaissance-Rules p.3).
    pub(crate) const CUBES: u32 = 2;

    /// Whether the player can put a cube on the Project at landscape index `l`.
    pub(crate) fn takes_project(&self, l: usize) -> bool {
        self.projects >> l & 1 == 0 && self.projects.count_ones() < Tokens::CUBES
    }
}

/// A player's Inheritance. Bought with no card when none qualified: the player's turns still
/// make Estates Action and Command cards, and playing one plays nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Heir {
    #[default]
    NotBought,
    Bought(Option<Slot>),
}

/// A vector with inline, fixed capacity. `Copy` when `T` is. Items past `len` are kept at
/// `T::default()` so that derived equality compares only live items.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Inline<T: Copy, const N: usize> {
    len: u16,
    items: [T; N],
}

impl<T: Copy + Default, const N: usize> Default for Inline<T, N> {
    fn default() -> Self {
        Inline { len: 0, items: [T::default(); N] }
    }
}

impl<T: Copy, const N: usize> Inline<T, N> {
    const FITS: () = assert!(N <= u16::MAX as usize);

    /// An empty list whose unused items are `fill`, for item types without a `Default`. Equal
    /// lists compare equal when they are built with the same `fill`.
    pub(crate) const fn filled(fill: T) -> Self {
        Inline { len: 0, items: [fill; N] }
    }

    pub(crate) fn len(&self) -> usize {
        self.len as usize
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        let len = self.len();
        &mut self.items[..len]
    }

    pub(crate) fn is_full(&self) -> bool {
        self.len() == N
    }

    pub(crate) fn as_slice(&self) -> &[T] {
        &self.items[..self.len()]
    }

    /// Callers hold a bound that makes a full list impossible: each use names its row in the
    /// design document's capacity table. The assertion is the last line of defence.
    pub(crate) fn push(&mut self, x: T) {
        let () = Self::FITS;
        assert!(!self.is_full(), "Inline capacity {N} exceeded: a bound in the capacity table is wrong");
        self.items[self.len()] = x;
        self.len += 1;
    }

    pub(crate) fn last(&self) -> Option<&T> {
        self.as_slice().last()
    }

    /// `pop` for item types without a `Default`: the freed item becomes `fill` again, the value
    /// the list was `filled` with.
    pub(crate) fn pop_filled(&mut self, fill: T) -> Option<T> {
        let x = *self.last()?;
        self.len -= 1;
        self.items[self.len()] = fill;
        Some(x)
    }
}

impl<T: Copy + Default, const N: usize> Inline<T, N> {
    pub(crate) fn pop(&mut self) -> Option<T> {
        let i = self.len().checked_sub(1)?;
        self.len -= 1;
        Some(core::mem::take(&mut self.items[i]))
    }

    /// Makes this list equal to `from`, writing only the items live in one of the two.
    pub(crate) fn copy_live(&mut self, from: &Self) {
        let (old, new) = (self.len(), from.len());
        self.items[..new].copy_from_slice(from.as_slice());
        if new < old {
            self.items[new..old].fill(T::default());
        }
        self.len = from.len;
    }

    /// Removes item `i`, which must be live, keeping the order of the rest.
    pub(crate) fn remove(&mut self, i: usize) -> T {
        let len = self.len();
        let x = self.items[i];
        self.items.copy_within(i + 1..len, i);
        self.len -= 1;
        self.items[len - 1] = T::default();
        x
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(&T) -> bool) {
        let mut i = 0;
        while i < self.len() {
            if keep(&self.items[i]) {
                i += 1;
            } else {
                self.remove(i);
            }
        }
    }
}
