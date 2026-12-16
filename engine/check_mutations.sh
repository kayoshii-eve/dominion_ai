#!/usr/bin/env bash
# Applies one card-author mistake at a time to a copy of the crate and requires the build to
# reject it with the expected error. Each copy sits next to a link to the repository's data/,
# which build.rs reads. Exit status: the number of mistakes that compiled.
set -euo pipefail
cd "$(dirname "$0")"
crate=$(pwd)
data=$(cd ../data && pwd)
work="$crate/target/mutation-copies"
rm -rf "$work"
mkdir -p "$work"
trap 'rm -rf "$work"' EXIT
export CARGO_TARGET_DIR="$crate/target/mutations"
failures=0

expect() {
  local name=$1 pattern=$2 edit=$3
  local dir="$work/$name"
  mkdir -p "$dir/engine"
  cp -R Cargo.toml Cargo.lock build.rs src "$dir/engine/"
  ln -s "$data" "$dir/data"
  (cd "$dir/engine" && eval "$edit")
  if diff -rq src "$dir/engine/src" >/dev/null; then
    echo "FAIL $name: the edit changed nothing"
    failures=$((failures + 1))
    return
  fi
  local out
  out=$(cd "$dir/engine" && cargo check --quiet --locked --all-targets 2>&1 || true)
  if grep -qF -- "$pattern" <<<"$out"; then
    echo "ok   $name: rejected with $pattern"
  else
    echo "FAIL $name: expected $pattern"
    head -20 <<<"$out"
    failures=$((failures + 1))
  fi
}

# shellcheck disable=SC2329 # called through eval in expect
edit() {
  perl -0pi -e "$2" "$1"
}

# The original twelve (m1-arch-synth), then the ones the reviews added.

# A card not registered: the registry is generated from the files under src/cards, so the only
# way to leave a card out is a card file that matches no data/cards entry, and build.rs refuses it.
expect card_not_registered "has no card in" \
  "cp src/cards/dominion/village.rs src/cards/dominion/vilage.rs"
expect answer_type_not_produced "error[E0053]" \
  "edit src/cards/dominion/throne_room.rs 's/fn resume\(self, h: Hook<'\"'\"'_>, a: Option<Slot>\)/fn resume(self, h: Hook<'\"'\"'_>, a: Slot)/'"
expect mode_not_handled "error[E0004]" \
  "edit src/cards/dominion/sentry.rs 's/enum Fate \{ Trash, Discard, Back \}/enum Fate { Trash, Discard, Back, Exile }/'"
expect pause_not_in_frames "error[E0277]" \
  "edit src/cards/dominion/sentry.rs 's/\n    ask Order\(Order\),//'"
expect heap_field_in_state "error[E0204]" \
  "edit src/state.rs 's/pub\(in crate::kernel\) result: Option<GameResult>,/pub(in crate::kernel) result: Option<GameResult>,\n    pub(in crate::kernel) log: Vec<u8>,/'"
expect action_without_play "error[E0080]" \
  "edit src/cards/seaside/caravan.rs 's/\n    const PLAY: Option<PlayFn> = Some\(play\);//'"
expect reaction_without_trigger "error[E0080]" \
  "edit src/cards/dominion/moat.rs 's/const TRIGGERS: &.static \[Trigger\] = &\[Trigger \{.*?\}\];/const TRIGGERS: &'\"'\"'static [Trigger] = &[];/s'"
expect card_changes_a_zone "error[E0616]" \
  "edit src/cards/dominion/village.rs 's/let mut p = h.plan\(\);/let zones = \&h.state().zones;\n    let mut p = h.plan();/'"
expect selection_used_twice "error[E0382]" \
  "edit src/cards/dominion/militia.rs 's/h.plan\(\).discard_selected\(sel\)/let mut p = h.plan();\n        let _ = p.discard_selected(sel);\n        p.trash_selected(sel)/'"
expect selection_copied "error[E0599]" \
  "edit src/cards/dominion/militia.rs 's/h.plan\(\).discard_selected\(sel\)/let again = sel.clone();\n        h.plan().discard_selected(again)/'"
expect hook_reads_its_own_step "error[E0382]" \
  "edit src/cards/dominion/village.rs 's/p.add_actions\(2\);/p.add_actions(2);\n    if h.hand_size(me.owner()) > 5 {\n        p.add_coins(1);\n    }/'"
expect oversized_frame "error[E0080]" \
  "edit src/cards/dominion/militia.rs 's/pub\(crate\) struct DiscardDown \{/pub(crate) struct DiscardDown {\n    pad: [u8; 16],/; s/DiscardDown \{ victim, excess \}/DiscardDown { pad: [0; 16], victim, excess }/'"

# B4: a later effect may hold only its owner, so identical registrations merge and setup can
# bound the pending list by the kinds in the game.
expect later_frame_holds_more_than_its_owner "a \`later\` frame holds at most its owner" \
  "edit src/cards/seaside/caravan.rs 's/pub\(crate\) struct NextTurn \{/pub(crate) struct NextTurn {\n    drawn: u8,/; s/NextTurn \{ owner: me.owner\(\) \}/NextTurn { drawn: 0, owner: me.owner() }/'"

# A2, B6: card code cannot make a Selection, ask an engine pause, make a Me, or number a Slot.
expect selection_forged "error[E0451]" \
  "edit src/cards/dominion/militia.rs 's/h.plan\(\).discard_selected\(sel\)/let forged = Selection { from: Loc::Hand(self.victim), count: 1 };\n        let mut p = h.plan();\n        let _ = p.trash_selected(forged);\n        p.discard_selected(sel)/'"
expect card_asks_an_engine_pause "error[E0277]" \
  "edit src/cards/dominion/village.rs 's/p.add_actions\(2\);/p.add_actions(2);\n    p.ask(crate::turn::Buys { player: me.owner() });/'"
expect me_fabricated "error[E0599]" \
  "edit src/cards/dominion/throne_room.rs 's/Some\(self.me\), 2\)/Some(Me::default()), 2)/'"
expect slot_built_by_hand "error[E0423]" \
  "edit src/cards/dominion/village.rs 's/p.add_actions\(2\);/p.add_actions(2);\n    p.trash(me.owner(), Slot(3), Loc::Hand(me.owner()));/'"

# A: every Treasure says whether "play all" may play it, and a plan cannot be dropped unwritten.
expect treasure_without_autoplay "error[E0080]" \
  "edit src/cards/nocturne/cursed_gold.rs 's/\n    const AUTOPLAY: Autoplay = Autoplay::Unsafe;//'"
expect plan_dropped "unused \`Plan\` that must be used" \
  "edit src/cards/dominion/village.rs 's/let mut p = h.plan\(\);\n    p.draw\(me.owner\(\), 1\);\n    p.add_actions\(2\);/h.plan();/'"

# B8, B10: build.rs refuses a loop in a card file and a mode that means decline.
expect card_file_loops "a card file may not loop" \
  "edit src/cards/dominion/council_room.rs 's/p.add_buys\(1\);/p.add_buys(1);\n    for _ in 0..2 {\n        p.add_coins(1);\n    }/'"
expect decline_as_a_mode "means decline" \
  "edit src/cards/dominion/sentry.rs 's/enum OnTop \{ First, Second \}/enum OnTop { First, Second, Pass }/'"

# Two effects written in one hook in an order the engine would run differently: this cannot be
# written. Steps run in the order the hook wrote them (card.rs), by construction; the test below
# checks the one place that turns a plan into stack order.
if cargo test --quiet --lib plan_runs_in_written_order >/dev/null 2>&1; then
  echo "ok   effect_order: enforced by construction (test frame::tests::plan_runs_in_written_order passes)"
else
  echo "FAIL effect_order: frame::tests::plan_runs_in_written_order failed"
  failures=$((failures + 1))
fi

exit "$failures"
