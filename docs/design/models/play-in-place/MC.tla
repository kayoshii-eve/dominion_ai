--------------------------------- MODULE MC ---------------------------------
(* The values of the runs. Each .cfg file in this directory names its     *)
(* values here; the README lists the runs.                                 *)
EXTENDS PlayInPlace

H(S) == [q \in Kinds |-> IF q \in S THEN 1 ELSE 0]
One(S) == [c \in {1} |-> H(S)]
NoHost == [c \in {1} |-> "none"]
AllPiles == {"Vil", "Exp", "Dur", "Arm", "Cns", "TR", "RC", "BoM", "Ovl", "Est", "Pot"}

\* Main runs.
CommandsHand == One({"BoM", "Ovl", "TR", "Dur"})
InheritHand == One({"Est", "BoM", "Dur"})
MouseHand == One({"TR", "Vil", "BoM"})
MousePiles == AllPiles \ {"Exp"}

\* Twin runs: copy 1 plays Band of Misfits, copy 2 another host.
TwinHand(hs) == [c \in {1, 2} |-> H({hs[c], "Dur"})]
EstateHost == [c \in {1, 2} |-> IF c = 1 THEN "BoM" ELSE "Est"]
OverlordHost == [c \in {1, 2} |-> IF c = 1 THEN "BoM" ELSE "Ovl"]
MouseHost == [c \in {1, 2} |-> IF c = 1 THEN "BoM" ELSE "Vil"]
EstateHand == TwinHand(EstateHost)
OverlordHand == TwinHand(OverlordHost)
MouseTwinHand == TwinHand(MouseHost)

\* Wrong variants.
EstHand == One({"Est"})
VilHand == One({"Vil"})
BoMHand == One({"BoM"})
BoMDurHand == One({"BoM", "Dur"})
OvlHand == One({"Ovl"})
NoHand == One({})
TRBoMHand == One({"TR", "BoM"})
EstVilHand == One({"Est", "Vil"})
TRDurHand == One({"TR", "Dur"})
TRBoMDurHand == One({"TR", "BoM", "Dur"})
TRTRDurHand == [c \in {1} |-> [H({"TR", "Dur"}) EXCEPT !["TR"] = 2]]

\* Q-0019: what answer A takes from a player if B is the rule. A Village and a
\* card that reads the turn's play count in hand; under A the count it reads
\* is at most 3, under B any number.
VilCnsHand == One({"Vil", "Cns"})
ReadsAtMostThreePlays == \A c \in Copies : \A i \in 1..Len(evs[c]) : evs[c][i].e = "read" => evs[c][i].n1 <= 3
=============================================================================
