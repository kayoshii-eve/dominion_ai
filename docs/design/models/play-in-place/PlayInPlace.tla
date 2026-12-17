---------------------------- MODULE PlayInPlace ----------------------------
(***************************************************************************)
(* The play procedure for the cards that play a card that is not the card *)
(* in play: Band of Misfits and Overlord play a Supply pile's top card     *)
(* and leave it there, an Estate of a player who bought Inheritance        *)
(* plays the card set aside under that player's Estate token, Way of the   *)
(* Mouse plays its set-aside card, and Throne Room and Royal Carriage play *)
(* such cards again. One turn player, the Action phase and Clean-up.       *)
(* docs/design/play-in-place.md maps each part to its source and to the    *)
(* engine; the README in this directory gives the commands.                *)
(*                                                                         *)
(* Copies = {1}: one game. Copies = {1, 2}: two games run one after the    *)
(* other with different hosts for the same in-place card; copy 2 repeats   *)
(* the decisions copy 1 took inside that card's play (the twin runs of     *)
(* SameResultAnyHost).                                                     *)
(***************************************************************************)
EXTENDS Integers, Sequences, FiniteSets, TLC

CONSTANTS
    Copies,        \* {1} or {1, 2}
    TwinHost,      \* per copy, the hand card whose play starts a twin run
    TwinXs,        \* the in-place cards a twin run compares; {"none"} otherwise
    Hand0,         \* per copy, the starting hand: [Kinds -> Nat]
    Piles,         \* the kinds that have a Supply pile
    PileSize,      \* cards in each pile at the start
    Tavern0,       \* Royal Carriages on the Tavern mat at the start
    Actions0,      \* Actions at the start of the phase
    Inheritor,     \* the turn player bought Inheritance
    InhChoices,    \* the cards that may sit under the Estate token
    MouseInGame,   \* Way of the Mouse is in the game
    MouseChoices,  \* the cards that may be the Mouse's set-aside card
    Variant,       \* "correct", or one deliberately wrong rule
    MaxDepth       \* the nesting of plays the correct rules never exceed here

Variants == {"correct", "noCommandRestriction", "wayOnMouseCard", "inPlaceMoves",
             "thisIsHost", "hostNotKept", "chargePile", "engineFilters", "rcOnHost",
             "estateOldRule", "overlordBecomes", "hostStays", "keepsTransitive", "durWayStays",
             "countOnce", "estateAnyTurn", "skipAfterEmpty"}

Kinds == {"BoM", "Ovl", "Est", "TR", "RC", "Vil", "Exp", "Dur", "Arm", "Cns", "Pot"}

Twin == Cardinality(Copies) > 1

\* Printed types. Est is Victory; during the turns of a player who bought
\* Inheritance every Estate, in any zone, is also an Action and a Command.
Types(k) ==
    CASE k \in {"BoM", "Ovl"} -> {"Action", "Command"}
      [] k = "Est"            -> {"Victory"}
      [] k = "RC"             -> {"Action", "Reserve"}
      [] k = "Dur"            -> {"Action", "Duration"}
      [] OTHER                -> {"Action"}

TypesNow(k) == IF k = "Est" /\ (Inheritor \/ Variant = "estateAnyTurn") THEN {"Action", "Victory", "Command"} ELSE Types(k)

Coins(n) == [c |-> n, p |-> 0, d |-> 0]

\* Overlord costs 8 Debt; Pot costs 3 coins and a Potion.
Cost(k) ==
    CASE k = "BoM" -> Coins(5)
      [] k = "Ovl" -> [c |-> 0, p |-> 0, d |-> 8]
      [] k = "Est" -> Coins(2)
      [] k = "RC"  -> Coins(5)
      [] k = "Pot" -> [c |-> 3, p |-> 1, d |-> 0]
      [] k \in {"TR", "Arm", "Cns"} -> Coins(4)
      [] OTHER     -> Coins(3)

\* A cost is at most another when no part (coins, Potion, Debt) is larger;
\* "less than" is at most and not equal.
Le(a, b) == a.c <= b.c /\ a.p <= b.p /\ a.d <= b.d
Lt(a, b) == Le(a, b) /\ a # b

\* Where a card is, and what "this" names. One shape, so TLC compares them.
InPlay(r)    == [z |-> "inplay", r |-> r, p |-> "none"]
InSupply(p)  == [z |-> "supply", r |-> 0, p |-> p]
Aside(a)     == [z |-> "aside", r |-> 0, p |-> a]

NewRec(k) == [k |-> k, alive |-> TRUE, stay |-> FALSE, keeps |-> {}]
NoOffer == [d |-> "none", set |-> {}, legal |-> {}]
NoSnap == [none |-> TRUE]

\* Setup filters, from the sources.
InhLegal == {k \in Piles : "Action" \in Types(k) /\ "Command" \notin Types(k)
                           /\ "Duration" \notin Types(k) /\ Le(Cost(k), Coins(4))}
MouseLegal == {k \in Kinds \ Piles : "Action" \in Types(k) /\ "Duration" \notin Types(k)
                                     /\ Cost(k) \in {Coins(2), Coins(3)}}
\* The filter inheritance.rs declares today (non-Victory, no Command or Duration test).
InhEngine == {k \in Piles : "Action" \in Types(k) /\ "Victory" \notin Types(k) /\ Le(Cost(k), Coins(4))}

ASSUME Variant \in Variants
ASSUME Twin \/ ~Inheritor \/ Variant = "noCommandRestriction" \/ InhChoices \subseteq InhLegal
ASSUME Twin \/ ~MouseInGame \/ MouseChoices \subseteq MouseLegal

(* --algorithm PlayInPlace {
variables
    tx \in TwinXs,
    inh \in (IF Twin THEN {tx} ELSE InhChoices),
    mc \in (IF Twin THEN {tx} ELSE MouseChoices),
    hand = Hand0,
    sup = [c \in Copies |-> [p \in Piles |-> PileSize]],
    gains = [c \in Copies |-> [p \in Piles |-> 0]],
    trash = [c \in Copies |-> <<>>],
    deck = [c \in Copies |-> <<>>],
    tav = [c \in Copies |-> Tavern0],
    aside = [c \in Copies |-> [a \in {"inh", "mouse"} |-> TRUE]],
    recs = [c \in Copies |-> <<>>],
    coins = [c \in Copies |-> 0],
    acts = [c \in Copies |-> Actions0],
    plays = [c \in Copies |-> <<>>],
    evs = [c \in Copies |-> <<>>],
    log = [c \in Copies |-> <<>>],
    open = [c \in Copies |-> <<>>],
    offer = [c \in Copies |-> NoOffer],
    tape = <<>>,
    cur = [c \in Copies |-> 0],
    rec = [c \in Copies |-> FALSE],
    root = [c \in Copies |-> FALSE],
    div = [c \in Copies |-> FALSE],
    snap = [c \in Copies |-> NoSnap];

define {
    Alive(c, r) == recs[c][r].alive

    \* Band of Misfits and Overlord: the piles the sources allow.
    CmdLegal(c, k) ==
        {p \in Piles : sup[c][p] > 0
                       /\ "Action" \in TypesNow(p)
                       /\ "Command" \notin TypesNow(p)
                       /\ "Duration" \notin TypesNow(p)
                       /\ IF k = "BoM" THEN Lt(Cost(p), Cost("BoM")) ELSE Le(Cost(p), Coins(5))}

    \* The piles the procedure offers: the legal ones, or a wrong filter.
    CmdOffered(c, k) ==
        CASE Variant = "engineFilters" ->
               IF k = "BoM"
               THEN {p \in Piles : sup[c][p] > 0 /\ "Action" \in Types(p)
                                   /\ "Command" \notin Types(p) /\ Lt(Cost(p), Cost("BoM"))}
               ELSE {p \in Piles : sup[c][p] > 0 /\ "Action" \in Types(p) /\ Le(Cost(p), Coins(5))}
          [] Variant = "noCommandRestriction" ->
               {p \in Piles : sup[c][p] > 0 /\ "Action" \in TypesNow(p) /\ "Duration" \notin TypesNow(p)
                              /\ IF k = "BoM" THEN Lt(Cost(p), Cost("BoM")) ELSE Le(Cost(p), Coins(5))}
          [] OTHER -> CmdLegal(c, k)

    OrNone(S) == IF S = {} THEN {"none"} ELSE S

    \* Throne Room: an Action in hand, or none.
    TRLegal(c) == {k \in Kinds : hand[c][k] > 0 /\ "Action" \in TypesNow(k)} \cup {"none"}

    \* The gainer: any Supply card costing up to 4 coins.
    ArmLegal(c) == OrNone({p \in Piles : sup[c][p] > 0 /\ Le(Cost(p), Coins(4))})

    \* Action phase: an Action in hand while an Action is left, or end the phase.
    ActLegal(c) ==
        IF acts[c] > 0
        THEN {k \in Kinds : hand[c][k] > 0 /\ "Action" \in TypesNow(k)} \cup {"end"}
        ELSE {"end"}

    \* A Way may replace the instructions of any play of an Action card, except
    \* the play of the Mouse's own card that the Mouse makes (assumption).
    WayLegal(k, this) ==
        IF MouseInGame /\ "Action" \in TypesNow(k) /\ this # Aside("mouse")
        THEN {"way", "own"} ELSE {"own"}
    WayOffered(k, this) ==
        IF Variant = "wayOnMouseCard"
        THEN IF MouseInGame /\ "Action" \in TypesNow(k) THEN {"way", "own"} ELSE {"own"}
        ELSE WayLegal(k, this)

    \* Royal Carriage: after a play of a card that is in play and an Action.
    RCLegal(c, this) ==
        IF tav[c] > 0 /\ this.z = "inplay" /\ Alive(c, this.r) /\ "Action" \in TypesNow(recs[c][this.r].k)
        THEN {"call", "no"} ELSE {"no"}
    RCOffered(c, this, host) ==
        IF Variant = "rcOnHost"
        THEN IF tav[c] > 0 /\ Alive(c, host) /\ "Action" \in TypesNow(recs[c][host].k)
             THEN {"call", "no"} ELSE {"no"}
        ELSE RCLegal(c, this)

    \* "this" for an in-place play: the card played, or (wrongly) the host.
    ThisFor(src, host) == IF Variant = "thisIsHost" THEN InPlay(host) ELSE src

    \* A card moves by its own instruction only while it is in play.
    CanMove(c, this) ==
        \/ this.z = "inplay" /\ Alive(c, this.r)
        \/ Variant = "inPlaceMoves" /\ this.z = "supply" /\ sup[c][this.p] > 0
        \/ Variant = "inPlaceMoves" /\ this.z = "aside" /\ aside[c][this.p]

    \* Throne Room's played card is kept in play by Throne Room's host.
    TRKeeps(this, host) == IF Variant = "hostNotKept" /\ this.z # "inplay" THEN {} ELSE {host}

    \* Twin runs: copy 1 decides freely and records its decisions inside the
    \* in-place card's play; copy 2 repeats them. Decisions outside that play
    \* start the twin run and are fixed.
    Choose(c, d, k, S) ==
        IF ~Twin THEN S
        ELSE IF ~rec[c]
             THEN CASE d = "way" -> (IF k = "Vil" THEN {"way"} ELSE {"own"}) \cap S
                    [] d = "cmd" -> {tx} \cap S
                    [] OTHER     -> {"no", "none", "own"} \cap S
        ELSE IF root[c] /\ d = "way" THEN {"own"} \cap S
        ELSE IF c = 1 THEN S
        ELSE IF cur[c] < Len(tape) /\ tape[cur[c] + 1] \in S
             THEN {tape[cur[c] + 1]} ELSE {"DIVERGE"}

    Recorded(c, d) == Twin /\ rec[c] /\ ~(root[c] /\ d = "way")

    \* The history of plays, a ghost the procedure never reads: one entry per
    \* play (k, card = where the played card is, by = the entry of the play or
    \* Royal Carriage call that played it, 0 for the Action phase, own = its own
    \* instructions ran, not a Way's) and one per Royal Carriage call.
    \* open is the stack of entries still resolving.
    Top(s) == IF s = <<>> THEN 0 ELSE s[Len(s)]
    Front(s) == SubSeq(s, 1, Len(s) - 1)
    Resolved(c) == LET o == Front(open[c]) IN IF o # <<>> /\ log[c][Top(o)].call THEN Front(o) ELSE o
    Ents(c) == 1..Len(log[c])

    \* Clean-up: what stays in play.
    Recs(c) == 1..Len(recs[c])
    Durs(c) == {r \in Recs(c) : Alive(c, r) /\ recs[c][r].stay}
    \* As the procedure records it: a staying Duration and the cards in its keeps.
    Kept1(c) == Durs(c) \cup {q \in Recs(c) : Alive(c, q) /\ \E r \in Durs(c) : q \in recs[c][r].keeps}
    MechStay(c) ==
        IF Variant = "keepsTransitive"
        THEN Kept1(c) \cup {q \in Recs(c) : Alive(c, q) /\ \E r \in Kept1(c) : q \in recs[c][r].keeps}
        ELSE Kept1(c)
    \* As the sources say it, from the history alone: a Duration card in play at
    \* least one of whose plays ran its own instructions; and the card in play
    \* that directly played such a Duration, which for a card played in place
    \* is the card in play that played it there.
    SrcDur(c) == {r \in Recs(c) : Alive(c, r) /\ "Duration" \in Types(recs[c][r].k)
                                /\ \E i \in Ents(c) : log[c][i].card = InPlay(r) /\ log[c][i].own}
    Holder(c, i) ==
        IF log[c][i].card.z = "inplay" THEN log[c][i].card.r
        ELSE IF log[c][i].by > 0 /\ log[c][log[c][i].by].card.z = "inplay"
             THEN log[c][log[c][i].by].card.r ELSE 0
    SourceStay(c) ==
        SrcDur(c) \cup {q \in Recs(c) : Alive(c, q) /\ \E j \in Ents(c) :
                          /\ log[c][j].by > 0 /\ log[c][j].card.z = "inplay"
                          /\ log[c][j].card.r \in SrcDur(c)
                          /\ Holder(c, log[c][j].by) = q}

    \* Twin runs: what a game looks like once the host's play has resolved,
    \* with the host card (record 1) named HOST and the zone of the in-place
    \* card (Supply or set aside) named notinplay.
    NormK(c, r) == IF r = 1 THEN "HOST" ELSE recs[c][r].k
    NormT(t) == IF t.z \in {"supply", "aside"} THEN [z |-> "notinplay", r |-> 0]
                ELSE [z |-> t.z, r |-> t.r]
    Proj(c) ==
        [coins |-> coins[c], acts |-> acts[c], plays |-> Tail(plays[c]), hand |-> hand[c],
         sup |-> sup[c], gains |-> gains[c], trash |-> trash[c], deck |-> deck[c], tav |-> tav[c],
         aside |-> aside[c],
         evs |-> [i \in 1..Len(evs[c]) |->
                    [e |-> evs[c][i].e, this |-> NormT(evs[c][i].this), moved |-> evs[c][i].moved,
                     n1 |-> evs[c][i].n1, n2 |-> evs[c][i].n2]],
         live |-> [q \in Kinds \cup {"HOST"} |-> Cardinality({r \in Recs(c) : Alive(c, r) /\ NormK(c, r) = q})],
         stay |-> {NormK(c, r) : r \in MechStay(c)}]
}

macro Note(w, d) {
    if (Recorded(self, d)) {
        if (self = 1) { tape := Append(tape, w) } else { cur[self] := cur[self] + 1 }
    };
    div[self] := div[self] \/ w = "DIVERGE";
}

\* One play of card kind k: this names the card the instructions mean, of is
\* where the played card is (a ghost for the property on "this"), host is the
\* in-play card that stays for the play's lasting effects. become: the old
\* rule where a card in play takes on another card's instructions as itself
\* (no new play, no Way choice).
procedure Play(k, this, of, host, become)
variables x = "none", r2 = 0, n = 0;
{
PCount:
    if (~become /\ (Variant # "countOnce" \/ this.z = "inplay")) { plays[self] := Append(plays[self], k) };
PWay:
    if (become) { x := "own" }
    else {
        with (S = WayOffered(k, this), w \in Choose(self, "way", k, S)) {
            offer[self] := [d |-> "way", set |-> S, legal |-> WayLegal(k, this)];
            x := w;
            Note(w, "way");
        }
    };
PWayGo:
    if (~become) {
        log[self] := Append(log[self], [k |-> k, card |-> of, by |-> Top(open[self]), own |-> x # "way", call |-> FALSE]);
        open[self] := Append(open[self], Len(log[self]));
    };
    if (Variant = "durWayStays" /\ x = "way" /\ k = "Dur" /\ this.z = "inplay") { recs[self][this.r].stay := TRUE };
    root[self] := (x = "way" /\ Twin /\ ~rec[self]);
    rec[self] := rec[self] \/ (x = "way" /\ Twin);
    if (x = "way") {
        call Play(mc, Aside("mouse"), Aside("mouse"), host, FALSE);
        goto PRC;
    } else if (k \in {"BoM", "Ovl"}) {
        goto PCmd;
    } else if (k = "Est") {
        goto PEst;
    } else if (k = "TR") {
        goto PTR;
    } else if (k = "Arm") {
        goto PArm;
    } else {
        goto PSimple;
    };
PCmd:
    with (S = OrNone(CmdOffered(self, k)), w \in Choose(self, "cmd", k, S)) {
        offer[self] := [d |-> k, set |-> S, legal |-> OrNone(CmdLegal(self, k))];
        x := w;
        Note(w, "cmd");
        if (Variant = "chargePile" /\ w \in Piles) { sup[self][w] := sup[self][w] - 1 };
    };
PCmdGo:
    if (x \notin Piles) {
        goto PRC;
    } else if (Variant = "overlordBecomes" /\ k = "Ovl") {
        rec[self] := Twin \/ rec[self];
        call Play(x, InPlay(host), InPlay(host), host, TRUE);
        goto PRC;
    } else {
        root[self] := Twin /\ ~rec[self];
        rec[self] := Twin \/ rec[self];
        call Play(x, ThisFor(InSupply(x), host), InSupply(x), host, FALSE);
        goto PRC;
    };
PEst:
    if (Variant = "estateOldRule") {
        rec[self] := Twin \/ rec[self];
        call Play(inh, InPlay(host), InPlay(host), host, TRUE);
        goto PRC;
    } else {
        root[self] := Twin /\ ~rec[self];
        rec[self] := Twin \/ rec[self];
        call Play(inh, ThisFor(Aside("inh"), host), Aside("inh"), host, FALSE);
        goto PRC;
    };
PTR:
    with (S = TRLegal(self), w \in Choose(self, "tr", k, S)) {
        offer[self] := [d |-> "tr", set |-> S, legal |-> S];
        x := w;
        Note(w, "tr");
    };
PTRIn:
    if (x \notin Kinds) {
        goto PRC;
    } else {
        hand[self][x] := hand[self][x] - 1;
        recs[self] := Append(recs[self], [NewRec(x) EXCEPT !.keeps = TRKeeps(this, host)]);
        r2 := Len(recs[self]);
        n := 2;
    };
PTRPlay:
    if (n > 0 /\ ~(Variant = "skipAfterEmpty" /\ n = 1 /\ x \in {"BoM", "Ovl"} /\ \E p \in Piles : sup[self][p] = 0)) {
        n := n - 1
    } else { goto PRC };
PTRCall:
    call Play(x, InPlay(r2), InPlay(r2), r2, FALSE);
    goto PTRPlay;
PArm:
    with (S = ArmLegal(self), w \in Choose(self, "arm", k, S)) {
        offer[self] := [d |-> "arm", set |-> S, legal |-> S];
        Note(w, "arm");
        if (w \in Piles) {
            sup[self][w] := sup[self][w] - 1;
            gains[self][w] := gains[self][w] + 1;
            deck[self] := Append(deck[self], w);
        }
    };
    goto PRC;
PSimple:
    if (k = "Vil") {
        acts[self] := acts[self] + 2;
        if (Variant = "hostStays" /\ this.z # "inplay") { recs[self][host].stay := TRUE };
    } else if (k = "Dur") {
        coins[self] := coins[self] + 1;
        if (this.z = "inplay") {
            recs[self][this.r].stay := TRUE;
        } else {
            recs[self][host].stay := TRUE;
        }
    } else if (k = "Cns") {
        coins[self] := coins[self] + 2;
        evs[self] := Append(evs[self],
            [e |-> "read", this |-> this, of |-> of, moved |-> FALSE,
             n1 |-> Len(plays[self]),
             n2 |-> Cardinality({r \in Recs(self) : Alive(self, r) /\ "Action" \in TypesNow(recs[self][r].k)})]);
    } else if (k \in {"Exp", "RC"}) {
        \* Exp: trash this; if it moved, +2 coins (+1 Action either way).
        \* RC: +1 Action; put this on the Tavern mat.
        acts[self] := acts[self] + 1;
        with (m = CanMove(self, this),
              mk = IF this.z = "inplay" THEN recs[self][this.r].k ELSE k) {
            recs[self] := IF m /\ this.z = "inplay"
                          THEN [recs[self] EXCEPT ![this.r].alive = FALSE] ELSE recs[self];
            sup[self] := IF m /\ this.z = "supply"
                         THEN [sup[self] EXCEPT ![this.p] = @ - 1] ELSE sup[self];
            aside[self] := IF m /\ this.z = "aside"
                           THEN [aside[self] EXCEPT ![this.p] = FALSE] ELSE aside[self];
            trash[self] := IF m /\ k = "Exp" THEN Append(trash[self], mk) ELSE trash[self];
            coins[self] := IF m /\ k = "Exp" THEN coins[self] + 2 ELSE coins[self];
            tav[self] := IF m /\ k = "RC" THEN tav[self] + 1 ELSE tav[self];
            evs[self] := Append(evs[self],
                [e |-> "move", this |-> this, of |-> of, moved |-> m, n1 |-> 0, n2 |-> 0]);
        }
    };
PRC:
    if (~become) { open[self] := Resolved(self) };
    if (Twin /\ rec[self] /\ this = InPlay(1)) {
        snap[self] := Proj(self);
        div[self] := div[self] \/ (self # 1 /\ cur[self] # Len(tape));
        rec[self] := FALSE;
    };
PRCWin:
    with (S = RCOffered(self, this, host), w \in Choose(self, "rc", k, S)) {
        offer[self] := [d |-> "rc", set |-> S, legal |-> RCLegal(self, this)];
        x := w;
        Note(w, "rc");
    };
PRCGo:
    if (x = "call") {
        r2 := IF this.z = "inplay" THEN this.r ELSE host;
    } else {
        return;
    };
PRCCall:
    tav[self] := tav[self] - 1;
    recs[self] := Append([recs[self] EXCEPT ![r2].keeps = @ \cup {Len(recs[self]) + 1}], NewRec("RC"));
    log[self] := Append(log[self], [k |-> "RC", card |-> InPlay(Len(recs[self])), by |-> 0, own |-> FALSE, call |-> TRUE]);
    open[self] := Append(open[self], Len(log[self]));
    call Play(recs[self][r2].k, InPlay(r2), InPlay(r2), r2, FALSE);
    return;
}

fair process (pl \in Copies)
variables y = "none";
{
Start:
    await ~Twin \/ self = 1 \/ pc[1] = "Done";
    if (Twin) {
        hand[self][TwinHost[self]] := hand[self][TwinHost[self]] - 1;
        acts[self] := acts[self] - 1;
        recs[self] := Append(recs[self], NewRec(TwinHost[self]));
        call Play(TwinHost[self], InPlay(1), InPlay(1), 1, FALSE);
        goto Fin;
    };
Act:
    with (S = ActLegal(self), w \in S) {
        offer[self] := [d |-> "act", set |-> S, legal |-> S];
        y := w;
    };
ActGo:
    if (y = "end") {
        goto Fin;
    } else {
        hand[self][y] := hand[self][y] - 1;
        acts[self] := acts[self] - 1;
        recs[self] := Append(recs[self], NewRec(y));
        call Play(y, InPlay(Len(recs[self])), InPlay(Len(recs[self])), Len(recs[self]), FALSE);
        goto Act;
    };
Fin:
    skip;
}
} *)

\* BEGIN TRANSLATION
CONSTANT defaultInitValue
VARIABLES pc, tx, inh, mc, hand, sup, gains, trash, deck, tav, aside, recs, 
          coins, acts, plays, evs, log, open, offer, tape, cur, rec, root, 
          div, snap, stack

(* define statement *)
Alive(c, r) == recs[c][r].alive


CmdLegal(c, k) ==
    {p \in Piles : sup[c][p] > 0
                   /\ "Action" \in TypesNow(p)
                   /\ "Command" \notin TypesNow(p)
                   /\ "Duration" \notin TypesNow(p)
                   /\ IF k = "BoM" THEN Lt(Cost(p), Cost("BoM")) ELSE Le(Cost(p), Coins(5))}


CmdOffered(c, k) ==
    CASE Variant = "engineFilters" ->
           IF k = "BoM"
           THEN {p \in Piles : sup[c][p] > 0 /\ "Action" \in Types(p)
                               /\ "Command" \notin Types(p) /\ Lt(Cost(p), Cost("BoM"))}
           ELSE {p \in Piles : sup[c][p] > 0 /\ "Action" \in Types(p) /\ Le(Cost(p), Coins(5))}
      [] Variant = "noCommandRestriction" ->
           {p \in Piles : sup[c][p] > 0 /\ "Action" \in TypesNow(p) /\ "Duration" \notin TypesNow(p)
                          /\ IF k = "BoM" THEN Lt(Cost(p), Cost("BoM")) ELSE Le(Cost(p), Coins(5))}
      [] OTHER -> CmdLegal(c, k)

OrNone(S) == IF S = {} THEN {"none"} ELSE S


TRLegal(c) == {k \in Kinds : hand[c][k] > 0 /\ "Action" \in TypesNow(k)} \cup {"none"}


ArmLegal(c) == OrNone({p \in Piles : sup[c][p] > 0 /\ Le(Cost(p), Coins(4))})


ActLegal(c) ==
    IF acts[c] > 0
    THEN {k \in Kinds : hand[c][k] > 0 /\ "Action" \in TypesNow(k)} \cup {"end"}
    ELSE {"end"}



WayLegal(k, this) ==
    IF MouseInGame /\ "Action" \in TypesNow(k) /\ this # Aside("mouse")
    THEN {"way", "own"} ELSE {"own"}
WayOffered(k, this) ==
    IF Variant = "wayOnMouseCard"
    THEN IF MouseInGame /\ "Action" \in TypesNow(k) THEN {"way", "own"} ELSE {"own"}
    ELSE WayLegal(k, this)


RCLegal(c, this) ==
    IF tav[c] > 0 /\ this.z = "inplay" /\ Alive(c, this.r) /\ "Action" \in TypesNow(recs[c][this.r].k)
    THEN {"call", "no"} ELSE {"no"}
RCOffered(c, this, host) ==
    IF Variant = "rcOnHost"
    THEN IF tav[c] > 0 /\ Alive(c, host) /\ "Action" \in TypesNow(recs[c][host].k)
         THEN {"call", "no"} ELSE {"no"}
    ELSE RCLegal(c, this)


ThisFor(src, host) == IF Variant = "thisIsHost" THEN InPlay(host) ELSE src


CanMove(c, this) ==
    \/ this.z = "inplay" /\ Alive(c, this.r)
    \/ Variant = "inPlaceMoves" /\ this.z = "supply" /\ sup[c][this.p] > 0
    \/ Variant = "inPlaceMoves" /\ this.z = "aside" /\ aside[c][this.p]


TRKeeps(this, host) == IF Variant = "hostNotKept" /\ this.z # "inplay" THEN {} ELSE {host}




Choose(c, d, k, S) ==
    IF ~Twin THEN S
    ELSE IF ~rec[c]
         THEN CASE d = "way" -> (IF k = "Vil" THEN {"way"} ELSE {"own"}) \cap S
                [] d = "cmd" -> {tx} \cap S
                [] OTHER     -> {"no", "none", "own"} \cap S
    ELSE IF root[c] /\ d = "way" THEN {"own"} \cap S
    ELSE IF c = 1 THEN S
    ELSE IF cur[c] < Len(tape) /\ tape[cur[c] + 1] \in S
         THEN {tape[cur[c] + 1]} ELSE {"DIVERGE"}

Recorded(c, d) == Twin /\ rec[c] /\ ~(root[c] /\ d = "way")






Top(s) == IF s = <<>> THEN 0 ELSE s[Len(s)]
Front(s) == SubSeq(s, 1, Len(s) - 1)
Resolved(c) == LET o == Front(open[c]) IN IF o # <<>> /\ log[c][Top(o)].call THEN Front(o) ELSE o
Ents(c) == 1..Len(log[c])


Recs(c) == 1..Len(recs[c])
Durs(c) == {r \in Recs(c) : Alive(c, r) /\ recs[c][r].stay}

Kept1(c) == Durs(c) \cup {q \in Recs(c) : Alive(c, q) /\ \E r \in Durs(c) : q \in recs[c][r].keeps}
MechStay(c) ==
    IF Variant = "keepsTransitive"
    THEN Kept1(c) \cup {q \in Recs(c) : Alive(c, q) /\ \E r \in Kept1(c) : q \in recs[c][r].keeps}
    ELSE Kept1(c)




SrcDur(c) == {r \in Recs(c) : Alive(c, r) /\ "Duration" \in Types(recs[c][r].k)
                            /\ \E i \in Ents(c) : log[c][i].card = InPlay(r) /\ log[c][i].own}
Holder(c, i) ==
    IF log[c][i].card.z = "inplay" THEN log[c][i].card.r
    ELSE IF log[c][i].by > 0 /\ log[c][log[c][i].by].card.z = "inplay"
         THEN log[c][log[c][i].by].card.r ELSE 0
SourceStay(c) ==
    SrcDur(c) \cup {q \in Recs(c) : Alive(c, q) /\ \E j \in Ents(c) :
                      /\ log[c][j].by > 0 /\ log[c][j].card.z = "inplay"
                      /\ log[c][j].card.r \in SrcDur(c)
                      /\ Holder(c, log[c][j].by) = q}




NormK(c, r) == IF r = 1 THEN "HOST" ELSE recs[c][r].k
NormT(t) == IF t.z \in {"supply", "aside"} THEN [z |-> "notinplay", r |-> 0]
            ELSE [z |-> t.z, r |-> t.r]
Proj(c) ==
    [coins |-> coins[c], acts |-> acts[c], plays |-> Tail(plays[c]), hand |-> hand[c],
     sup |-> sup[c], gains |-> gains[c], trash |-> trash[c], deck |-> deck[c], tav |-> tav[c],
     aside |-> aside[c],
     evs |-> [i \in 1..Len(evs[c]) |->
                [e |-> evs[c][i].e, this |-> NormT(evs[c][i].this), moved |-> evs[c][i].moved,
                 n1 |-> evs[c][i].n1, n2 |-> evs[c][i].n2]],
     live |-> [q \in Kinds \cup {"HOST"} |-> Cardinality({r \in Recs(c) : Alive(c, r) /\ NormK(c, r) = q})],
     stay |-> {NormK(c, r) : r \in MechStay(c)}]

VARIABLES k, this, of, host, become, x, r2, n, y

vars == << pc, tx, inh, mc, hand, sup, gains, trash, deck, tav, aside, recs, 
           coins, acts, plays, evs, log, open, offer, tape, cur, rec, root, 
           div, snap, stack, k, this, of, host, become, x, r2, n, y >>

ProcSet == (Copies)

Init == (* Global variables *)
        /\ tx \in TwinXs
        /\ inh \in (IF Twin THEN {tx} ELSE InhChoices)
        /\ mc \in (IF Twin THEN {tx} ELSE MouseChoices)
        /\ hand = Hand0
        /\ sup = [c \in Copies |-> [p \in Piles |-> PileSize]]
        /\ gains = [c \in Copies |-> [p \in Piles |-> 0]]
        /\ trash = [c \in Copies |-> <<>>]
        /\ deck = [c \in Copies |-> <<>>]
        /\ tav = [c \in Copies |-> Tavern0]
        /\ aside = [c \in Copies |-> [a \in {"inh", "mouse"} |-> TRUE]]
        /\ recs = [c \in Copies |-> <<>>]
        /\ coins = [c \in Copies |-> 0]
        /\ acts = [c \in Copies |-> Actions0]
        /\ plays = [c \in Copies |-> <<>>]
        /\ evs = [c \in Copies |-> <<>>]
        /\ log = [c \in Copies |-> <<>>]
        /\ open = [c \in Copies |-> <<>>]
        /\ offer = [c \in Copies |-> NoOffer]
        /\ tape = <<>>
        /\ cur = [c \in Copies |-> 0]
        /\ rec = [c \in Copies |-> FALSE]
        /\ root = [c \in Copies |-> FALSE]
        /\ div = [c \in Copies |-> FALSE]
        /\ snap = [c \in Copies |-> NoSnap]
        (* Procedure Play *)
        /\ k = [ self \in ProcSet |-> defaultInitValue]
        /\ this = [ self \in ProcSet |-> defaultInitValue]
        /\ of = [ self \in ProcSet |-> defaultInitValue]
        /\ host = [ self \in ProcSet |-> defaultInitValue]
        /\ become = [ self \in ProcSet |-> defaultInitValue]
        /\ x = [ self \in ProcSet |-> "none"]
        /\ r2 = [ self \in ProcSet |-> 0]
        /\ n = [ self \in ProcSet |-> 0]
        (* Process pl *)
        /\ y = [self \in Copies |-> "none"]
        /\ stack = [self \in ProcSet |-> << >>]
        /\ pc = [self \in ProcSet |-> "Start"]

PCount(self) == /\ pc[self] = "PCount"
                /\ IF ~become[self] /\ (Variant # "countOnce" \/ this[self].z = "inplay")
                      THEN /\ plays' = [plays EXCEPT ![self] = Append(plays[self], k[self])]
                      ELSE /\ TRUE
                           /\ plays' = plays
                /\ pc' = [pc EXCEPT ![self] = "PWay"]
                /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                tav, aside, recs, coins, acts, evs, log, open, 
                                offer, tape, cur, rec, root, div, snap, stack, 
                                k, this, of, host, become, x, r2, n, y >>

PWay(self) == /\ pc[self] = "PWay"
              /\ IF become[self]
                    THEN /\ x' = [x EXCEPT ![self] = "own"]
                         /\ UNCHANGED << offer, tape, cur, div >>
                    ELSE /\ LET S == WayOffered(k[self], this[self]) IN
                              \E w \in Choose(self, "way", k[self], S):
                                /\ offer' = [offer EXCEPT ![self] = [d |-> "way", set |-> S, legal |-> WayLegal(k[self], this[self])]]
                                /\ x' = [x EXCEPT ![self] = w]
                                /\ IF Recorded(self, "way")
                                      THEN /\ IF self = 1
                                                 THEN /\ tape' = Append(tape, w)
                                                      /\ cur' = cur
                                                 ELSE /\ cur' = [cur EXCEPT ![self] = cur[self] + 1]
                                                      /\ tape' = tape
                                      ELSE /\ TRUE
                                           /\ UNCHANGED << tape, cur >>
                                /\ div' = [div EXCEPT ![self] = div[self] \/ w = "DIVERGE"]
              /\ pc' = [pc EXCEPT ![self] = "PWayGo"]
              /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                              aside, recs, coins, acts, plays, evs, log, open, 
                              rec, root, snap, stack, k, this, of, host, 
                              become, r2, n, y >>

PWayGo(self) == /\ pc[self] = "PWayGo"
                /\ IF ~become[self]
                      THEN /\ log' = [log EXCEPT ![self] = Append(log[self], [k |-> k[self], card |-> of[self], by |-> Top(open[self]), own |-> x[self] # "way", call |-> FALSE])]
                           /\ open' = [open EXCEPT ![self] = Append(open[self], Len(log'[self]))]
                      ELSE /\ TRUE
                           /\ UNCHANGED << log, open >>
                /\ IF Variant = "durWayStays" /\ x[self] = "way" /\ k[self] = "Dur" /\ this[self].z = "inplay"
                      THEN /\ recs' = [recs EXCEPT ![self][this[self].r].stay = TRUE]
                      ELSE /\ TRUE
                           /\ recs' = recs
                /\ root' = [root EXCEPT ![self] = (x[self] = "way" /\ Twin /\ ~rec[self])]
                /\ rec' = [rec EXCEPT ![self] = rec[self] \/ (x[self] = "way" /\ Twin)]
                /\ IF x[self] = "way"
                      THEN /\ /\ become' = [become EXCEPT ![self] = FALSE]
                              /\ host' = [host EXCEPT ![self] = host[self]]
                              /\ k' = [k EXCEPT ![self] = mc]
                              /\ of' = [of EXCEPT ![self] = Aside("mouse")]
                              /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                       pc        |->  "PRC",
                                                                       x         |->  x[self],
                                                                       r2        |->  r2[self],
                                                                       n         |->  n[self],
                                                                       k         |->  k[self],
                                                                       this      |->  this[self],
                                                                       of        |->  of[self],
                                                                       host      |->  host[self],
                                                                       become    |->  become[self] ] >>
                                                                   \o stack[self]]
                              /\ this' = [this EXCEPT ![self] = Aside("mouse")]
                           /\ x' = [x EXCEPT ![self] = "none"]
                           /\ r2' = [r2 EXCEPT ![self] = 0]
                           /\ n' = [n EXCEPT ![self] = 0]
                           /\ pc' = [pc EXCEPT ![self] = "PCount"]
                      ELSE /\ IF k[self] \in {"BoM", "Ovl"}
                                 THEN /\ pc' = [pc EXCEPT ![self] = "PCmd"]
                                 ELSE /\ IF k[self] = "Est"
                                            THEN /\ pc' = [pc EXCEPT ![self] = "PEst"]
                                            ELSE /\ IF k[self] = "TR"
                                                       THEN /\ pc' = [pc EXCEPT ![self] = "PTR"]
                                                       ELSE /\ IF k[self] = "Arm"
                                                                  THEN /\ pc' = [pc EXCEPT ![self] = "PArm"]
                                                                  ELSE /\ pc' = [pc EXCEPT ![self] = "PSimple"]
                           /\ UNCHANGED << stack, k, this, of, host, become, x, 
                                           r2, n >>
                /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                tav, aside, coins, acts, plays, evs, offer, 
                                tape, cur, div, snap, y >>

PCmd(self) == /\ pc[self] = "PCmd"
              /\ LET S == OrNone(CmdOffered(self, k[self])) IN
                   \E w \in Choose(self, "cmd", k[self], S):
                     /\ offer' = [offer EXCEPT ![self] = [d |-> k[self], set |-> S, legal |-> OrNone(CmdLegal(self, k[self]))]]
                     /\ x' = [x EXCEPT ![self] = w]
                     /\ IF Recorded(self, "cmd")
                           THEN /\ IF self = 1
                                      THEN /\ tape' = Append(tape, w)
                                           /\ cur' = cur
                                      ELSE /\ cur' = [cur EXCEPT ![self] = cur[self] + 1]
                                           /\ tape' = tape
                           ELSE /\ TRUE
                                /\ UNCHANGED << tape, cur >>
                     /\ div' = [div EXCEPT ![self] = div[self] \/ w = "DIVERGE"]
                     /\ IF Variant = "chargePile" /\ w \in Piles
                           THEN /\ sup' = [sup EXCEPT ![self][w] = sup[self][w] - 1]
                           ELSE /\ TRUE
                                /\ sup' = sup
              /\ pc' = [pc EXCEPT ![self] = "PCmdGo"]
              /\ UNCHANGED << tx, inh, mc, hand, gains, trash, deck, tav, 
                              aside, recs, coins, acts, plays, evs, log, open, 
                              rec, root, snap, stack, k, this, of, host, 
                              become, r2, n, y >>

PCmdGo(self) == /\ pc[self] = "PCmdGo"
                /\ IF x[self] \notin Piles
                      THEN /\ pc' = [pc EXCEPT ![self] = "PRC"]
                           /\ UNCHANGED << rec, root, stack, k, this, of, host, 
                                           become, x, r2, n >>
                      ELSE /\ IF Variant = "overlordBecomes" /\ k[self] = "Ovl"
                                 THEN /\ rec' = [rec EXCEPT ![self] = Twin \/ rec[self]]
                                      /\ /\ become' = [become EXCEPT ![self] = TRUE]
                                         /\ host' = [host EXCEPT ![self] = host[self]]
                                         /\ k' = [k EXCEPT ![self] = x[self]]
                                         /\ of' = [of EXCEPT ![self] = InPlay(host[self])]
                                         /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                                  pc        |->  "PRC",
                                                                                  x         |->  x[self],
                                                                                  r2        |->  r2[self],
                                                                                  n         |->  n[self],
                                                                                  k         |->  k[self],
                                                                                  this      |->  this[self],
                                                                                  of        |->  of[self],
                                                                                  host      |->  host[self],
                                                                                  become    |->  become[self] ] >>
                                                                              \o stack[self]]
                                         /\ this' = [this EXCEPT ![self] = InPlay(host[self])]
                                      /\ x' = [x EXCEPT ![self] = "none"]
                                      /\ r2' = [r2 EXCEPT ![self] = 0]
                                      /\ n' = [n EXCEPT ![self] = 0]
                                      /\ pc' = [pc EXCEPT ![self] = "PCount"]
                                      /\ root' = root
                                 ELSE /\ root' = [root EXCEPT ![self] = Twin /\ ~rec[self]]
                                      /\ rec' = [rec EXCEPT ![self] = Twin \/ rec[self]]
                                      /\ /\ become' = [become EXCEPT ![self] = FALSE]
                                         /\ host' = [host EXCEPT ![self] = host[self]]
                                         /\ k' = [k EXCEPT ![self] = x[self]]
                                         /\ of' = [of EXCEPT ![self] = InSupply(x[self])]
                                         /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                                  pc        |->  "PRC",
                                                                                  x         |->  x[self],
                                                                                  r2        |->  r2[self],
                                                                                  n         |->  n[self],
                                                                                  k         |->  k[self],
                                                                                  this      |->  this[self],
                                                                                  of        |->  of[self],
                                                                                  host      |->  host[self],
                                                                                  become    |->  become[self] ] >>
                                                                              \o stack[self]]
                                         /\ this' = [this EXCEPT ![self] = ThisFor(InSupply(x[self]), host[self])]
                                      /\ x' = [x EXCEPT ![self] = "none"]
                                      /\ r2' = [r2 EXCEPT ![self] = 0]
                                      /\ n' = [n EXCEPT ![self] = 0]
                                      /\ pc' = [pc EXCEPT ![self] = "PCount"]
                /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                tav, aside, recs, coins, acts, plays, evs, log, 
                                open, offer, tape, cur, div, snap, y >>

PEst(self) == /\ pc[self] = "PEst"
              /\ IF Variant = "estateOldRule"
                    THEN /\ rec' = [rec EXCEPT ![self] = Twin \/ rec[self]]
                         /\ /\ become' = [become EXCEPT ![self] = TRUE]
                            /\ host' = [host EXCEPT ![self] = host[self]]
                            /\ k' = [k EXCEPT ![self] = inh]
                            /\ of' = [of EXCEPT ![self] = InPlay(host[self])]
                            /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                     pc        |->  "PRC",
                                                                     x         |->  x[self],
                                                                     r2        |->  r2[self],
                                                                     n         |->  n[self],
                                                                     k         |->  k[self],
                                                                     this      |->  this[self],
                                                                     of        |->  of[self],
                                                                     host      |->  host[self],
                                                                     become    |->  become[self] ] >>
                                                                 \o stack[self]]
                            /\ this' = [this EXCEPT ![self] = InPlay(host[self])]
                         /\ x' = [x EXCEPT ![self] = "none"]
                         /\ r2' = [r2 EXCEPT ![self] = 0]
                         /\ n' = [n EXCEPT ![self] = 0]
                         /\ pc' = [pc EXCEPT ![self] = "PCount"]
                         /\ root' = root
                    ELSE /\ root' = [root EXCEPT ![self] = Twin /\ ~rec[self]]
                         /\ rec' = [rec EXCEPT ![self] = Twin \/ rec[self]]
                         /\ /\ become' = [become EXCEPT ![self] = FALSE]
                            /\ host' = [host EXCEPT ![self] = host[self]]
                            /\ k' = [k EXCEPT ![self] = inh]
                            /\ of' = [of EXCEPT ![self] = Aside("inh")]
                            /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                     pc        |->  "PRC",
                                                                     x         |->  x[self],
                                                                     r2        |->  r2[self],
                                                                     n         |->  n[self],
                                                                     k         |->  k[self],
                                                                     this      |->  this[self],
                                                                     of        |->  of[self],
                                                                     host      |->  host[self],
                                                                     become    |->  become[self] ] >>
                                                                 \o stack[self]]
                            /\ this' = [this EXCEPT ![self] = ThisFor(Aside("inh"), host[self])]
                         /\ x' = [x EXCEPT ![self] = "none"]
                         /\ r2' = [r2 EXCEPT ![self] = 0]
                         /\ n' = [n EXCEPT ![self] = 0]
                         /\ pc' = [pc EXCEPT ![self] = "PCount"]
              /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                              aside, recs, coins, acts, plays, evs, log, open, 
                              offer, tape, cur, div, snap, y >>

PTR(self) == /\ pc[self] = "PTR"
             /\ LET S == TRLegal(self) IN
                  \E w \in Choose(self, "tr", k[self], S):
                    /\ offer' = [offer EXCEPT ![self] = [d |-> "tr", set |-> S, legal |-> S]]
                    /\ x' = [x EXCEPT ![self] = w]
                    /\ IF Recorded(self, "tr")
                          THEN /\ IF self = 1
                                     THEN /\ tape' = Append(tape, w)
                                          /\ cur' = cur
                                     ELSE /\ cur' = [cur EXCEPT ![self] = cur[self] + 1]
                                          /\ tape' = tape
                          ELSE /\ TRUE
                               /\ UNCHANGED << tape, cur >>
                    /\ div' = [div EXCEPT ![self] = div[self] \/ w = "DIVERGE"]
             /\ pc' = [pc EXCEPT ![self] = "PTRIn"]
             /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                             aside, recs, coins, acts, plays, evs, log, open, 
                             rec, root, snap, stack, k, this, of, host, become, 
                             r2, n, y >>

PTRIn(self) == /\ pc[self] = "PTRIn"
               /\ IF x[self] \notin Kinds
                     THEN /\ pc' = [pc EXCEPT ![self] = "PRC"]
                          /\ UNCHANGED << hand, recs, r2, n >>
                     ELSE /\ hand' = [hand EXCEPT ![self][x[self]] = hand[self][x[self]] - 1]
                          /\ recs' = [recs EXCEPT ![self] = Append(recs[self], [NewRec(x[self]) EXCEPT !.keeps = TRKeeps(this[self], host[self])])]
                          /\ r2' = [r2 EXCEPT ![self] = Len(recs'[self])]
                          /\ n' = [n EXCEPT ![self] = 2]
                          /\ pc' = [pc EXCEPT ![self] = "PTRPlay"]
               /\ UNCHANGED << tx, inh, mc, sup, gains, trash, deck, tav, 
                               aside, coins, acts, plays, evs, log, open, 
                               offer, tape, cur, rec, root, div, snap, stack, 
                               k, this, of, host, become, x, y >>

PTRPlay(self) == /\ pc[self] = "PTRPlay"
                 /\ IF n[self] > 0 /\ ~(Variant = "skipAfterEmpty" /\ n[self] = 1 /\ x[self] \in {"BoM", "Ovl"} /\ \E p \in Piles : sup[self][p] = 0)
                       THEN /\ n' = [n EXCEPT ![self] = n[self] - 1]
                            /\ pc' = [pc EXCEPT ![self] = "PTRCall"]
                       ELSE /\ pc' = [pc EXCEPT ![self] = "PRC"]
                            /\ n' = n
                 /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                 tav, aside, recs, coins, acts, plays, evs, 
                                 log, open, offer, tape, cur, rec, root, div, 
                                 snap, stack, k, this, of, host, become, x, r2, 
                                 y >>

PTRCall(self) == /\ pc[self] = "PTRCall"
                 /\ /\ become' = [become EXCEPT ![self] = FALSE]
                    /\ host' = [host EXCEPT ![self] = r2[self]]
                    /\ k' = [k EXCEPT ![self] = x[self]]
                    /\ of' = [of EXCEPT ![self] = InPlay(r2[self])]
                    /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                             pc        |->  "PTRPlay",
                                                             x         |->  x[self],
                                                             r2        |->  r2[self],
                                                             n         |->  n[self],
                                                             k         |->  k[self],
                                                             this      |->  this[self],
                                                             of        |->  of[self],
                                                             host      |->  host[self],
                                                             become    |->  become[self] ] >>
                                                         \o stack[self]]
                    /\ this' = [this EXCEPT ![self] = InPlay(r2[self])]
                 /\ x' = [x EXCEPT ![self] = "none"]
                 /\ r2' = [r2 EXCEPT ![self] = 0]
                 /\ n' = [n EXCEPT ![self] = 0]
                 /\ pc' = [pc EXCEPT ![self] = "PCount"]
                 /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                 tav, aside, recs, coins, acts, plays, evs, 
                                 log, open, offer, tape, cur, rec, root, div, 
                                 snap, y >>

PArm(self) == /\ pc[self] = "PArm"
              /\ LET S == ArmLegal(self) IN
                   \E w \in Choose(self, "arm", k[self], S):
                     /\ offer' = [offer EXCEPT ![self] = [d |-> "arm", set |-> S, legal |-> S]]
                     /\ IF Recorded(self, "arm")
                           THEN /\ IF self = 1
                                      THEN /\ tape' = Append(tape, w)
                                           /\ cur' = cur
                                      ELSE /\ cur' = [cur EXCEPT ![self] = cur[self] + 1]
                                           /\ tape' = tape
                           ELSE /\ TRUE
                                /\ UNCHANGED << tape, cur >>
                     /\ div' = [div EXCEPT ![self] = div[self] \/ w = "DIVERGE"]
                     /\ IF w \in Piles
                           THEN /\ sup' = [sup EXCEPT ![self][w] = sup[self][w] - 1]
                                /\ gains' = [gains EXCEPT ![self][w] = gains[self][w] + 1]
                                /\ deck' = [deck EXCEPT ![self] = Append(deck[self], w)]
                           ELSE /\ TRUE
                                /\ UNCHANGED << sup, gains, deck >>
              /\ pc' = [pc EXCEPT ![self] = "PRC"]
              /\ UNCHANGED << tx, inh, mc, hand, trash, tav, aside, recs, 
                              coins, acts, plays, evs, log, open, rec, root, 
                              snap, stack, k, this, of, host, become, x, r2, n, 
                              y >>

PSimple(self) == /\ pc[self] = "PSimple"
                 /\ IF k[self] = "Vil"
                       THEN /\ acts' = [acts EXCEPT ![self] = acts[self] + 2]
                            /\ IF Variant = "hostStays" /\ this[self].z # "inplay"
                                  THEN /\ recs' = [recs EXCEPT ![self][host[self]].stay = TRUE]
                                  ELSE /\ TRUE
                                       /\ recs' = recs
                            /\ UNCHANGED << sup, trash, tav, aside, coins, evs >>
                       ELSE /\ IF k[self] = "Dur"
                                  THEN /\ coins' = [coins EXCEPT ![self] = coins[self] + 1]
                                       /\ IF this[self].z = "inplay"
                                             THEN /\ recs' = [recs EXCEPT ![self][this[self].r].stay = TRUE]
                                             ELSE /\ recs' = [recs EXCEPT ![self][host[self]].stay = TRUE]
                                       /\ UNCHANGED << sup, trash, tav, aside, 
                                                       acts, evs >>
                                  ELSE /\ IF k[self] = "Cns"
                                             THEN /\ coins' = [coins EXCEPT ![self] = coins[self] + 2]
                                                  /\ evs' = [evs EXCEPT ![self] =          Append(evs[self],
                                                                                  [e |-> "read", this |-> this[self], of |-> of[self], moved |-> FALSE,
                                                                                   n1 |-> Len(plays[self]),
                                                                                   n2 |-> Cardinality({r \in Recs(self) : Alive(self, r) /\ "Action" \in TypesNow(recs[self][r].k)})])]
                                                  /\ UNCHANGED << sup, trash, 
                                                                  tav, aside, 
                                                                  recs, acts >>
                                             ELSE /\ IF k[self] \in {"Exp", "RC"}
                                                        THEN /\ acts' = [acts EXCEPT ![self] = acts[self] + 1]
                                                             /\ LET m == CanMove(self, this[self]) IN
                                                                  LET mk == IF this[self].z = "inplay" THEN recs[self][this[self].r].k ELSE k[self] IN
                                                                    /\ recs' = [recs EXCEPT ![self] = IF m /\ this[self].z = "inplay"
                                                                                                      THEN [recs[self] EXCEPT ![this[self].r].alive = FALSE] ELSE recs[self]]
                                                                    /\ sup' = [sup EXCEPT ![self] = IF m /\ this[self].z = "supply"
                                                                                                    THEN [sup[self] EXCEPT ![this[self].p] = @ - 1] ELSE sup[self]]
                                                                    /\ aside' = [aside EXCEPT ![self] = IF m /\ this[self].z = "aside"
                                                                                                        THEN [aside[self] EXCEPT ![this[self].p] = FALSE] ELSE aside[self]]
                                                                    /\ trash' = [trash EXCEPT ![self] = IF m /\ k[self] = "Exp" THEN Append(trash[self], mk) ELSE trash[self]]
                                                                    /\ coins' = [coins EXCEPT ![self] = IF m /\ k[self] = "Exp" THEN coins[self] + 2 ELSE coins[self]]
                                                                    /\ tav' = [tav EXCEPT ![self] = IF m /\ k[self] = "RC" THEN tav[self] + 1 ELSE tav[self]]
                                                                    /\ evs' = [evs EXCEPT ![self] =          Append(evs[self],
                                                                                                    [e |-> "move", this |-> this[self], of |-> of[self], moved |-> m, n1 |-> 0, n2 |-> 0])]
                                                        ELSE /\ TRUE
                                                             /\ UNCHANGED << sup, 
                                                                             trash, 
                                                                             tav, 
                                                                             aside, 
                                                                             recs, 
                                                                             coins, 
                                                                             acts, 
                                                                             evs >>
                 /\ pc' = [pc EXCEPT ![self] = "PRC"]
                 /\ UNCHANGED << tx, inh, mc, hand, gains, deck, plays, log, 
                                 open, offer, tape, cur, rec, root, div, snap, 
                                 stack, k, this, of, host, become, x, r2, n, y >>

PRC(self) == /\ pc[self] = "PRC"
             /\ IF ~become[self]
                   THEN /\ open' = [open EXCEPT ![self] = Resolved(self)]
                   ELSE /\ TRUE
                        /\ open' = open
             /\ IF Twin /\ rec[self] /\ this[self] = InPlay(1)
                   THEN /\ snap' = [snap EXCEPT ![self] = Proj(self)]
                        /\ div' = [div EXCEPT ![self] = div[self] \/ (self # 1 /\ cur[self] # Len(tape))]
                        /\ rec' = [rec EXCEPT ![self] = FALSE]
                   ELSE /\ TRUE
                        /\ UNCHANGED << rec, div, snap >>
             /\ pc' = [pc EXCEPT ![self] = "PRCWin"]
             /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                             aside, recs, coins, acts, plays, evs, log, offer, 
                             tape, cur, root, stack, k, this, of, host, become, 
                             x, r2, n, y >>

PRCWin(self) == /\ pc[self] = "PRCWin"
                /\ LET S == RCOffered(self, this[self], host[self]) IN
                     \E w \in Choose(self, "rc", k[self], S):
                       /\ offer' = [offer EXCEPT ![self] = [d |-> "rc", set |-> S, legal |-> RCLegal(self, this[self])]]
                       /\ x' = [x EXCEPT ![self] = w]
                       /\ IF Recorded(self, "rc")
                             THEN /\ IF self = 1
                                        THEN /\ tape' = Append(tape, w)
                                             /\ cur' = cur
                                        ELSE /\ cur' = [cur EXCEPT ![self] = cur[self] + 1]
                                             /\ tape' = tape
                             ELSE /\ TRUE
                                  /\ UNCHANGED << tape, cur >>
                       /\ div' = [div EXCEPT ![self] = div[self] \/ w = "DIVERGE"]
                /\ pc' = [pc EXCEPT ![self] = "PRCGo"]
                /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                tav, aside, recs, coins, acts, plays, evs, log, 
                                open, rec, root, snap, stack, k, this, of, 
                                host, become, r2, n, y >>

PRCGo(self) == /\ pc[self] = "PRCGo"
               /\ IF x[self] = "call"
                     THEN /\ r2' = [r2 EXCEPT ![self] = IF this[self].z = "inplay" THEN this[self].r ELSE host[self]]
                          /\ pc' = [pc EXCEPT ![self] = "PRCCall"]
                          /\ UNCHANGED << stack, k, this, of, host, become, x, 
                                          n >>
                     ELSE /\ pc' = [pc EXCEPT ![self] = Head(stack[self]).pc]
                          /\ x' = [x EXCEPT ![self] = Head(stack[self]).x]
                          /\ r2' = [r2 EXCEPT ![self] = Head(stack[self]).r2]
                          /\ n' = [n EXCEPT ![self] = Head(stack[self]).n]
                          /\ k' = [k EXCEPT ![self] = Head(stack[self]).k]
                          /\ this' = [this EXCEPT ![self] = Head(stack[self]).this]
                          /\ of' = [of EXCEPT ![self] = Head(stack[self]).of]
                          /\ host' = [host EXCEPT ![self] = Head(stack[self]).host]
                          /\ become' = [become EXCEPT ![self] = Head(stack[self]).become]
                          /\ stack' = [stack EXCEPT ![self] = Tail(stack[self])]
               /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                               aside, recs, coins, acts, plays, evs, log, open, 
                               offer, tape, cur, rec, root, div, snap, y >>

PRCCall(self) == /\ pc[self] = "PRCCall"
                 /\ tav' = [tav EXCEPT ![self] = tav[self] - 1]
                 /\ recs' = [recs EXCEPT ![self] = Append([recs[self] EXCEPT ![r2[self]].keeps = @ \cup {Len(recs[self]) + 1}], NewRec("RC"))]
                 /\ log' = [log EXCEPT ![self] = Append(log[self], [k |-> "RC", card |-> InPlay(Len(recs'[self])), by |-> 0, own |-> FALSE, call |-> TRUE])]
                 /\ open' = [open EXCEPT ![self] = Append(open[self], Len(log'[self]))]
                 /\ /\ become' = [become EXCEPT ![self] = FALSE]
                    /\ host' = [host EXCEPT ![self] = r2[self]]
                    /\ k' = [k EXCEPT ![self] = recs'[self][r2[self]].k]
                    /\ of' = [of EXCEPT ![self] = InPlay(r2[self])]
                    /\ this' = [this EXCEPT ![self] = InPlay(r2[self])]
                 /\ x' = [x EXCEPT ![self] = "none"]
                 /\ r2' = [r2 EXCEPT ![self] = 0]
                 /\ n' = [n EXCEPT ![self] = 0]
                 /\ pc' = [pc EXCEPT ![self] = "PCount"]
                 /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, 
                                 aside, coins, acts, plays, evs, offer, tape, 
                                 cur, rec, root, div, snap, stack, y >>

Play(self) == PCount(self) \/ PWay(self) \/ PWayGo(self) \/ PCmd(self)
                 \/ PCmdGo(self) \/ PEst(self) \/ PTR(self) \/ PTRIn(self)
                 \/ PTRPlay(self) \/ PTRCall(self) \/ PArm(self)
                 \/ PSimple(self) \/ PRC(self) \/ PRCWin(self)
                 \/ PRCGo(self) \/ PRCCall(self)

Start(self) == /\ pc[self] = "Start"
               /\ ~Twin \/ self = 1 \/ pc[1] = "Done"
               /\ IF Twin
                     THEN /\ hand' = [hand EXCEPT ![self][TwinHost[self]] = hand[self][TwinHost[self]] - 1]
                          /\ acts' = [acts EXCEPT ![self] = acts[self] - 1]
                          /\ recs' = [recs EXCEPT ![self] = Append(recs[self], NewRec(TwinHost[self]))]
                          /\ /\ become' = [become EXCEPT ![self] = FALSE]
                             /\ host' = [host EXCEPT ![self] = 1]
                             /\ k' = [k EXCEPT ![self] = TwinHost[self]]
                             /\ of' = [of EXCEPT ![self] = InPlay(1)]
                             /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                      pc        |->  "Fin",
                                                                      x         |->  x[self],
                                                                      r2        |->  r2[self],
                                                                      n         |->  n[self],
                                                                      k         |->  k[self],
                                                                      this      |->  this[self],
                                                                      of        |->  of[self],
                                                                      host      |->  host[self],
                                                                      become    |->  become[self] ] >>
                                                                  \o stack[self]]
                             /\ this' = [this EXCEPT ![self] = InPlay(1)]
                          /\ x' = [x EXCEPT ![self] = "none"]
                          /\ r2' = [r2 EXCEPT ![self] = 0]
                          /\ n' = [n EXCEPT ![self] = 0]
                          /\ pc' = [pc EXCEPT ![self] = "PCount"]
                     ELSE /\ pc' = [pc EXCEPT ![self] = "Act"]
                          /\ UNCHANGED << hand, recs, acts, stack, k, this, of, 
                                          host, become, x, r2, n >>
               /\ UNCHANGED << tx, inh, mc, sup, gains, trash, deck, tav, 
                               aside, coins, plays, evs, log, open, offer, 
                               tape, cur, rec, root, div, snap, y >>

Act(self) == /\ pc[self] = "Act"
             /\ LET S == ActLegal(self) IN
                  \E w \in S:
                    /\ offer' = [offer EXCEPT ![self] = [d |-> "act", set |-> S, legal |-> S]]
                    /\ y' = [y EXCEPT ![self] = w]
             /\ pc' = [pc EXCEPT ![self] = "ActGo"]
             /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                             aside, recs, coins, acts, plays, evs, log, open, 
                             tape, cur, rec, root, div, snap, stack, k, this, 
                             of, host, become, x, r2, n >>

ActGo(self) == /\ pc[self] = "ActGo"
               /\ IF y[self] = "end"
                     THEN /\ pc' = [pc EXCEPT ![self] = "Fin"]
                          /\ UNCHANGED << hand, recs, acts, stack, k, this, of, 
                                          host, become, x, r2, n >>
                     ELSE /\ hand' = [hand EXCEPT ![self][y[self]] = hand[self][y[self]] - 1]
                          /\ acts' = [acts EXCEPT ![self] = acts[self] - 1]
                          /\ recs' = [recs EXCEPT ![self] = Append(recs[self], NewRec(y[self]))]
                          /\ /\ become' = [become EXCEPT ![self] = FALSE]
                             /\ host' = [host EXCEPT ![self] = Len(recs'[self])]
                             /\ k' = [k EXCEPT ![self] = y[self]]
                             /\ of' = [of EXCEPT ![self] = InPlay(Len(recs'[self]))]
                             /\ stack' = [stack EXCEPT ![self] = << [ procedure |->  "Play",
                                                                      pc        |->  "Act",
                                                                      x         |->  x[self],
                                                                      r2        |->  r2[self],
                                                                      n         |->  n[self],
                                                                      k         |->  k[self],
                                                                      this      |->  this[self],
                                                                      of        |->  of[self],
                                                                      host      |->  host[self],
                                                                      become    |->  become[self] ] >>
                                                                  \o stack[self]]
                             /\ this' = [this EXCEPT ![self] = InPlay(Len(recs'[self]))]
                          /\ x' = [x EXCEPT ![self] = "none"]
                          /\ r2' = [r2 EXCEPT ![self] = 0]
                          /\ n' = [n EXCEPT ![self] = 0]
                          /\ pc' = [pc EXCEPT ![self] = "PCount"]
               /\ UNCHANGED << tx, inh, mc, sup, gains, trash, deck, tav, 
                               aside, coins, plays, evs, log, open, offer, 
                               tape, cur, rec, root, div, snap, y >>

Fin(self) == /\ pc[self] = "Fin"
             /\ TRUE
             /\ pc' = [pc EXCEPT ![self] = "Done"]
             /\ UNCHANGED << tx, inh, mc, hand, sup, gains, trash, deck, tav, 
                             aside, recs, coins, acts, plays, evs, log, open, 
                             offer, tape, cur, rec, root, div, snap, stack, k, 
                             this, of, host, become, x, r2, n, y >>

pl(self) == Start(self) \/ Act(self) \/ ActGo(self) \/ Fin(self)

(* Allow infinite stuttering to prevent deadlock on termination. *)
Terminating == /\ \A self \in ProcSet: pc[self] = "Done"
               /\ UNCHANGED vars

Next == (\E self \in ProcSet: Play(self))
           \/ (\E self \in Copies: pl(self))
           \/ Terminating

Spec == /\ Init /\ [][Next]_vars
        /\ \A self \in Copies : WF_vars(pl(self)) /\ WF_vars(Play(self))

Termination == <>(\A self \in ProcSet: pc[self] = "Done")

\* END TRANSLATION

-----------------------------------------------------------------------------
(* Properties. Each is one sentence in docs/design/play-in-place.md, with   *)
(* the harm if it breaks.                                                   *)

\* P1. Every play ends: no chain of plays nests deeper than the rules allow.
PlaysEnd == \A c \in Copies : Len(stack[c]) <= MaxDepth

\* P2. A card outside play is never moved by its own instruction.
NotMovedWhenNotInPlay ==
    \A c \in Copies :
        /\ \A i \in 1..Len(evs[c]) : (evs[c][i].e = "move" /\ evs[c][i].moved) => evs[c][i].this.z = "inplay"
        /\ \A a \in {"inh", "mouse"} : aside[c][a]

\* P3. In each play, "this" names the card the play is of.
ThisIsThePlayedCard == \A c \in Copies : \A i \in 1..Len(evs[c]) : evs[c][i].this = evs[c][i].of

\* P4. After the phase, what the procedure keeps in play (stay flags and keeps)
\* is what the history of plays says stays.
StaysAsTheSourcesSay == \A c \in Copies : (~Twin /\ pc[c] = "Done") => MechStay(c) = SourceStay(c)

\* P5. A Supply pile changes only by the cards gained from it.
PileChangesOnlyByGains == \A c \in Copies : \A p \in Piles : sup[c][p] + gains[c][p] = PileSize

\* P6. Every decision offers exactly the legal choices.
OfferedIsLegal ==
    /\ \A c \in Copies : offer[c].set = offer[c].legal
    /\ (Variant = "engineFilters") => InhEngine = InhLegal

\* P8. Every play is counted once, under the kind of the card played: the
\* turn's count equals the plays in the history.
EveryPlayCounted ==
    \A c \in Copies : pc[c] = "Done" =>
        \A q \in Kinds : Cardinality({i \in 1..Len(plays[c]) : plays[c][i] = q})
                       = Cardinality({i \in Ents(c) : ~log[c][i].call /\ log[c][i].k = q})

\* P9. An Estate is played only in the turn of a player who bought Inheritance.
EstateOnlyInInheritorsTurn == \A c \in Copies : \A i \in Ents(c) : log[c][i].k = "Est" => Inheritor

\* P10. A Throne Room whose own instructions ran played its card twice, or
\* played nothing.
ThroneRoomPlaysTwice ==
    \A c \in Copies : pc[c] = "Done" =>
        \A i \in Ents(c) : (log[c][i].k = "TR" /\ log[c][i].own)
                           => Cardinality({j \in Ents(c) : log[c][j].by = i}) \in {0, 2}

\* P7. The same decisions give the same result whichever host plays the card.
SameResultAnyHost ==
    Twin =>
        /\ \A c \in Copies : ~div[c]
        /\ \A c \in Copies : pc[c] = "Done" => snap[c] # NoSnap
        /\ \A c1, c2 \in Copies : (snap[c1] # NoSnap /\ snap[c2] # NoSnap) => snap[c1] = snap[c2]

\* The procedure's state without the history (log, open): a VIEW for counting
\* the states the procedure reaches (README, the projected runs).
ProcView == << pc, tx, inh, mc, hand, sup, gains, trash, deck, tav, aside, recs,
               coins, acts, plays, evs, offer, tape, cur, rec, root, div, snap,
               stack, k, this, of, host, become, x, r2, n, y >>
=============================================================================
