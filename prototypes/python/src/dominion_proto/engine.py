NP = 2
M64 = (1 << 64) - 1
CAP_TURNS = 500
END = -1
BUY = 1000

ACTION, TREASURE, VICTORY, CURSE_T, ATTACK, REACTION, DURATION, COMMAND = (1 << i for i in range(8))

NAME, COST, PCOST, TYPES, PILE, COIN, POT, VP, ON_PLAY = [], [], [], [], [], [], [], [], []


def card(name, cost, types, pile, pcost=0, coin=0, pot=0, vp=0, play=None):
    NAME.append(name)
    COST.append(cost)
    PCOST.append(pcost)
    TYPES.append(types)
    PILE.append(pile)
    COIN.append(coin)
    POT.append(pot)
    VP.append(vp)
    ON_PLAY.append(play)
    return len(NAME) - 1


COPPER = card("Copper", 0, TREASURE, 46, coin=1)
SILVER = card("Silver", 3, TREASURE, 40, coin=2)
GOLD = card("Gold", 6, TREASURE, 30, coin=3)
POTION = card("Potion", 4, TREASURE, 16, pot=1)
ESTATE = card("Estate", 2, VICTORY, 8, vp=1)
DUCHY = card("Duchy", 5, VICTORY, 8, vp=3)
PROVINCE = card("Province", 8, VICTORY, 8, vp=6)
CURSE = card("Curse", 0, CURSE_T, 10, vp=-1)

RUN, ANS, KIND_NAMES = [], [], []


def op(run, ans=None):
    RUN.append(run)
    ANS.append(ans)
    return len(RUN) - 1


def kind(name):
    KIND_NAMES.append(name)
    return len(KIND_NAMES) - 1


K_ACTION = kind("action_phase")
K_BUY = kind("buy_phase")


def shuffle(g, a):
    s = g.rng
    for i in range(len(a) - 1, 0, -1):
        s = (s + 0x9E3779B97F4A7C15) & M64
        z = ((s ^ (s >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        j = ((z ^ (z >> 31)) * (i + 1)) >> 64
        a[i], a[j] = a[j], a[i]
    g.rng = s


def draw(g, p, n):
    deck = g.deck[p]
    hand = g.hand[p]
    while n:
        if not deck:
            disc = g.discard[p]
            if not disc:
                return
            deck.extend(disc)
            disc.clear()
            shuffle(g, deck)
        k = n if n < len(deck) else len(deck)
        hand.extend(deck[-k:])
        del deck[-k:]
        n -= k


def gain(g, p, c):
    if g.possessor >= 0 and p == g.cur:
        p = g.possessor
    g.supply[c] -= 1
    g.discard[p].append(c)


def ask(g, fr, player, kind_, legal):
    g.stack.append(fr)
    g.decider = g.possessor if player == g.cur and g.possessor >= 0 else player
    g.kind = kind_
    g.legal = legal
    return True


def play_from_hand(g, p, c, chain):
    g.hand[p].remove(c)
    play = g.play[p]
    play.append(c)
    ON_PLAY[c](g, p, len(play) - 1, chain)


def run_action(g, fr):
    if g.actions:
        hand = g.hand[fr[1]]
        legal = tuple([c for c in ACTION_IDS if c in hand]) + (END,)
    else:
        legal = (END,)
    return ask(g, fr, fr[1], K_ACTION, legal)


def ans_action(g, fr, a):
    if a == END:
        return
    g.stack.append(fr)
    g.actions -= 1
    play_from_hand(g, fr[1], a, ())


def run_buy(g, fr):
    p = fr[1]
    if g.bought:
        legal = []
    else:
        hand = g.hand[p]
        legal = [c for c in TREASURE_IDS if c in hand]
    if g.buys:
        coins = g.coins
        pots = g.potions
        sup = g.supply
        for c in BUY_ORDER:
            if COST[c] > coins:
                break
            if sup[c] and PCOST[c] <= pots:
                legal.append(BUY + c)
    legal.append(END)
    return ask(g, fr, p, K_BUY, tuple(legal))


def ans_buy(g, fr, a):
    if a == END:
        return
    p = fr[1]
    g.stack.append(fr)
    if a >= BUY:
        c = a - BUY
        g.coins -= COST[c]
        g.potions -= PCOST[c]
        g.buys -= 1
        g.bought = True
        gain(g, p, c)
    else:
        g.hand[p].remove(a)
        g.play[p].append(a)
        g.coins += COIN[a]
        g.potions += POT[a]


def run_cleanup(g, fr):
    p = fr[1]
    disc = g.discard[p]
    dur = g.dur[p]
    if dur:
        disc.extend(dur)
        dur.clear()
    play = g.play[p]
    keep = g.keep
    if keep:
        for i, c in enumerate(play):
            (dur if i in keep else disc).append(c)
        keep.clear()
    else:
        disc.extend(play)
    play.clear()
    hand = g.hand[p]
    disc.extend(hand)
    hand.clear()
    draw(g, p, 5)


def run_play(g, fr):
    ON_PLAY[fr[2]](g, fr[1], fr[3], fr[4])


def run_draw(g, fr):
    draw(g, fr[1], fr[2])


OP_ACTION = op(run_action, ans_action)
OP_BUY = op(run_buy, ans_buy)
OP_CLEANUP = op(run_cleanup)
OP_PLAY = op(run_play)
OP_DRAW = op(run_draw)


def play_village(g, p, phys, chain):
    draw(g, p, 1)
    g.actions += 2


VILLAGE = card("Village", 3, ACTION, 10, play=play_village)


def play_smithy(g, p, phys, chain):
    draw(g, p, 3)


SMITHY = card("Smithy", 4, ACTION, 10, play=play_smithy)

K_CELLAR = kind("cellar_discard")


def run_cellar(g, fr):
    return ask(g, fr, fr[1], K_CELLAR, tuple(sorted(set(g.hand[fr[1]]))) + (END,))


def ans_cellar(g, fr, a):
    p = fr[1]
    if a == END:
        draw(g, p, fr[2])
        return
    g.hand[p].remove(a)
    g.discard[p].append(a)
    g.stack.append((OP_CELLAR, p, fr[2] + 1))


OP_CELLAR = op(run_cellar, ans_cellar)


def play_cellar(g, p, phys, chain):
    g.actions += 1
    g.stack.append((OP_CELLAR, p, 0))


CELLAR = card("Cellar", 2, ACTION, 10, play=play_cellar)


def play_moat(g, p, phys, chain):
    draw(g, p, 2)


MOAT = card("Moat", 2, ACTION | REACTION, 10, play=play_moat)

K_MOAT = kind("moat_reveal")
K_MILITIA = kind("militia_discard")
ATTACK_BODY = {}


def run_react(g, fr):
    _, p, c, k, mask = fr
    while k < NP:
        t = (p + k) % NP
        if MOAT in g.hand[t]:
            return ask(g, (OP_REACT, p, c, k, mask), t, K_MOAT, (MOAT, END))
        k += 1
    ATTACK_BODY[c](g, p, mask)


def ans_react(g, fr, a):
    _, p, c, k, mask = fr
    if a == MOAT:
        mask |= 1 << ((p + k) % NP)
    g.stack.append((OP_REACT, p, c, k + 1, mask))


OP_REACT = op(run_react, ans_react)


def militia_body(g, p, mask):
    g.coins += 2
    for k in range(NP - 1, 0, -1):
        t = (p + k) % NP
        if not mask >> t & 1:
            g.stack.append((OP_MILITIA, t))


def run_militia(g, fr):
    hand = g.hand[fr[1]]
    if len(hand) <= 3:
        return False
    return ask(g, fr, fr[1], K_MILITIA, tuple(sorted(set(hand))))


def ans_militia(g, fr, a):
    t = fr[1]
    g.hand[t].remove(a)
    g.discard[t].append(a)
    g.stack.append(fr)


OP_MILITIA = op(run_militia, ans_militia)


def play_militia(g, p, phys, chain):
    g.stack.append((OP_REACT, p, MILITIA, 1, 0))


MILITIA = card("Militia", 4, ACTION | ATTACK, 10, play=play_militia)
ATTACK_BODY[MILITIA] = militia_body


def witch_body(g, p, mask):
    draw(g, p, 2)
    for k in range(1, NP):
        t = (p + k) % NP
        if not mask >> t & 1 and g.supply[CURSE]:
            gain(g, t, CURSE)


def play_witch(g, p, phys, chain):
    g.stack.append((OP_REACT, p, WITCH, 1, 0))


WITCH = card("Witch", 5, ACTION | ATTACK, 10, play=play_witch)
ATTACK_BODY[WITCH] = witch_body

K_THRONE = kind("throne_room_target")


def run_throne(g, fr):
    hand = g.hand[fr[1]]
    return ask(g, fr, fr[1], K_THRONE, tuple([c for c in ACTION_IDS if c in hand]) + (END,))


def ans_throne(g, fr, a):
    if a == END:
        return
    _, p, phys, chain = fr
    g.hand[p].remove(a)
    play = g.play[p]
    play.append(a)
    j = len(play) - 1
    chain = chain + (phys,)
    g.stack.append((OP_PLAY, p, a, j, chain))
    ON_PLAY[a](g, p, j, chain)


OP_THRONE = op(run_throne, ans_throne)


def play_throne(g, p, phys, chain):
    g.stack.append((OP_THRONE, p, phys, chain))


THRONE_ROOM = card("Throne Room", 4, ACTION, 10, play=play_throne)


def play_caravan(g, p, phys, chain):
    draw(g, p, 1)
    g.actions += 1
    g.at_start[p].append((OP_DRAW, p, 1))
    keep = g.keep
    for i in chain + (phys,):
        if i not in keep:
            keep.append(i)


CARAVAN = card("Caravan", 4, ACTION | DURATION, 10, play=play_caravan)

K_BOM = kind("band_of_misfits_choice")


def run_bom(g, fr):
    sup = g.supply
    legal = tuple([c for c in BOM_TARGETS if sup[c]])
    if not legal:
        return False
    return ask(g, fr, fr[1], K_BOM, legal)


def ans_bom(g, fr, a):
    ON_PLAY[a](g, fr[1], fr[2], fr[3])


OP_BOM = op(run_bom, ans_bom)


def play_bom(g, p, phys, chain):
    g.stack.append((OP_BOM, p, phys, chain))


BAND_OF_MISFITS = card("Band of Misfits", 5, ACTION | COMMAND, 10, play=play_bom)


def play_possession(g, p, phys, chain):
    if not g.extra_turn:
        g.pending_extra = p


POSSESSION = card("Possession", 6, ACTION, 10, pcost=1, play=play_possession)


class Game:
    __slots__ = (
        "rng", "supply", "trash", "deck", "hand", "discard", "play", "dur", "at_start",
        "keep", "stack", "cur", "possessor", "extra_turn", "pending_extra", "next_normal",
        "actions", "buys", "coins", "potions", "bought", "turns", "total_turns",
        "decider", "kind", "legal", "done", "capped",
    )

    def __init__(self, seed):
        self.rng = seed & M64
        self.supply = PILE[:]
        self.trash = []
        self.deck = [[COPPER] * 7 + [ESTATE] * 3 for _ in range(NP)]
        self.hand = [[] for _ in range(NP)]
        self.discard = [[] for _ in range(NP)]
        self.play = [[] for _ in range(NP)]
        self.dur = [[] for _ in range(NP)]
        self.at_start = [[] for _ in range(NP)]
        self.keep = []
        self.stack = []
        self.cur = -1
        self.possessor = -1
        self.extra_turn = False
        self.pending_extra = -1
        self.next_normal = 0
        self.actions = self.buys = self.coins = self.potions = 0
        self.bought = False
        self.turns = [0] * NP
        self.total_turns = 0
        self.decider = -1
        self.kind = -1
        self.legal = ()
        self.done = False
        self.capped = False
        for p in range(NP):
            shuffle(self, self.deck[p])
            draw(self, p, 5)
        self._run()

    def step(self, a):
        if a not in self.legal:
            raise ValueError(f"illegal action {a} for {self.legal}")
        fr = self.stack.pop()
        ANS[fr[0]](self, fr, a)
        self._run()

    def _run(self):
        stack = self.stack
        while True:
            if not stack and not self._next_turn():
                return
            fr = stack.pop()
            if RUN[fr[0]](self, fr):
                return

    def _next_turn(self):
        if self.cur >= 0 and self._game_over():
            self.done = True
            self.decider = -1
            self.legal = ()
            return False
        if self.pending_extra >= 0:
            possessor = self.pending_extra
            p = (possessor + 1) % NP
            self.pending_extra = -1
            self.extra_turn = True
        else:
            possessor = -1
            p = self.next_normal
            self.next_normal = (p + 1) % NP
            self.turns[p] += 1
            self.total_turns += 1
            self.extra_turn = False
        self.cur = p
        self.possessor = possessor
        self.actions = 1
        self.buys = 1
        self.coins = 0
        self.potions = 0
        self.bought = False
        stack = self.stack
        stack.append((OP_CLEANUP, p))
        stack.append((OP_BUY, p))
        stack.append((OP_ACTION, p))
        start = self.at_start[p]
        if start:
            stack.extend(reversed(start))
            start.clear()
        return True

    def _game_over(self):
        sup = self.supply
        if sup[PROVINCE] == 0:
            return True
        empty = 0
        for c in PILE_IDS:
            if not sup[c]:
                empty += 1
        if empty >= 3:
            return True
        if self.total_turns >= CAP_TURNS:
            self.capped = True
            return True
        return False

    def clone(self):
        g = Game.__new__(Game)
        g.rng = self.rng
        g.supply = self.supply[:]
        g.trash = self.trash[:]
        g.deck = [z[:] for z in self.deck]
        g.hand = [z[:] for z in self.hand]
        g.discard = [z[:] for z in self.discard]
        g.play = [z[:] for z in self.play]
        g.dur = [z[:] for z in self.dur]
        g.at_start = [z[:] for z in self.at_start]
        g.keep = self.keep[:]
        g.stack = self.stack[:]
        g.cur = self.cur
        g.possessor = self.possessor
        g.extra_turn = self.extra_turn
        g.pending_extra = self.pending_extra
        g.next_normal = self.next_normal
        g.actions = self.actions
        g.buys = self.buys
        g.coins = self.coins
        g.potions = self.potions
        g.bought = self.bought
        g.turns = self.turns[:]
        g.total_turns = self.total_turns
        g.decider = self.decider
        g.kind = self.kind
        g.legal = self.legal
        g.done = self.done
        g.capped = self.capped
        return g

    def snapshot(self):
        out = []
        for name in Game.__slots__:
            v = getattr(self, name)
            if isinstance(v, list):
                v = tuple(tuple(x) if isinstance(x, list) else x for x in v)
            out.append(v)
        return tuple(out)

    def owned(self, p):
        return self.deck[p] + self.hand[p] + self.discard[p] + self.play[p] + self.dur[p]

    def scores(self):
        return [sum(VP[c] for c in self.owned(p)) for p in range(NP)]

    def winner(self):
        s = self.scores()
        best = max(s)
        top = [p for p in range(NP) if s[p] == best]
        if len(top) > 1:
            fewest = min(self.turns[p] for p in top)
            top = [p for p in top if self.turns[p] == fewest]
        return top[0] if len(top) == 1 else -1

    def card_totals(self):
        t = self.supply[:]
        for zones in (self.deck, self.hand, self.discard, self.play, self.dur):
            for z in zones:
                for c in z:
                    t[c] += 1
        for c in self.trash:
            t[c] += 1
        return t


NC = len(NAME)
ACTION_IDS = tuple(c for c in range(NC) if TYPES[c] & ACTION)
TREASURE_IDS = tuple(c for c in range(NC) if TYPES[c] & TREASURE)
PILE_IDS = tuple(range(NC))
BUY_ORDER = tuple(sorted(PILE_IDS, key=lambda c: COST[c]))
BOM_TARGETS = tuple(
    c for c in ACTION_IDS
    if not TYPES[c] & COMMAND and COST[c] < COST[BAND_OF_MISFITS] and PCOST[c] <= PCOST[BAND_OF_MISFITS]
)
