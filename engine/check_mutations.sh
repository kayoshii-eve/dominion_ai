#!/usr/bin/env bash
# Applies one card-author mistake at a time to a copy of the crate and requires the build to reject
# it with the expected error, then runs the crate's unit tests. Prints the number of mutations and
# the number of unit tests separately. The copies are checked by workers. A worker has one crate
# path, next to a link to the repository's data/ (which build.rs reads), and its own target
# directory; it puts one copy's sources at the path at a time, so each build is incremental against
# the one before. An edit may change engine/src only, the one part of a copy that is built: a line
# whose edit changes, creates or deletes anything else in its copy of engine/ and data/ fails.
# Before its first mutation and again after its last, a worker builds and tests the unchanged crate
# at its path: a line whose pattern that prints too fails, and so does every line of a kind (check
# or test) that does not pass there, or of a worker that stopped before the second pass. The first
# pass runs the test filters of all the worker's lines, the second those of its quickest test line
# only: it does not see a worker gone bad in a way that other tests alone would show. A build
# that did not happen or ran past MUTATION_TIMEOUT seconds (default 900) fails its line. One run at
# a time per checkout: a second one stops with status 2. CARGO_BUILD_JOBS jobs each; workers x jobs
# stays at or
# under CHECK_THREADS (default min(12, cores), never above 12: the limit for checks on a shared
# machine). The workers are min(CHECK_THREADS, 6) (MUTATION_JOBS overrides, at most CHECK_THREADS);
# the results print in the order below. Exit status: the number of mutations that compiled, plus
# one if the unit tests failed. Two mutations with one name stop the script with status 64 before
# anything runs. With --no-unit-tests, a caller that has run the unit tests itself
# (ci/checks/30-engine.sh) skips the second run.
#
# With --shard K/N (K from 1 to N), only the mutations dealt to shard K are prepared and checked,
# so that N CI jobs split the list (ci/checks/31-engine-mutations-K.sh). The lines with test
# filters, which build the tests and run them, are slow; the others only run cargo check. Each
# kind is dealt on its own, round-robin by its rank among its kind: a cargo check line of rank r
# goes to shard r mod N + 1, and a test line of rank r to shard N - r mod N, so that every shard
# holds the same number of each kind (give or take one) and the extra line of each kind goes to
# the other end. The deal depends only on the order of the list, so any number of lines works.
# With --list, nothing is prepared or run: the script prints "INDEX NAME" for each mutation it
# would run (the whole list, or the shard), one per line; ci/checks/34-engine-mutation-shards.sh
# uses it to require that the shards together are the whole list, each mutation exactly once.
# A run whose shard holds no mutation (N larger than the list allows) stops with status 2.
set -euo pipefail
unit_tests=yes
list=no
shard_k=1
shard_n=1
sharded=no
while (($#)); do
  case $1 in
    --no-unit-tests) unit_tests=no ;;
    --list) list=yes ;;
    --shard)
      shift
      if [[ ${1:-} =~ ^([1-9][0-9]*)/([1-9][0-9]*)$ ]] && ((BASH_REMATCH[1] <= BASH_REMATCH[2])); then
        shard_k=${BASH_REMATCH[1]}
        shard_n=${BASH_REMATCH[2]}
        sharded=yes
      else
        echo "check_mutations: --shard wants K/N with 1 <= K <= N, got: ${1:-}" >&2
        exit 2
      fi
      ;;
    *)
      echo "usage: check_mutations.sh [--no-unit-tests] [--list] [--shard K/N]" >&2
      exit 2
      ;;
  esac
  shift
done
cd "$(dirname "$0")"
crate=$(pwd)
data=$(cd ../data && pwd)
work="$crate/target/mutation-copies"
targets="$crate/target/mutations"
clean="$work/.clean"
if [[ $list == no ]]; then
  # The workers' paths belong to one run. The kernel holds this lock while any process of the run
  # lives (the workers and cargo inherit descriptor 9) and drops it with the last one, so a killed
  # run leaves no lock to remove.
  mkdir -p "$crate/target"
  exec 9>"$crate/target/mutations.lock"
  if ! perl -MFcntl=:flock -e 'open(my $f, ">&=", 9) or die "fd 9: $!"; flock($f, LOCK_EX | LOCK_NB) or exit 1'; then
    echo "check_mutations: another run, or a process left by a killed one, holds $crate/target/mutations.lock" >&2
    exit 2
  fi
  rm -rf "$work" "$targets"/*/debug/incremental
  mkdir -p "$clean/engine"
  cp -R Cargo.toml Cargo.lock build.rs src "$clean/engine/"
  cp -R "$data" "$clean/data"
  # The incremental state is most of a worker's target directory and only serves this run.
  trap 'rm -rf "$work" "$targets"/*/debug/incremental' EXIT
fi
# The longest one build, or one run of a line's tests, may take.
build_limit=${MUTATION_TIMEOUT:-900}
failures=0
all_names=" "
total=0
rank_check=0
rank_test=0
names=()
patterns=()
filters=()
indexes=()

# expect NAME PATTERN EDIT [TEST FILTERS]: with test filters, the copy is built and those unit
# tests run instead of cargo check, and the output must hold PATTERN (a failing test).
expect() {
  local name=$1 pattern=$2 edit=$3 filter=${4:-}
  local dir="$work/$name" index shard
  if [[ $all_names == *" $name "* ]]; then
    echo "check_mutations: two mutations are named $name" >&2
    exit 64
  fi
  index=$total
  total=$((total + 1))
  all_names+="$name "
  if [[ -n $filter ]]; then
    shard=$((shard_n - rank_test % shard_n))
    rank_test=$((rank_test + 1))
  else
    shard=$((rank_check % shard_n + 1))
    rank_check=$((rank_check + 1))
  fi
  if [[ $sharded == yes && $shard -ne $shard_k ]]; then
    return
  fi
  if [[ $list == yes ]]; then
    echo "$index $name"
    return
  fi
  names+=("$name")
  patterns+=("$pattern")
  filters+=("$filter")
  indexes+=("$index")
  cp -R "$clean" "$dir"
  (cd "$dir/engine" && eval "$edit")
  local outside
  outside=$({ cd "$work" && diff -rq .clean "$name" 2>&1 || true; } | grep -v '/engine/src[/:]' || true)
  if [[ -n $outside ]]; then
    {
      echo "FAIL $name: the edit changes something outside engine/src, which the workers do not build"
      head -5 <<<"$outside"
    } >"$dir.result"
  elif diff -rq "$clean/engine/src" "$dir/engine/src" >/dev/null; then
    echo "FAIL $name: the edit changed nothing" >"$dir.result"
  fi
}

# cargo under a time limit. The whole process group is killed, so that no test binary stays
# behind; the status is then 124.
bounded() {
  perl -e '
    my $limit = shift;
    my $pid = fork // die "fork: $!\n";
    if (!$pid) { setpgrp; exec @ARGV; die "exec: $!\n" }
    $SIG{ALRM} = sub { kill "KILL", -$pid; print "TIMEOUT after ${limit}s\n"; exit 124 };
    $SIG{INT} = $SIG{TERM} = sub { kill "KILL", -$pid; exit 130 };
    alarm $limit;
    waitpid $pid, 0;
    exit($? ? 1 : 0);
  ' "$build_limit" "$@"
}

# Builds the crate at the worker's path ($tree), and runs the unit tests the filters name. Sets
# out to what cargo and the tests printed and build_status to the status of the build alone, and
# returns the status of the whole (124: out of time). Without filters, only cargo check runs.
build() {
  local filter=$1 status=0 tests
  if [[ -n $filter ]]; then
    out=$(cd "$tree" && bounded cargo test --color never --verbose --locked --lib --no-run 2>&1) || status=$?
    build_status=$status
    ((status == 0)) || return "$status"
    # shellcheck disable=SC2086 # the filters are separate words
    tests=$(cd "$tree" && bounded cargo test --color never --quiet --locked --lib -- $filter 2>&1) || status=$?
    out+=$'\n'$tests
  else
    # --keep-going: every unit (the library, its test build, the other targets) is checked
    # whatever the number of jobs, so the output does not depend on which unit failed first.
    out=$(cd "$tree" && bounded cargo check --color never --verbose --locked --keep-going --all-targets 2>&1) || status=$?
    build_status=$status
  fi
  return "$status"
}

# Fails each of the given lines that has a test filter matching no test of the unchanged crate, which
# is at the worker's path and built: cargo passes a run of no tests, so the line would check nothing.
filters_match() {
  local i filter listed
  listed=$(cd "$tree" && bounded cargo test --color never --quiet --locked --lib -- --list 2>/dev/null |
    sed -n 's/: test$//p') || return 0
  for i in "$@"; do
    # shellcheck disable=SC2086 # the filters are separate words
    for filter in ${filters[$i]}; do
      grep -qF -- "$filter" <<<"$listed" ||
        echo "FAIL ${names[$i]}: its test filter $filter matches no test" >"$work/${names[$i]}.result"
    done
  done
}

# Builds the unchanged crate, which is at the worker's path, as the worker's lines do, and runs the
# tests the filters in $2 name. A line whose pattern that prints too, or whose kind of build fails
# on the unchanged crate, cannot tell its mutation from the clean crate and fails. $1 says when, for
# the message; the rest are the worker's lines.
clean_pass() {
  local when=$1 test_filters=$2 i kind name pattern out status build_status
  shift 2
  for kind in check test; do
    local lines=()
    for i in "$@"; do
      if [[ $kind == check && -z ${filters[$i]} ]] || [[ $kind == test && -n ${filters[$i]} ]]; then
        lines+=("$i")
      fi
    done
    ((${#lines[@]})) || continue
    status=0
    if [[ $kind == check ]]; then
      build "" || status=$?
    else
      build "$test_filters" || status=$?
      ((status != 0)) || [[ $when != before* ]] || filters_match "${lines[@]}"
    fi
    for i in "${lines[@]}"; do
      name=${names[$i]} pattern=${patterns[$i]}
      grep -q '^FAIL ' "$work/$name.result" 2>/dev/null && continue
      if ((status != 0)); then
        { echo "FAIL $name: the unchanged crate does not pass $when (status $status)"; tail -20 <<<"$out"; } >"$work/$name.result"
      elif grep -qF -- "$pattern" <<<"$out"; then
        echo "FAIL $name: the unchanged crate prints $pattern too" >"$work/$name.result"
      fi
    done
  done
}

# Whether cargo compiled the library in the build that printed $out, or, when that build failed
# (its status is $1), ran the build script, which can fail before the library is reached.
built() {
  grep -Eq 'Running `[^`]*rustc --crate-name dominion_engine [^`]*src/lib\.rs ' <<<"$out" && return
  (($1 != 0)) && grep -Eq 'Running `[^`]*dominion-engine[^`]*build[-_]script[-_]build`' <<<"$out"
}

# What a FAIL line shows of $out: the errors, not cargo's list of the commands it ran.
excerpt() {
  awk '!/^ *(Running|Fresh|Dirty) / && n++ < 20' <<<"$out"
}

# Puts the copy's sources at the worker's path and builds them there. Every file is new there, so
# cargo must rebuild; cargo's own record that it did is required, and the sources at the path must
# be the copy's. rustc compares contents, not times, so its incremental state never stands in for
# a changed file.
check() {
  local name=${names[$1]} pattern=${patterns[$1]} filter=${filters[$1]}
  local dir="$work/$name" out status=0 build_status=0 start=$SECONDS
  [[ -e "$dir.result" ]] && return
  rm -rf "$tree/src"
  cp -R "$dir/engine/src" "$tree/src"
  if ! diff -rq "$dir/engine/src" "$tree/src" >/dev/null; then
    echo "FAIL $name: the sources at the build path are not the copy's" >"$dir.result"
    return
  fi
  build "$filter" || status=$?
  if ((status == 124)); then
    echo "FAIL $name: timed out after ${build_limit}s" >"$dir.result"
  elif ! built "$build_status"; then
    { echo "FAIL $name: cargo did not build the crate again"; excerpt; } >"$dir.result"
  elif grep -qF -- "$pattern" <<<"$out"; then
    echo "ok   $name: rejected with $pattern" >"$dir.result"
  else
    { echo "FAIL $name: expected $pattern"; excerpt; } >"$dir.result"
  fi
  echo $((SECONDS - start)) >"$dir.seconds"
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
  "edit src/cards/dominion/throne_room.rs 's/fn resume\(self, h: Hook<'\"'\"'_, ThroneRoom>, a: Option<Slot>\)/fn resume(self, h: Hook<'\"'\"'_, ThroneRoom>, a: Slot)/'"
expect mode_not_handled "error[E0004]" \
  "edit src/cards/dominion/sentry.rs 's/enum Fate \{\n        Trash,\n        Discard,\n        Back,\n/enum Fate {\n        Trash,\n        Discard,\n        Back,\n        Exile,\n/'"
expect pause_not_in_frames "error[E0277]" \
  "edit src/cards/dominion/sentry.rs 's/\n    ask Order\(Order\),//'"
expect heap_field_in_state "error[E0204]" \
  "edit src/state.rs 's/pub\(in crate::kernel\) result: Option<GameResult>,/pub(in crate::kernel) result: Option<GameResult>,\n    pub(in crate::kernel) log: Vec<u8>,/'"
expect action_without_play "error[E0080]" \
  "edit src/cards/seaside/caravan.rs 's/\n    const PLAY: Option<PlayFn<Self>> = Some\(play\);//'"
expect reaction_without_trigger "error[E0080]" \
  "edit src/cards/dominion/moat.rs 's/const TRIGGERS: &.static \[Trigger<Self>\] =\s*&\[Trigger \{.*?\}\];/const TRIGGERS: &'\"'\"'static [Trigger<Self>] = &[];/s'"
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

# B4: a later effect carries nothing of its own, so identical registrations merge.
expect later_frame_carries_data "a \`later\` frame carries nothing of its own" \
  "edit src/cards/seaside/caravan.rs 's/pub\(crate\) struct NextTurn;/pub(crate) struct NextTurn(u8);/; s/p.at_next_turn\(me, NextTurn\);/p.at_next_turn(me, NextTurn(0));/'"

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

# B8: the decline-name lint in build.rs (a name lint; it cannot read meaning).
expect decline_as_a_mode "reads as decline" \
  "edit src/cards/dominion/sentry.rs 's/enum OnTop \{\n        First,\n        Second,\n/enum OnTop {\n        First,\n        Second,\n        Pass,\n/'"

# Round 2 (A required change 1, B required before cards 1 and 2, B7).
expect slot_default "error[E0599]" \
  "edit src/cards/dominion/village.rs 's/p.add_actions\(2\);/p.add_actions(2);\n    p.trash(me.owner(), Slot::default(), Loc::Hand(me.owner()));/'"
expect player_from_a_number "error[E0423]" \
  "edit src/cards/dominion/village.rs 's/p.draw\(me.owner\(\), 1\);/p.draw(Player(9), 1);/'"
expect card_runs_another_cards_hook "error[E0308]" \
  "edit src/cards/dominion/throne_room.rs 's/    h.plan\(\).ask\(Choose \{ me \}\);/    if let Some(f) = <crate::cards::Village as Behavior>::PLAY {\n        f(h, me)\n    }/'"
expect card_runs_a_hook_through_the_registry "error[E0624]" \
  "edit src/cards/dominion/throne_room.rs 's/    h.plan\(\).ask\(Choose \{ me \}\);/    let s = *h.state();\n    crate::cards::Impl::Village.play(\&s, \&mut crate::frame::Steps::new(), me);/'"
expect reaction_pins_the_attacker "error[E0308]" \
  "edit src/cards/dominion/moat.rs 's/p.unaffected\(f.player, attack\);/p.at_next_turn(attack, Hold);/; s/frames!\(Moat => enum Frame \{\}\);/#[derive(Clone, Copy, PartialEq, Eq, Debug)]\npub(crate) struct Hold;\n\nimpl Later<Moat> for Hold {\n    fn resume(self, h: Hook<'\"'\"'_, Moat>, f: Fired) {}\n}\n\nframes!(Moat => enum Frame { later Hold(Hold) });/'"
expect after_without_a_step "error[E0599]" \
  "edit src/cards/dominion/library.rs 's/p.draw_up\(self.owner, 1\).after\(Drew \{ owner: self.owner \}\);/p.after(Drew { owner: self.owner });/'"
expect unsafe_in_a_card "usage of an \`unsafe\` block" \
  "edit src/cards/dominion/village.rs 's/let mut p = h.plan\(\);/let _ = unsafe { core::mem::zeroed::<u8>() };\n    let mut p = h.plan();/'"
expect plays_without_declaring "error[E0599]" \
  "edit src/cards/dominion/smithy.rs 's/h.plan\(\).draw\(me.owner\(\), 3\);/h.plan().play(me.owner(), me.card(), Loc::Hand(me.owner()), None, 1);/'"

# The integration unit (frame::Holds): every frame type declares what it holds, field by field,
# and a card drawn is hidden from the other player unless the declaration says who knows it.
expect library_holds_removed "the trait bound \`library::Skip: Holds\` is not satisfied" \
  "edit src/cards/dominion/library.rs 's/\nholds!\(Skip \{ owner \} drawn \{ card: owner, Types::ACTION \}\);//'"
expect frame_field_not_declared "pattern requires \`..\` due to inaccessible fields" \
  "edit src/cards/dominion/library.rs 's/    owner: Player,\n    card: Slot,\n\}/    owner: Player,\n    card: Slot,\n    seen: u8,\n}/'"
expect drawn_card_listed_public "the trait bound \`ids::Slot: Public\` is not satisfied" \
  "edit src/cards/dominion/library.rs 's/holds!\(Skip \{ owner \} drawn \{ card: owner, Types::ACTION \}\);/holds!(Skip { owner, card });/'"
expect mine_cap_listed_public "the trait bound \`ids::Cost: Public\` is not satisfied" \
  "edit src/cards/dominion/mine.rs 's/holds!\(GainTreasure \{ owner \} cards \{ cap \}\);/holds!(GainTreasure { owner, cap });/'"
expect engine_frame_arm_removed "EngineFrame::Pay(_)\` not covered" \
  "edit src/frame.rs 's/EngineFrame::Pay\(_\) \| EngineFrame::Event/EngineFrame::Event/'"
# The probe unit's step that a possessed turn shows the possessor: its declaration in the
# engine frames' match cannot be left out either.
expect look_discard_step_undeclared "Step::LookDiscard { .. }\` not covered" \
  "edit src/frame.rs 's/\n        \| Step::LookDiscard \{ player: _ \}//'"

# The Reserve unit: a play's move of its own card names that card, and only the window calls a
# card. A new kind of "this" must say whether the self-move can move it, and a new trigger zone
# whether choosing its trigger calls the card; card code cannot aim its self-move at another card
# by rebuilding its play, nor call a card itself.
expect self_move_this_unhandled "error[E0004]" \
  "edit src/turn.rs 's/\n            This::Gone \| This::Supply \| This::Aside => none,//'"
expect call_zone_unhandled "error[E0004]" \
  "edit src/turn.rs 's/\n                Live::Hand \| Live::InPlay \| Live::Moved \| Live::Table \| Live::Owned \| Live::Held\(_\) => None,//'"
expect card_reaims_its_self_move "error[E0451]" \
  "edit src/cards/adventures/ratcatcher.rs 's/p.to_tavern\(me\);/p.to_tavern(Me { owner: me.owner(), ..me });/'"
expect card_calls_a_card "error[E0603]" \
  "edit src/cards/adventures/ratcatcher.rs 's/    h.plan\(\).ask\(TrashOne \{ owner: f.player \}\);/    let _ = crate::turn::call;\n    h.plan().ask(TrashOne { owner: f.player });/'"
# Band of Misfits' play in place: every place that reads what "this" is must say what a card
# played where it lies does (its Played window, whether a card it plays keeps it, the end of its
# play), a window's play must say what it names when no record does, and card code cannot read
# which record a play has.
expect in_place_window_unhandled "error[E0004]" \
  "edit src/turn.rs 's/\n        This::Supply \| This::Aside => About::InPlace\(played\),//'"
expect in_place_keeper_unhandled "error[E0004]" \
  "edit src/card.rs 's/\n        Some\(\(_, This::Gone \| This::Supply \| This::Aside\)\) => \(None, false\),//'"
expect in_place_play_end_unhandled "error[E0004]" \
  "edit src/turn.rs 's/\n                This::Supply => \{\}//'"
expect in_place_fired_unhandled "error[E0004]" \
  "edit src/turn.rs 's/\n            About::InPlace\(card\) => \(None, Some\(PlayId \{ owner: self.player, card, at: PlayAt::InPlace \}\)\),//'"
expect card_reads_a_play_s_record "error[E0616]" \
  "edit src/cards/dominion/merchant.rs 's/play.owner\(\) == f.player &&/play.at == play.at \&\& play.owner() == f.player \&\&/'"

# Debt (Q-0021, the user's answer B): the last mode is reserved for paying off Debt, which only
# the turn's player is offered, at a decision with an answer of its own; paying asks the same
# decision again; Debt refuses buying; bought Debt goes to the possessor.
expect card_mode_takes_pay_debt "error[E0080]" \
  "edit src/cards/dominion/sentry.rs 's/\nmodes!\(\n    pub\(crate\) enum OnTop \{/\nmodes!(\n    pub(crate) enum Eight {\n        A,\n        B,\n        C,\n        D,\n        E,\n        F,\n        G,\n        H,\n    }\n);\nmodes!(\n    pub(crate) enum OnTop {/'"
expect debt_offered_to_the_other_player "test result: FAILED" \
  "edit src/turn.rs 's/subject == s.turn.player \&\& s.tokens/s.tokens/'" \
  the_other_player_does_not_pay_in_my_turn
expect debt_does_not_refuse_buys "test result: FAILED" \
  "edit src/turn.rs 's/if t.buys == 0 \|\| tokens.debt > 0 \{/if t.buys == 0 {/'" \
  no_card_is_bought_while_in_debt
expect payment_ends_the_decision "test result: FAILED" \
  "edit src/frame.rs 's/(_ => pay_off_debt\(s\),\n            \}\n            return Ok\(Answered::)Stays/\$1Done/'" \
  debt_is_paid_at
expect payment_offered_with_no_other_answer "test result: FAILED" \
  "edit src/frame.rs 's/if out\.is_empty\(\) \{/if false {/'" \
  with_no_pile_allowed_overlord_asks_nothing_even_in_debt
expect coins_go_with_no_place_to_pay "test result: FAILED" \
  "edit src/card.rs 's/if n > 0 (\{\n            self\.may_act)/if n > 99 \$1/'" \
  "cards::dark_ages::poor_house::"
expect the_place_to_pay_is_asked_with_nothing_to_pay "test result: FAILED" \
  "edit src/turn.rs 's/EngineFrame::MayAct\(d\) if d\.act\.possible\(s\) =>/EngineFrame::MayAct(_) =>/'" \
  "cards::dark_ages::poor_house::"
expect a_coffers_gives_no_place_to_a_card_that_reads_debt "test result: FAILED" \
  "edit src/turn.rs 's/ \|\| \(s\.tokens\[p\.index\(\)\]\.debt > 0 \&\& offers_coffers\(s, p\)\)//'" \
  the_named_act_decides_whether_the_place_asks
expect the_place_to_pay_shares_a_card_s_own_step "test result: FAILED" \
  "edit src/turn.rs 's/card_kind\(d\.card, own\)/card_kind(d.card, own - 1)/'" \
  "cards::dark_ages::poor_house::"
expect bought_debt_to_the_possessed_player "test result: FAILED" \
  "edit src/turn.rs 's/s.tokens\[t.controller.index\(\)\]/s.tokens[t.player.index()]/'" \
  in_a_possessed_turn_the_possessor

# The in-play records (zones.rs, setup.rs): a record keeps its identity while it is busy, a
# pending host, or the card that played one; any other settles when the table is full, and the
# pinned bound counts one record a copy.
expect pinned_ignores_hosts "test result: FAILED" \
  "edit src/zones.rs 's/self\.staying\(pending_hosts\)\.union\(self\.staying\(self\.play\.busy\)\)/self.staying(self.play.busy)/'" \
  "zones::tests::enter_play_settles zones::tests::a_player_and"
expect pinned_ignores_players_of_busy_cards "test result: FAILED" \
  "edit src/zones.rs 's/\.union\(self\.staying\(self\.play\.busy\)\)/.union(self.play.busy)/'" \
  "zones::tests::a_player_and"
expect nothing_settles "test result: FAILED" \
  "edit src/zones.rs 's/self\.play\.live\.minus\(self\.pinned\(pending_hosts\)\)\.first\(\)/self.play.live.minus(self.pinned(pending_hosts)).first().filter(|_| false)/'" \
  "zones::tests::a_player_and zones::tests::enter_play_settles"
expect pinned_hosts_only_on_real_games "test result: FAILED" \
  "edit src/zones.rs 's/self\.staying\(pending_hosts\)\.union\(self\.staying\(self\.play\.busy\)\)/pending_hosts.union(self.play.busy)/'" \
  "selfcheck::tests::settling_every_record"
expect a_waiting_trash_counts_no_window "test result: FAILED" \
  "edit src/setup.rs 's/row\(id::SWINDLER, 2, 3, 0\)/row(id::SWINDLER, 2, 2, 0)/'" \
  "a_continuation_that_waits_for_an_outcome_counts_its_window"
expect a_waiting_gain_counts_no_window "test result: FAILED" \
  "edit src/setup.rs 's/row\(id::REPLACE, 1, 3, 0\)/row(id::REPLACE, 1, 2, 0)/'" \
  "a_continuation_that_waits_for_an_outcome_counts_its_window"
expect a_waiting_horn_of_plenty_counts_no_window "test result: FAILED" \
  "edit src/setup.rs 's/row\(id::HORN_OF_PLENTY, 1, 3, 0\)/row(id::HORN_OF_PLENTY, 1, 2, 0)/'" \
  "a_continuation_that_waits_for_an_outcome_counts_its_window"
expect throne_room_pins_two "test result: FAILED" \
  "edit src/setup.rs 's/THRONE_ROOM, 1, 1, 0\)\.pins\(1\)/THRONE_ROOM, 1, 1, 0).pins(2)/'" \
  "setup::tests::every_kingdom_of_today_s_cards"

# Royal Carriage's replay: the called copy keeps the replayed card, `Zones::keep` (it stays with a
# Duration card, and cannot settle while every record is in use), the replay keeps what it sets
# up for a later turn, it opens no window of its own (the window it runs in offers the next call,
# and nested windows would pass the stack bound), and a call is not a play that resolves.
expect replay_keeps_nothing "test result: FAILED" \
  "edit src/turn.rs 's/\n *s\.zones\.keep\(r, by\);//'" \
  "a_carriage_that_replayed_caravan with_every_record_in_use"
expect replay_drops_what_it_sets_up "test result: FAILED" \
  "edit src/turn.rs 's/plan_one\(s, steps, me, card, lasts\);/plan_one(s, steps, me, card, false);/'" \
  "a_carriage_that_replayed_caravan"
expect replay_opens_its_own_window "test result: FAILED" \
  "edit src/turn.rs 's/plan_one\(s, steps, me, card, lasts\);/plan_play(s, steps, me, card, 0, true, lasts);/'" \
  "a_chain_with_royal_carriage two_carriages_both"
expect call_resolves_like_a_play "test result: FAILED" \
  "edit src/turn.rs 's/Some\(me\) => Some\(me\),/Some(me) => {\n                    steps.push(Frame::Engine(window(When::ActionResolved, w.player, About::Play(me.host))));\n                    Some(me)\n                }/'" \
  "a_called_ratcatcher_is_offered_no_call"

# The parallel checks (par.rs): a tally's merge names every field, so a new field that the merge
# does not add cannot compile; the split of the indices and the second pass over the ranges
# after a failure are held by unit tests that compare the tallies at several thread counts.
expect tally_field_not_merged "error[E0027]" \
  "edit src/obscheck.rs 's/    pub unmatched: u64,\n/    pub unmatched: u64,\n    pub unread: u64,\n/'"
expect report_field_not_merged "error[E0027]" \
  "edit src/selfcheck.rs 's/    pub ties: u64,\n/    pub ties: u64,\n    pub unread: u64,\n/'"
expect split_ends_one_early "test result: FAILED" \
  "edit src/par.rs 's/\(\(k \+ 1\) \* size\)\.min\(n\)/((k + 1) * size).min(n).saturating_sub(1)/'" \
  "par:: several_threads"
expect ranges_after_a_failure_not_replayed "test result: FAILED" \
  "edit src/obscheck.rs 's/tally\(range, true\)/tally(range, false)/'" \
  "reaches_the_ranges several_threads"

# The observation's in-play records (observe.rs, Zones::canonical_records): copied as they are,
# a free record's generation tells how many plays went before; kept in index order, the index
# tells which records were in play and left before each play.
expect observe_copies_the_records_as_they_are "test result: FAILED" \
  "edit src/observe.rs 's/    canonical_records\(masked, &mut mask\.places, refine\);\n//'" \
  "leaves_no_trace observed_as_they_are_now"
expect observe_keeps_the_records_in_index_order "test result: FAILED" \
  "edit src/zones.rs 's/sort_unstable_by_key\(\|&k\| \(what\[k as usize\], at\[k as usize\], color\[k as usize\], k\)\)/sort_unstable_by_key(|\&k| k)/'" \
  "observed_as_they_are_now"
# The fast path of canonical_records (no refinement) taken when a record has a link: records
# told apart only by the link then sit in index order.
expect canonical_records_fast_with_a_link "test result: FAILED" \
  "edit src/zones.rs 's/if linked \|\| refine \{/if refine {/'" \
  "told_apart_only_by_a_link"

# The two-world check's forgotten answer (obscheck.rs, forgotten): a play answer is forgotten
# only after a shuffle of the same player's discard pile in the step; widened to every play
# answer it is rejected, and an observation that hid the discard pile's top after such a step
# still fails the pair.
expect every_play_answer_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/a\.plays_of\.is_none_or\(\|p\| !read\.shown\.iter\(\)\.any\(\|e\| e\.verb == SHUFFLE && e\.player == p\)\)/a.plays_of.is_none()/'" \
  "forgets_a_play_answer_of_the_same_player_only"
expect observe_hides_the_discard_top "test result: FAILED" \
  "edit src/observe.rs 's/(        let o = &mut masked\.zones\.own\[other\.index\(\)\];\n)/\$1        o.discard_top = None;\n/'" \
  "does_not_excuse_a_public_card"

# The two-world check's read of plays (obscheck.rs, shown_by and forgotten): a play the step's
# Clean-up takes away again is read, as the log keeps it; it is forgotten only when the Clean-up
# discarded it and a shuffle of the same player followed.
expect read_skips_plays "test result: FAILED" \
  "edit src/obscheck.rs 's/Step::Play \{ owner, card, from, \.\. \} => \{/Step::Play { owner, card, from, .. } if false => {/'" \
  "clean_up_takes_away_in_the_same_step_is_read"
expect play_forgotten_without_clean_up "test result: FAILED" \
  "edit src/obscheck.rs 's/\(SHUFFLE, Place::Discard\)/(SHUFFLE, Place::Discard | Place::InPlay)/'" \
  "before_a_shuffle_without_clean_up_is_kept"
expect play_never_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/\(CLEANUP, Place::Hand \| Place::InPlay\)/(CLEANUP, Place::Hand)/'" \
  "a_potion_played_in_debt_and_shuffled_away_is_forgotten"

# `State::clone_from` (state.rs): the target keeps frames of the deeper stack it held.
expect clone_from_keeps_the_old_frames "test result: FAILED" \
  "edit src/state.rs 's/self\.items\[new\.\.old\]\.fill\(T::default\(\)\);//'" \
  "clone_from_makes_the_target_equal"

# The deck's capacity (zones.rs): lowered to the value before it was raised, the old limit plus
# one card is refused again; and the encoding's check that a game fits a row.
expect deck_capacity_back_to_320 "test result: FAILED" \
  "edit src/zones.rs 's/pub\(crate\) const DECK_CAP: usize = 1024;/pub(crate) const DECK_CAP: usize = 320;/'" \
  "zones_new_refuses_more_cards_than_a_deck_holds"
expect encoding_accepts_a_game_it_cannot_hold "test result: FAILED" \
  "edit src/encode.rs 's/    if cards > DECK \{/    if cards > 99999 {/'" \
  "a_game_the_row_cannot_hold_is_refused_at_setup"

# The log a player may see (view.rs): each leak of a hidden card or choice is caught by the
# constructed pairs, and the several-at-once discard also by the random pair checks; Sentry's
# two discards go together.
expect log_shows_every_card_discarded_together "test result: FAILED" \
  "edit src/view.rs 's/Move::DiscardMany\(_\) => \(Verb::DiscardTogether, Count\)/Move::DiscardMany(_) => (Verb::DiscardTogether, All)/'" \
  "view::tests::discards_beyond_the_top two_worlds_the_viewer_cannot"
expect log_shows_the_other_player_s_draws "test result: FAILED" \
  "edit src/view.rs 's/Move::Draw => \(Verb::Draw, Count\)/Move::Draw => (Verb::Draw, All)/'" \
  "view::tests::a_card_kept_at_library"
expect log_shows_a_card_put_on_the_deck "test result: FAILED" \
  "edit src/view.rs 's/Move::Topdeck\(_\) => \(Verb::Topdeck, Count\)/Move::Topdeck(_) => (Verb::Topdeck, All)/'" \
  "view::tests::a_card_put_on_the_deck"
expect log_shows_the_other_player_s_choices "test result: FAILED" \
  "edit src/view.rs 's/    actor == viewer \|\| asker == Asker::Card\(id::WISHING_WELL\) \|\| plant::choice\(actor, viewer\)/    true/'" \
  "view::tests::a_declined_reaction view::tests::the_log_a_player_sees_is_derived"
expect log_hides_the_viewer_s_own_cards "test result: FAILED" \
  "edit src/view.rs 's/let full = knows\[viewer.index\(\)\] \|\| \*sight == Sight::All;/let full = *sight == Sight::All;/'" \
  "view::tests::the_log_a_player_sees_holds_each_act_of_its_own_in_full"
expect log_orders_a_step_by_its_first_acts "test result: FAILED" \
  "edit src/view.rs 's/\n        sort_moved\(&mut out\);//'" \
  "view::tests::a_doubled_card_that_splits"
expect sentry_discards_one_at_a_time "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/p\.discard_top\(owner, 2\);/p.discard_from_deck(owner, 0);\n            p.discard_from_deck(owner, 0);/'" \
  "sentry_discards_go_together"
expect log_count_narrowed_to_u8 "test result: FAILED" \
  "edit src/view.rs 's/count: out.moved, cards, top, pile: changed \}\);/count: u16::from(out.moved as u8), cards, top, pile: changed });/'" \
  "the_log_counts_a_move_of_more_than_255_cards_whole"
expect log_keeps_which_covered_top_came_last "test result: FAILED" \
  "edit src/view.rs 's/changed_later\[p\], true\)/changed_later[p], false)/'" \
  "view::tests::tops_covered_in_the_step"
expect a_top_covered_in_a_later_step_merged_away "test result: FAILED" \
  "edit src/view.rs 's/if !cards\.contains\(top\) => Some\(first\)/if cards.len() > 9999 \&\& !cards.contains(top) => Some(first)/'" \
  "a_top_covered_in_a_later_step_stays_in_the_log"
# Cards looked at lie in the owner's hand: the mark of the lowest card put back kept when the order
# stays; the mark of a second card of the kind that left kept; the place a card left told by the
# marks that stay; and the checker blind to a known card of the kind that left.
expect lowest_card_put_back_keeps_its_mark "test result: FAILED" \
  "edit src/zones.rs 's/deck\.cells\[deck\.len as usize - end\.\.=to\]/deck.cells[from..=to]/'" \
  "the_other_player_cannot_tell_whether_sentry_changed_the_order"
expect a_looked_at_card_leaves_the_mark_of_its_kind "test result: FAILED" \
  "edit src/zones.rs 's/alike\.filter\(\|_\| !marked\)/alike.filter(|_| marked \&\& false)/'" \
  "a_looked_at_card_that_leaves_takes_the_mark_of_its_kind"
expect the_place_a_looked_at_card_left_shows "test result: FAILED" \
  "edit src/zones.rs 's/\n +stay\.sort_unstable\(\);//'" \
  "a_looked_at_card_that_leaves_takes_the_mark_of_its_kind_from_lookout"
expect a_known_looked_at_card_not_counted_as_gone "test result: FAILED" \
  "edit src/obscheck.rs 's/if known\(k\) \{ Seen::only\(viewer\) \}/if known(k) \&\& false { Seen::only(viewer) }/'" \
  "a_looked_at_card_that_leaves_takes_the_mark_of_its_kind_from_lookout"
# Who saw the card drawn last (`Own::drawn_seen`): kept in the observation after the frame that
# holds the card is gone, dropped while it is there, or marked for both players at every draw.
expect the_drawn_mark_outlives_its_frame "test result: FAILED" \
  "edit src/observe.rs 's/filter\(\|\(_, held\)\| !held\)/filter(|_| false)/'" \
  "who_saw_the_card_drawn_last_is_history_once_no_frame_holds_it"
expect the_drawn_mark_dropped_under_its_frame "test result: FAILED" \
  "edit src/observe.rs 's/filter\(\|\(_, held\)\| !held\)/filter(|_| true)/'" \
  "a_drawn_card_whose_deck_position_the_viewer_saw_is_kept"
expect every_draw_marked_for_both_players "test result: FAILED" \
  "edit src/zones.rs 's/drawn_seen = knows;/drawn_seen = Seen::BOTH;/'" \
  "the_card_library_drew_is_hidden_from_the_other_player"
expect batch_reset_skips_the_encoding_check "test result: FAILED" \
  "edit src/batch.rs 's/\n        encode::check_setup\(&state.observe\(Player::P0\)\).map_err\(setup\)\?;//'" \
  "reset_refuses_a_game_of_more_cards_than_a_row_holds_with_the_capacity_error"

# Every way of playing a card is in the viewer's log and in the two-world check's read, with
# its case (view.rs, Play; obscheck.rs, shown_by and step_seen): a play again, a play from the
# Supply or a call left out of either is caught. The play rule forgets only after the card's
# own player's Clean-up and shuffle; a Supply play only after a turn's start, not a Clean-up.
expect log_leaves_out_plays_in_place "test result: FAILED" \
  "edit src/turn.rs 's/        j\.played_in_place\(owner, s\.kinds\.id_of\(card\), how\);\n//'" \
  "view::tests::a_step_s_plays_come_first every_way_of_playing_a_card"
expect read_leaves_out_supply_plays "test result: FAILED" \
  "edit src/obscheck.rs 's/Step::PlaySupply \{ me, \.\. \} =>/Step::PlaySupply { me, .. } if false =>/'" \
  "every_way_of_playing_a_card"
expect read_leaves_out_replays "test result: FAILED" \
  "edit src/obscheck.rs 's/Step::Replay \{ target, \.\. \} =>/Step::Replay { target, .. } if false =>/'" \
  "every_way_of_playing_a_card"
expect read_leaves_out_throne_room_s_second_play "test result: FAILED" \
  "edit src/obscheck.rs 's/Frame::Engine\(EngineFrame::NextPlay \{ me, \.\. \}\) =>/Frame::Engine(EngineFrame::NextPlay { me, .. }) if false =>/'" \
  "every_way_of_playing_a_card"
expect read_leaves_out_calls "test result: FAILED" \
  "edit src/obscheck.rs 's/Frame::Engine\(EngineFrame::Fire\(_\)\) =>/Frame::Engine(EngineFrame::Fire(_)) if false =>/'" \
  "every_way_of_playing_a_card"
expect play_rule_blind_to_the_player "test result: FAILED" \
  "edit src/obscheck.rs 's/if x\.player != e\.player \{/if false {/'" \
  "a_play_is_forgotten_after_its_own_player_s"
expect supply_play_never_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/PLAY_SUPPLY \| PLAY_ASIDE => Place::PlayCounts/PLAY_ASIDE => Place::PlayCounts/'" \
  "a_supply_play_followed_by_the_next_turn_s_start"
expect aside_play_never_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/PLAY_SUPPLY \| PLAY_ASIDE => Place::PlayCounts/PLAY_SUPPLY => Place::PlayCounts/'" \
  "a_play_aside_followed_by_the_next_turn_s_start"
expect way_offered_on_the_aside_play "test result: FAILED" \
  "edit src/turn.rs 's/s\.has_way\(\) && !matches!\(me\.this\(\), This::Aside\) && /s.has_way() \&\& /'" \
  "each_action_play_asks_the_way_and_the_set_aside_card_s_play_does_not"
expect way_runs_the_card_s_own_instructions "test result: FAILED" \
  "edit src/turn.rs 's/WayAnswer::Own => \{/_ => {/'" \
  "a_duration_played_only_by_the_way_is_discarded_at_clean_up"
expect aside_card_moves_itself "test result: FAILED" \
  "edit src/turn.rs 's/This::Supply \| This::Aside => none,/This::Supply => none, This::Aside => apply(s, me.owner, Move::LeavePlay(me.host, Loc::Tavern(me.owner)), chance),/'" \
  "a_set_aside_ratcatcher_does_not_go_to_the_mat"
expect mouse_in_the_kingdom_accepted "test result: FAILED" \
  "edit src/setup.rs 's/\} else if self\.has\(c\) \{/} else if false {/'" \
  "setup_refuses_a_mouse_card_the_way_cannot_take"
# The set-aside card's play inside a Royal Carriage replay left out of the turn's play count:
# the Way kit's random turns compare every step's plays with an independent record.
expect aside_play_uncounted_in_a_replay "test result: FAILED" \
  "edit src/turn.rs 's/    s\.turn\.played\.bump\(played\);\n/    if !(matches!(me.this(), This::Aside) \&\& s.stack.as_slice().iter().any(|f| matches!(f, Frame::Engine(EngineFrame::Window(w)) if w.when == When::ActionResolved))) { s.turn.played.bump(played); }\n/'" \
  "the_way_kit_s_random_turns_agree_with_the_engine"
expect window_open_after_the_card_left_play "test result: FAILED" \
  "edit src/cards/adventures/royal_carriage.rs 's/f\.play\.is_some_and\(PlayId::in_play\)/f.play.is_some()/'" \
  "a_replay_that_moves_the_card_to_the_mat_closes_its_window it_is_called_after_an_action_that_left_play"
# The self-check's record of a card that left play by its own instructions while another copy
# stays by the Way: it must give that copy's play no window.
expect record_window_for_a_copy_that_left "test result: FAILED" \
  "edit src/selfcheck.rs 's/    id::ISLAND,\n    id::TREASURE_MAP,\n/    id::RATCATCHER,\n    id::RATCATCHER,\n/'" \
  "a_copy_that_left_play_gets_no_window_while_another_copy_stays"
# Encoding version 2 (m1-encoding-v2): setup refusing a game with a landscape; the other player's
# Debt written where a player's own belongs; the card under an Estate token off by one in the
# row; Way of the Mouse's card left out of the row; the landscape list in the engine's order and
# not ascending; a game's possessed-trash zones left out of the row's zones.
expect check_setup_refuses_a_landscape "test result: FAILED" \
  "edit src/encode.rs 's/\n    fits\(ZONES\.iter\(\)\.map/\n    if !obs.landscapes().is_empty() { return fits(DECK + 1); }\n    fits(ZONES.iter().map/'" \
  "_is_accepted_at_setup_and_its_row_carries"
expect debt_of_the_other_player "test result: FAILED" \
  "edit src/encode.rs 's/obs\.debt\(p\)\.min\(/obs.debt(p.other()).min(/'" \
  "a_row_carries_each_players_debt"
expect heir_card_off_by_one "test result: FAILED" \
  "edit src/encode.rs 's/heir\.flatten\(\)\.map_or\(-1, card_number\)/heir.flatten().map_or(-1, |c| card_number(c) + 1)/'" \
  "a_game_with_inheritance_is_accepted_at_setup_and_its_row_carries_the_purchase"
expect way_card_missing_from_the_row "test result: FAILED" \
  "edit src/encode.rs 's/row\[f::MOUSE\.offset\] = obs\.mouse\(\)\.map_or\(-1, card_number\);/row[f::MOUSE.offset] = -1;/'" \
  "a_game_with_a_way_is_accepted_at_setup_and_its_row_carries_the_way"
expect landscapes_not_ascending "test result: FAILED" \
  "edit src/encode.rs 's/\n        slots\[\.\.named\.len\(\)\]\.sort_unstable\(\);//'" \
  "a_changed_entry_of_a_landscape_field_is_a_difference"
expect capped_game_passes_the_lossless_check "test result: FAILED" \
  "edit src/batch.rs 's/self\.differences > 0 \|\| self\.capped > 0 \|\| self\.unreached > 0/self.differences > 0 || self.unreached > 0/'" \
  "a_lossless_tally_fails_on_a_capped_game"
expect limited_share_line_ignored "test result: FAILED" \
  "edit src/batch.rs 's/ \|\| too_many_limited//'" \
  "a_lossless_tally_fails_on_a_capped_game"
expect limited_game_dropped_from_the_lossless_count "test result: FAILED" \
  "edit src/batch.rs 's/r\.limited \+= 1;//'" \
  "a_game_past_the_turn_limit_is_limited_in_the_lossless_tally"
expect game_at_the_decision_cap_counted_as_limited "test result: FAILED" \
  "edit src/batch.rs 's/(if decisions == limits\.decisions \{\s*r\.)capped/\$1limited/'" \
  "a_game_at_the_decision_cap_within_the_turn_limit_is_capped_and_fails"
expect ended_game_without_its_final_supply "test result: FAILED" \
  "edit src/batch.rs 's/write_ended_supply\(&row\.state, &row\.kinds, out, i\);/clear_ended_supply(out, i);/; s/fn write_ended_supply/#[allow(dead_code)]\nfn write_ended_supply/'" \
  "a_limited_done_row_of_the_batch_check_carries_the_points_at_the_cut"
expect ended_game_without_its_final_trash "test result: FAILED" \
  "edit src/batch.rs 's/\*trash = i16::from\(view\.known\(Zone::Trash, c\)\);/let _ = trash;/'" \
  "a_done_row_gives_the_trash_of_the_ended_game a_done_row_has_the_card_trashed_by_the_step_that_ended_the_game"
expect cut_game_tie_broken_by_turns "test result: FAILED" \
  "edit src/batch.rs 's/Ordering::Equal => None,/Ordering::Equal => score(state).winner,/'" \
  "a_cut_game_is_decided_by_its_points_wherever_the_cut_falls a_cut_game_is_won_lost_or_tied_on_the_points_at_the_cut"
expect placed_row_keeps_its_old_seat "test result: FAILED" \
  "edit src/batch.rs 's/let seat_a = game_seeds\(self\.seed, game\)\.seat_a;/let seat_a = self.rows[p.row].seat_a;/'" \
  "a_placed_game_plays_on_from_its_deal_and_leaves_every_other_row_alone"
expect cut_game_without_its_points "test result: FAILED" \
  "edit src/batch.rs 's/After::Limit => \(cut_result\(&row\.state\), true\)/After::Limit => (GameResult { vp: [0; 2], ..cut_result(\&row.state) }, true)/'" \
  "a_limited_done_row_of_the_batch_check_carries_the_points_at_the_cut"
expect last_kingdom_of_a_list_never_drawn "test result: FAILED" \
  "edit src/batch.rs 's/rng\.below\(self\.0\.len\(\) as u32\)/rng.below(self.0.len() as u32 - 1)/'" \
  "a_listed_kingdom_is_drawn_for_every_game_and_no_other"
expect kingdom_list_ignored "test result: FAILED" \
  "edit src/batch.rs 's/Ok\(self\.0\[rng\.below\(self\.0\.len\(\) as u32\) as usize\]\)/random_kingdoms().generate(rng)/'" \
  "a_listed_kingdom_is_drawn_for_every_game_and_no_other"
expect placed_position_keeps_its_hidden_cards "test result: FAILED" \
  "edit src/batch.rs 's/let state = p\.state\.observe\(actor\)\.determinize\(&mut chance\);/let state = *p.state;/; s/let mut chance = Rng::new\(p\.seed\);/let chance = Rng::new(p.seed);/; s/let actor = p\.state\.decision\(\)\.expect\(\"checked above\"\)\.actor;//'" \
  "a_placed_position_shows_its_source_s_row_and_deals_only_what_its_player_cannot_know"
expect placed_position_dealt_from_the_other_player_s_view "test result: FAILED" \
  "edit src/batch.rs 's/p\.state\.observe\(actor\)\.determinize/p.state.observe(actor.other()).determinize/'" \
  "a_placed_position_shows_its_source_s_row_and_deals_only_what_its_player_cannot_know"
expect row_past_the_turn_limit_not_cut "test result: FAILED" \
  "edit src/batch.rs 's/w\.turn <= self\.turn_limit/w.turn <= self.turn_limit + 5/'" \
  "a_limited_done_row_of_the_batch_check_carries_the_points_at_the_cut"
expect game_that_goes_on_past_its_end_passes_the_lossless_check "test result: FAILED" \
  "edit src/turn.rs 's/s\.empty_supply_piles\(\) >= 3/s.empty_supply_piles() >= 4/'" \
  "a_row_gives_back_every_reader_it_carries_in_possessed_turns"
expect cut_game_compared_one_turn_short "test result: FAILED" \
  "edit src/batch.rs 's/if s\.turn\.number > limits\.turns/if s.turn.number >= limits.turns/'" \
  "a_cut_game_is_compared_up_to_and_at_the_first_decision_past_the_limit"
expect refused_card_left_in_the_full_pool "test result: FAILED" \
  "edit src/batch.rs 's/if let Err\(e\) = accepts\(&obs\) \{\s*return Some\(e\);\s*\}/let _ = accepts(&obs);/'" \
  "the_full_pool_is_every_card_but_the_refused"
expect supply_play_forgotten_at_clean_up "test result: FAILED" \
  "edit src/obscheck.rs 's/e\.verb == TURN && \*place == Place::PlayCounts/e.verb == CLEANUP \&\& *place == Place::PlayCounts/'" \
  "a_supply_play_is_forgotten_after_a_turn_start"
expect turn_marker_at_clean_up "test result: FAILED" \
  "edit src/obscheck.rs 's/\n\s*shown\.push\(Shown \{ verb: TURN, player, cards: Counts::default\(\), moved: 0, at: None \}\);//; s/(shown\.push\(Shown \{ verb: CLEANUP, player, cards: Counts::default\(\), moved: 0, at: None \}\);)/\$1 shown.push(Shown { verb: TURN, player, cards: Counts::default(), moved: 0, at: None });/'" \
  "a_supply_play_followed_by_the_next_turn_s_start the_turn_marker_carries_the_player"
# A hand drawn under Possession left out of the play rule of `forgotten`: the pair whose drawn
# hand went to the discard pile at Clean-up and into the deck by the shuffle fails again
# (m1-possessed-leak, pair 6474 of possessed_worlds at seed 20261222, pool 35).
expect drawn_under_possession_kept_through_the_shuffle "test result: FAILED" \
  "edit src/obscheck.rs 's/\(CLEANUP, Place::Hand \| Place::InPlay\)/(CLEANUP, Place::InPlay)/'" \
  "a_hand_drawn_under_possession_then_discarded_and_shuffled_is_forgotten"
# Inheritance (m1-inheritance): the Event bought twice by one player; Estates Actions in another
# player's turn; the card set aside by a gain; Band of Misfits playing an Estate; the set-aside
# card left out of its owner's cards; the Event offered with Debt outstanding; the self-check's
# record missing an Estate's play of its card.
expect event_bought_twice "test result: FAILED" \
  "edit src/turn.rs 's/&& tokens\.events_used >> i & 1 != 0;/\&\& false;/'" \
  "the_event_is_offered_only_when_it_can_be_bought"
expect estates_actions_in_another_player_s_turn "test result: FAILED" \
  "edit src/state.rs 's/self\.tokens\[self\.turn\.player\.index\(\)\]\.inherited != Heir::NotBought/self.tokens.iter().any(|t| t.inherited != Heir::NotBought)/'" \
  "estates_are_actions_only_in_the_buyer_s_turns"
expect inheritance_gains_the_card "test result: FAILED" \
  "edit src/turn.rs 's/Some\(k\) => apply\(s, player, Move::Inherit\(k\), chance\),/Some(k) => apply(s, player, Move::Gain(k, GainTo::Discard), chance),/'" \
  "buying_uses_a_buy_and_seven_coins_and_gains_nothing the_purchase_and_the_card_under_the_token"
expect band_of_misfits_plays_an_estate "test result: FAILED" \
  "edit src/cards/dark_ages/band_of_misfits.rs 's/types\.has\(Types::ACTION\) && !types\.has\(Types::COMMAND\) && !types\.has\(Types::DURATION\) && cost\.lt\(this\)/types.has(Types::ACTION) \&\& !types.has(Types::DURATION) \&\& cost.lt(this)/'" \
  "band_of_misfits_and_overlord_cannot_play_an_estate"
expect set_aside_card_not_its_owner_s "test result: FAILED" \
  "edit src/zones.rs 's/for a in self\.kept_aside\.as_slice\(\)\.iter\(\)\.filter\(\|a\| a\.owner == Some\(p\)\) \{/for a in self.kept_aside.as_slice().iter().filter(|_| false) {/'" \
  "buying_uses_a_buy_and_seven_coins_and_gains_nothing selfcheck_runs_clean_with_the_event"
expect event_offered_with_debt "test result: FAILED" \
  "edit src/turn.rs 's/if t\.buys == 0 \|\| tokens\.debt > 0 \{/if t.buys == 0 {/'" \
  "the_event_is_offered_only_when_it_can_be_bought"
expect record_misses_the_heir_play "test result: FAILED" \
  "edit src/selfcheck.rs 's/    if card == id::ESTATE && !asks_way\(s, p\) \{\n        heir_play\(s, p, n, out\);\n    \}//'" \
  "selfcheck_runs_clean_with_the_event"
expect heir_ask_takes_an_estate_whose_asks_were_seen "test result: FAILED" \
  "edit src/selfcheck.rs 's/if p\.open\.card == id::ESTATE && p\.hi > 0 && p\.asks_left\(\) \{/if p.open.card == id::ESTATE \&\& p.hi > 0 {/'" \
  "a_throne_room_s_pick_above_an_estate_keeps_the_record"
expect heir_ask_unsure_above_a_throne_room_with_picks_left "test result: FAILED" \
  "edit src/selfcheck.rs 's/            if p\.open\.card == by && p\.asks_left\(\) && !may_end_unasked\(by\) \{\n                return HeirAsk::No;\n            \}\n//'" \
  "a_throne_room_s_pick_above_an_estate_keeps_the_record"
expect heir_ask_ignores_a_vassal_below_the_estate "test result: FAILED" \
  "edit src/selfcheck.rs 's/return if other \|\| below \{/return if other {/'" \
  "heir_ask_is_unsure_with_a_vassal_record_below_the_estate"
expect library_reads_printed_types "test result: FAILED" \
  "edit src/cards/dominion/library.rs 's/did\.card\.filter\(\|&c\| h\.state\(\)\.types_of\(c\)\.has\(Types::ACTION\)\)/did.card.filter(|\&c| crate::ids::info(h.state().id(c)).types.has(Types::ACTION))/'" \
  "library_may_set_aside_an_estate_only_in_the_buyer_s_turns"
expect no_action_buys_reads_printed_types "test result: FAILED" \
  "edit src/turn.rs 's/let action = s\.types_of\(k\)\.has\(Types::ACTION\);/let action = crate::ids::info(s.id(k)).types.has(Types::ACTION);/'" \
  "no_action_buys_refuses_an_estate_only_in_the_buyer_s_turns"
expect discard_aside_reads_printed_types "test result: FAILED" \
  "edit src/turn.rs 's/s\.types_of\(k\)\.has\(Types\(1 << a \| 1 << b\)\)/crate::ids::info(s.id(k)).types.has(Types(1 << a \| 1 << b))/'" \
  "discarding_the_actions_set_aside_takes_an_estate_only_in_the_buyer_s_turns"
expect fear_reads_printed_types "test result: FAILED" \
  "edit src/cards/nocturne/fear.rs 's/        s\.types_of\(a\)\.has\(Types::ACTION/        crate::ids::info(s.id(a)).types.has(Types::ACTION/'" \
  "fear_may_discard_an_estate_only_in_the_buyer_s_turns"
expect locusts_reads_printed_types "test result: FAILED" \
  "edit src/cards/nocturne/locusts.rs 's/let shares = s\.types_of\(card\)\.has\(s\.types_of\(self\.was\)\);/let shares = crate::ids::info(s.id(card)).types.has(crate::ids::info(s.id(self.was)).types);/'" \
  "locusts_may_gain_an_estate_only_in_the_buyer_s_turns"

# Traits (m1-traits): Reckless followed once; followed once in Throne Room's later plays; the Way
# followed twice; a returned card left in the discard pile too; the cards of a kind that stay
# returned; Cheap lowering every pile; a Trait accepted on a Victory pile; a game with a Trait
# encoded; the second time's frame left out of the bounds of the chain and of the innermost play;
# the self-check's record blind to the second time; the start of the second time not read.
expect reckless_followed_once "test result: FAILED" \
  "edit src/cards/plunder/reckless.rs 's/follow: 2, cheaper: 0/follow: 1, cheaper: 0/'" \
  "smithy_draws_twice_in_one_play_and_returns_to_its_pile"
expect reckless_followed_once_under_throne_room "test result: FAILED" \
  "edit src/turn.rs 's/(plan_play\(s, steps, me, played, plays_left - 1, repeats_last, repeats_last\);)/let held = s.landscapes; s.landscapes.traits = crate::state::Inline::filled((played, 0)); \$1 s.landscapes = held;/'" \
  "throne_room_on_a_reckless_card_is_two_plays_of_two selfcheck_runs_clean_with_the_traits"
expect the_way_followed_twice "test result: FAILED" \
  "edit src/card.rs 's/(let ran = crate::cards::Impl::of\(way\)\.is_some_and\(\|w\| w\.way\(self\.s, self\.steps, me\)\);)/\$1 if crate::turn::follow(self.s, me.card()) > 1 { let _ = crate::cards::Impl::of(way).map(|w| w.way(self.s, self.steps, me)); }/'" \
  "the_way_is_followed_once_and_the_card_returns"
expect returned_card_also_in_the_discard_pile "test result: FAILED" \
  "edit src/zones.rs 's/(for _ in 0\.\.n \{\s*self\.supply\.put\(card\);\s*\})/\$1 let o = \&mut self.own[p.index()]; o.discard = o.discard.with(card, o.discard.get(card) + n);/'" \
  "row_return_from_play selfcheck_runs_clean_with_the_traits"
expect a_staying_card_returned "test result: FAILED" \
  "edit src/turn.rs 's/Move::ReturnFromPlay\(hosts, pile\)/Move::ReturnFromPlay(Default::default(), pile)/'" \
  "caravan_draws_twice_now_and_twice_next_turn_then_returns"
expect cheap_lowers_every_pile "test result: FAILED" \
  "edit src/state.rs 's/filter\(move \|&&\(pile, _\)\| pile == self\.pile_of\(s\)\)/filter(move |\&\&(pile, _)| pile == self.pile_of(s) || true)/'" \
  "the_cards_of_the_pile_cost_one_less_and_never_below_zero"
expect trait_on_a_victory_pile_accepted "test result: FAILED" \
  "edit src/setup.rs 's/self\.piles\.as_slice\(\)\.contains\(&c\) && \(t\.has\(Types::ACTION\) \|\| t\.has\(Types::TREASURE\)\)/self.piles.as_slice().contains(\&c) \&\& t.0 != 0/'" \
  "setup_refuses_a_pile_the_trait_cannot_take"
expect setup_refuses_a_trait_again "test result: FAILED" \
  "edit src/encode.rs 's/\n    fits\(ZONES\.iter\(\)\.map/\n    if obs.traits().next().is_some() { return fits(DECK + 1); }\n    fits(ZONES.iter().map/'" \
  "a_kingdom_with_each_trait_is_played_to_the_end"
expect second_time_missing_from_the_chain_bound "test result: FAILED" \
  "edit src/setup.rs 's/ \+ self\.again_levels\(table, &plays\)//'" \
  "the_deepest_chain_reaches_the_stack_bound"
expect record_blind_to_the_second_time "test result: FAILED" \
  "edit src/selfcheck.rs 's/1 \+ u8::from\(asking\.is_some\(\) && asking == self\.reckless\)/{ let _ = asking; 1 }/'" \
  "the_kit_s_random_turns_with_reckless_agree_with_the_engine"
expect second_time_not_read "test result: FAILED" \
  "edit src/obscheck.rs 's/if follow < crate::turn::follow\(s, me\.card\) \{/if false {/'" \
  "a_reckless_card_s_second_time_and_its_return_are_read"
expect second_time_read_with_a_hidden_count "test result: FAILED" \
  "edit src/obscheck.rs 's/cards: one\(me\.card\), moved: 0, at: None \};/cards: one(me.card), moved: s.zones.own[me.owner().index()].hand.iter().count() as _, at: None };/'" \
  "the_start_of_a_second_time_alone_tells_two_worlds_apart"

# Tomb and Pooka (m1-tomb-pooka): Tomb never fired; its token to the possessor; its token only on
# the trasher's own turn; one window for the cards trashed at once; those windows left out of the
# stack bound; the Heirloom added without removing a Copper; the replaced Coppers taken from the
# pile; Pooka's choice open to Cursed Gold; four cards drawn after no trash; Cursed Gold in "play
# all"; a game with Tomb encoded; the self-check's records blind to the tokens and to the starting
# decks.
expect tomb_never_fired "test result: FAILED" \
  "edit src/turn.rs 's/imp\.fire\(i, &\*s, steps, fired\);/let _ = (imp, i);/'" \
  "chapel_gives_a_token_for_each_of_four_cards selfcheck_runs_clean_with_tomb_and_pooka"
expect tomb_s_token_to_the_possessor "test result: FAILED" \
  "edit src/turn.rs 's/(Counter::VpTokens\(p, n\) => \{)/\$1 let p = if p == s.turn.player { s.turn.controller } else { p };/'" \
  "a_possessed_player_takes_and_keeps_the_tokens_of_cards_that_come_back"
expect tomb_only_on_the_trasher_s_turn "test result: FAILED" \
  "edit src/turn.rs 's/(Counter::VpTokens\(p, n\) => \{)/\$1 let n = if p == s.turn.player { n } else { 0 };/'" \
  "the_victim_of_a_bandit_takes_the_token"
expect one_window_for_the_cards_trashed_at_once "test result: FAILED" \
  "edit src/turn.rs 's/if n > 1 \{\n(\s+)\/\/ The marks/if n > 99 {\n\$1\/\/ The marks/'" \
  "every_card_moves_first_then_each_has_its_own_window selfcheck_runs_clean_with_tomb_and_pooka"
expect tomb_s_windows_missing_from_the_stack_bound "test result: FAILED" \
  "edit src/setup.rs 's/min\(windows\)/min(1)/'" \
  "tomb_and_pooka_bounds_and_the_kingdoms_setup_refuses"
expect heirloom_without_removing_a_copper "test result: FAILED" \
  "edit src/setup.rs 's/coppers -= 1;/coppers -= 0;/'" \
  "each_player_starts_with_the_heirloom_in_place_of_a_copper selfcheck_runs_clean_with_tomb_and_pooka"
expect replaced_coppers_taken_from_the_pile "test result: FAILED" \
  "edit src/setup.rs 's/\{ coppers \* Player::COUNT as u8 \}/{ STARTING_COPPER * Player::COUNT as u8 }/'" \
  "each_player_starts_with_the_heirloom_in_place_of_a_copper selfcheck_runs_clean_with_tomb_and_pooka"
expect pooka_trashes_a_cursed_gold "test result: FAILED" \
  "edit src/cards/nocturne/pooka.rs 's/ && s\.id\(c\) != id::CURSED_GOLD//'" \
  "cursed_gold_alone_cannot_be_trashed"
expect pooka_draws_after_no_trash "test result: FAILED" \
  "edit src/cards/nocturne/pooka.rs 's/let Some\(card\) = a else \{ return \};/let Some(card) = a else { h.plan().draw(self.owner, 4); return };/'" \
  "a_treasure_is_trashed_for_four_cards_or_nothing_happens"
expect play_all_plays_cursed_gold "test result: FAILED" \
  "edit src/cards/nocturne/cursed_gold.rs 's/Autoplay::Unsafe/Autoplay::Safe/'" \
  "played_it_gives_three_coins_and_a_curse_and_play_all_never_plays_it"
expect tomb_game_encoded "test result: FAILED" \
  "edit src/encode.rs 's/find\(\|&c\| in_game\(c\)\)/find(|\&c| *c != id::TOMB \&\& in_game(c))/'" \
  "a_game_with_tomb_is_refused_by_the_encoding_and_one_with_pooka_is_not"
expect trash_record_blind_to_the_tokens "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(tokens != owed\)\.then/(tokens.len() != owed.len()).then/'" \
  "the_trash_record_reports_a_wrong_token_and_a_wrong_trash"
expect start_check_blind_to_the_decks "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(coppers, estates\) != \(7 - heirlooms, 3\) \|\| cards_of\(s, p\)\.total\(\) != 10/false/'" \
  "the_start_check_reports_a_wrong_deck_and_an_heirloom_in_the_supply"
# The turn and the Traits in the row. The first two write a fact only one
# player knows into a field of the turn: the encoding takes it from the viewer's own hand, or
# the observation takes it from the other player's hand, and the two rows of one state differ.
expect turn_field_holds_a_fact_of_the_viewer_s_own "test result: FAILED" \
  "edit src/encode.rs 's/row\[f::TURN_POTIONS\.offset\] = i16::from\(obs\.potions\(\)\);/row[f::TURN_POTIONS.offset] = i16::from(obs.known(Zone::Hand(obs.viewer()), kinds.as_slice()[0]));/'" \
  "a_row_holds_each_field_of_the_turn_for_both_players"
expect observation_reads_the_other_hand_into_the_coins "test result: FAILED" \
  "edit src/observe.rs 's/(\n        Observation \{\n            viewer,)/\n        masked.turn.coins = u16::from(self.zones.count(Loc::Hand(other), Slot::FIRST));\$1/'" \
  "two_worlds_the_viewer_cannot_tell_apart both_players_rows_hold_the_turn a_row_holds_each_field_of_the_turn"
expect row_wraps_the_turn_s_coins "test result: FAILED" \
  "edit src/encode.rs 's/int\(obs\.coins\(\), \"the turn.s coins\"\)\?/obs.coins() as i16/'" \
  "a_row_holds_each_field_of_the_turn_for_both_players"
expect row_calls_a_possessed_turn_ordinary "test result: FAILED" \
  "edit src/encode.rs 's/\(_, true\) => POSSESSED_TURN,/(_, true) => ORDINARY_TURN,/'" \
  "a_row_holds_each_field_of_the_turn_for_both_players"
expect row_drops_the_plays_of_the_way_s_card "test result: FAILED" \
  "edit src/encode.rs 's/row\[at\] = i16::from\(n\);/if at != f::MOUSE_PLAYED.offset {\n            row[at] = i16::from(n);\n        }/'" \
  "a_row_counts_the_plays_of_the_way_s_card"
expect row_names_no_pile_for_a_trait "test result: FAILED" \
  "edit src/encode.rs 's/on_piles\[j\] = card_number\(card\);/let _ = (j, card);/'" \
  "a_game_with_a_trait_is_accepted_and_its_row_names"
# The decision in progress and what the other player knows, in the row: the other player's hand read
# as what that player knows of the viewer's, the picks left out, the modes chosen shown to the other
# player, and the deck cards the viewer has seen in place of those the other has.
expect observation_reads_the_other_hand_into_the_marks "test result: FAILED" \
  "edit src/observe.rs 's/(\n        Observation \{\n            viewer,)/\n        masked.zones.own[viewer.index()].hand_seen = self.zones.own[other.index()].hand;\$1/'" \
  "two_worlds_the_viewer_cannot_tell_apart"
expect row_drops_the_picks "test result: FAILED" \
  "edit src/encode.rs 's/\n    kind_counts\(row, &f::PICKED, ids, obs\.picked\(\)\);//'" \
  "a_row_holds_the_cards_already_picked"
expect observation_shows_the_modes_chosen_to_both "test result: FAILED" \
  "edit src/observe.rs 's/\n        masked\.answers\.keep_only\(viewer\);//'" \
  "a_row_holds_the_modes_chosen"
expect modes_chosen_shared_with_an_effect_inside "test result: FAILED" \
  "edit src/answers.rs 's/position\(\|a\| \(a\.floor, a\.card, a\.by\) == \(floor, card, by\)\)/position(|a| (a.card, a.by) == (card, by))/'" \
  "an_effect_inside_another_has_modes_of_its_own"
expect modes_chosen_outlive_the_effect "test result: FAILED" \
  "edit src/answers.rs 's/if own\.any\(\|f\| f\.card\(\)\.is_some\(\)\)/if own.any(|_| true) || stack.len() > a.floor.into()/'" \
  "an_effect_inside_another a_second_play_starts a_boon_received_twice"
expect modes_chosen_kept_by_the_effect_below "test result: FAILED" \
  "edit src/answers.rs 's/f => f\.card\(\) == Some\(card\),/f => f.card().is_some(),/'" \
  "a_boon_received_twice_is_two_effects"
expect modes_chosen_are_the_turn_player_s "test result: FAILED" \
  "edit src/frame.rs 's/let by = s\.actor\(a\.subject\);/let by = s.turn.player;/'" \
  "the_modes_are_of_the_player_who_chose"
expect row_forgets_the_order_of_the_plays_owed "test result: FAILED" \
  "edit src/encode.rs 's/\n        before \+= usize::from\(n\);//'" \
  "a_row_holds_the_order_of"
expect observation_calls_what_the_viewer_saw_shown "test result: FAILED" \
  "edit src/observe.rs 's/seen\.by\(self\.viewer\.other\(\)\)/seen.by(self.viewer)/'" \
  "a_row_holds_which_top_cards a_row_holds_what_the_other_player_knows"
# Seaside, pool 40.
expect bazaar_gives_one_action "test result: FAILED" \
  "edit src/cards/seaside/bazaar.rs 's/p\.add_actions\(2\);/p.add_actions(1);/'" \
  "cards::seaside::bazaar::"
expect fishing_village_owes_nothing "test result: FAILED" \
  "edit src/cards/seaside/fishing_village.rs 's/p\.at_next_turn\(me, NextTurn\);/let _ = NextTurn;/'" \
  "cards::seaside::fishing_village::"
expect merchant_ship_pays_one_next_turn "test result: FAILED" \
  "edit src/cards/seaside/merchant_ship.rs 's/h\.plan\(\)\.add_coins\(2\);/h.plan().add_coins(1);/'" \
  "cards::seaside::merchant_ship::"
expect wharf_gives_no_buy_next_turn "test result: FAILED" \
  "edit src/cards/seaside/wharf.rs 's/(p\.draw\(f\.player, 2\);\n        )p\.add_buys\(1\);/\$1/'" \
  "cards::seaside::wharf::"
expect cutpurse_reveals_instead_of_discarding "test result: FAILED" \
  "edit src/cards/seaside/cutpurse.rs 's/p\.discard\(victim, copper, Loc::Hand\(victim\)\)/p.reveal_hand(victim)/'" \
  "cards::seaside::cutpurse::"
expect salvager_pays_one_coin "test result: FAILED" \
  "edit src/cards/seaside/salvager.rs 's/p\.add_coins\(coins\);/p.add_coins(coins.min(1));/'" \
  "cards::seaside::salvager::"
expect warehouse_discards_two "test result: FAILED" \
  "edit src/cards/seaside/warehouse.rs 's/min\(3\) as u8/min(2) as u8/'" \
  "cards::seaside::warehouse::"
expect lookout_discards_nothing "test result: FAILED" \
  "edit src/cards/seaside/lookout.rs 's/p\.ask\(DiscardOne \{ owner: self\.owner \}\);//'" \
  "cards::seaside::lookout::"
expect lookout_shows_the_cards_it_looks_at "test result: FAILED" \
  "edit src/cards/seaside/lookout.rs 's/p\.look_top\(me\.owner\(\), 3\);/p.reveal_in_place(me.owner(), 3);/'" \
  "cards::seaside::lookout::"
expect sea_chart_takes_any_card "test result: FAILED" \
  "edit src/cards/seaside/sea_chart.rs 's/is_some_and\(\|k\| s\.count\(Loc::InPlay\(self\.owner\), k\) > 0\)/is_some()/'" \
  "cards::seaside::sea_chart::"
expect tactician_owes_with_an_empty_hand "test result: FAILED" \
  "edit src/cards/seaside/tactician.rs 's/if h\.hand_size\(me\.owner\(\)\) == 0 \{/if h.hand_size(me.owner()) == u16::MAX {/'" \
  "cards::seaside::tactician::"
expect sea_witch_curses_nobody "test result: FAILED" \
  "edit src/cards/seaside/sea_witch.rs 's/p\.attack_others\(me, Hit\);/let _ = Hit;/'" \
  "cards::seaside::sea_witch::"
expect tide_pools_discards_one "test result: FAILED" \
  "edit src/cards/seaside/tide_pools.rs 's/min\(2\) as u8/min(1) as u8/'" \
  "cards::seaside::tide_pools::"
expect astrolabe_left_out_of_play_all "test result: FAILED" \
  "edit src/cards/seaside/astrolabe.rs 's/Autoplay::Safe;/Autoplay::Unsafe;/'" \
  "cards::seaside::astrolabe::"
expect island_keeps_the_card_from_hand "test result: FAILED" \
  "edit src/cards/seaside/island.rs 's/h\.plan\(\)\.hand_to_island_mat\(self\.owner, card\);/let _ = (h, card);/'" \
  "cards::seaside::island::"
expect island_mat_left_out_of_the_score "test result: FAILED" \
  "edit src/turn.rs 's/(for \(k, n\) in s\.zones\.owned\(p\)\.iter\(\) \{\n)/\$1            let n = n - s.zones.count(crate::zones::Loc::IslandMat(p), k);\n/'" \
  "cards::seaside::island::"
expect native_village_takes_nothing "test result: FAILED" \
  "edit src/cards/seaside/native_village.rs 's/h\.plan\(\)\.village_to_hand\(self\.owner\)/h.plan().top_to_village(self.owner)/'" \
  "cards::seaside::native_village::"
expect native_village_mat_shown_to_the_other_player "test result: FAILED" \
  "edit src/observe.rs 's/let hidden_village = hide_mat\(&mut o\.village, &o\.village_seen, &mut unknown\);/let hidden_village = 0;/'" \
  "the_card_on_the_mat_is_hidden_from_the_other_player"
expect haven_returns_in_the_possessor_s_turn "test result: FAILED" \
  "edit src/turn.rs 's/if owes && e\.stands_in\(self\) && e\.frame\.is_some_and/let p = if matches!(e.frame, Some(f) if f.card() == Some(id::HAVEN)) { s.turn.controller } else { self.player };\n            if owes \&\& e.player == p \&\& e.when == self.when \&\& e.frame.is_some_and/'" \
  "cards::seaside::haven::"
expect haven_card_set_aside_face_up "test result: FAILED" \
  "edit src/zones.rs 's/\n            \| Move::SetAsideDown\(\.\.\)//; s/\| Move::ToMat\(\.\.\) => Vis::Public,/| Move::ToMat(..) | Move::SetAsideDown(..) => Vis::Public,/'" \
  "which_card_waits_is_hidden_from_the_other_player"
expect returned_card_of_a_group_told_to_who_had_seen_it "test result: FAILED" \
  "edit src/zones.rs 's/self\.forget_waiting\(group, p\.other\(\)\);//'" \
  "which_of_two_seen_cards_returned_first_is_its_owner_s_to_know"
expect possessor_s_own_pick_forgets_the_others "test result: FAILED" \
  "edit src/zones.rs 's/!l\.by\(p\.other\(\)\) && !told/!told/'" \
  "a_possessor_who_picks_the_return_keeps_knowing_the_others"
expect possessor_does_not_look_at_stranded_cards "test result: FAILED" \
  "edit src/turn.rs 's/apply\(s, p, Move::LookMat\(Loc::Stranded\(p\)\), chance\);//'" \
  "a_possessor_looks_at_a_card_stranded_in_an_earlier_turn"
expect treasure_map_paid_after_one_trash "test result: FAILED" \
  "edit src/cards/seaside/treasure_map.rs 's/if self\.this && did\.moved > 0 \{/if did.moved > 0 {/'" \
  "cards::seaside::treasure_map::"
expect treasure_map_gains_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/seaside/treasure_map.rs 's/GainTo::DeckTop/GainTo::Discard/'" \
  "cards::seaside::treasure_map::"
expect mat_record_drops_a_map_at_a_decision "test result: FAILED" \
  "edit src/selfcheck/mats.rs 's/let mut run = self\.run;/let mut run = Run::Out;/'" \
  "two_maps_trashed_around_a_decision_are_read_as_a_pair"

# Dark Ages, pool 43.
expect altar_gains_up_to_four "test result: FAILED" \
  "edit src/cards/dark_ages/altar.rs 's/Cost::coins\(5\)/Cost::coins(4)/'" \
  "cards::dark_ages::altar::"
expect armory_gains_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/dark_ages/armory.rs 's/card, GainTo::DeckTop\);/card, GainTo::Discard);/'" \
  "cards::dark_ages::armory::"
expect count_trashes_one_card_of_the_hand "test result: FAILED" \
  "edit src/turn.rs 's/for _ in 0\.\.s\.zones\.count\(from, k\) \{/for _ in 0..1 {/'" \
  "cards::dark_ages::count::"
expect window_each_opens_two_at_most "test result: FAILED" \
  "edit src/turn.rs 's/card, n: n - 1, more \}/card, n: 1, more }/'" \
  "cards::dark_ages::count::"
expect count_gains_no_copper "test result: FAILED" \
  "edit src/cards/dark_ages/count.rs 's/p\.gain\(owner, copper, GainTo::Discard\);/let _ = copper;/'" \
  "cards::dark_ages::count::"
expect forager_counts_copies "test result: FAILED" \
  "edit src/cards/dark_ages/forager.rs 's/n \+= u8::from\(s\.types_of\(k\)\.has\(Types::TREASURE\)\)/n += u8::from(s.types_of(k).has(Types::TREASURE)) * s.count(Loc::Trash, k)/'" \
  "cards::dark_ages::forager::"
expect ironmonger_draws_nothing_for_a_victory_card "test result: FAILED" \
  "edit src/cards/dark_ages/ironmonger.rs 's/p\.draw\(self\.owner, 1\);//'" \
  "cards::dark_ages::ironmonger::"
expect ironmonger_draws_the_card_below "test result: FAILED" \
  "edit src/cards/dark_ages/ironmonger.rs 's/Fate::Back => p\.put_back\(self\.owner\)/Fate::Back => p.add_actions(0)/'" \
  "cards::dark_ages::ironmonger::"
expect junk_dealer_gives_no_coin "test result: FAILED" \
  "edit src/cards/dark_ages/junk_dealer.rs 's/p\.add_coins\(1\);//'" \
  "cards::dark_ages::junk_dealer::"
expect poor_house_takes_one_coin_at_most "test result: FAILED" \
  "edit src/cards/dark_ages/poor_house.rs 's/\.lose_coins\(n\);/.lose_coins(n.min(1));/'" \
  "cards::dark_ages::poor_house::"
expect sage_leaves_the_cards_shown_set_aside "test result: FAILED" \
  "edit src/cards/dark_ages/sage.rs 's/p\.discard_aside\(owner\);//'" \
  "cards::dark_ages::sage::"
expect sage_takes_a_card_of_cost_two "test result: FAILED" \
  "edit src/cards/dark_ages/sage.rs 's/coins >= 3/coins >= 2/'" \
  "cards::dark_ages::sage::"
expect scavenger_leaves_the_deck "test result: FAILED" \
  "edit src/cards/dark_ages/scavenger.rs 's/h\.plan\(\)\.deck_to_discard\(self\.owner\);//'" \
  "cards::dark_ages::scavenger::"
expect storeroom_draws_one "test result: FAILED" \
  "edit src/cards/dark_ages/storeroom.rs 's/p\.draw\(self\.owner, n\);/p.draw(self.owner, n.min(1));/'" \
  "cards::dark_ages::storeroom::"
expect vagrant_leaves_victory_cards "test result: FAILED" \
  "edit src/cards/dark_ages/vagrant.rs 's/Types::VICTORY\]/Types::TREASURE]/'" \
  "cards::dark_ages::vagrant::"
expect wandering_minstrel_shows_the_order_put_back "test result: FAILED" \
  "edit src/cards/dark_ages/wandering_minstrel.rs 's/owner, card, at, shown\)/owner, card, at, at + 1)/'" \
  "cards::dark_ages::wandering_minstrel::"
expect owed_record_blind_to_the_counts "test result: FAILED" \
  "edit src/selfcheck.rs 's/if held != owed \{/if held.len() > 9 && owed.len() > 9 {/'" \
  "the_owed_record_reports_a_wrong_count_and_a_card_gone"
# The records read from the public log: a second play a Throne Room out of play gives counted as
# owed; a Royal Carriage's replay taken for that second play; the pick of a replayed Throne Room
# asked in the name of the play below it; Tactician's discard not read; a play by the Way counted;
# the first turn a step starts not compared, and only the last one kept; a replay the record cannot
# tell not counted. And pool 0 taken for the smallest pool.
expect owed_record_counts_a_lost_second_play "test result: FAILED" \
  "edit src/selfcheck.rs 's/lost = self\.picks\[i\]\.1;/lost \&= self.picks[i].1;/'" \
  "a_second_play_by_a_throne_room_out_of_play_owes_nothing"
expect owed_record_takes_a_replay_for_the_second_play "test result: FAILED" \
  "edit src/selfcheck.rs 's/ && !replay \{/ \&\& (!replay || true) {/'" \
  "a_second_play_by_a_throne_room_out_of_play_owes_nothing"
expect replayed_throne_room_s_pick_read_as_its_host_s "test result: FAILED" \
  "edit src/frame.rs 's/EngineFrame::Resolved \{ me, \.\. \} \| EngineFrame::NextPlay \{ me, \.\. \}/EngineFrame::Resolved { me, .. }/'" \
  "a_second_play_by_a_throne_room_out_of_play_owes_nothing"
expect owed_record_reads_no_discard_of_tactician_s "test result: FAILED" \
  "edit src/selfcheck.rs 's/\[id::TACTICIAN, id::HAVEN\]\.iter/[id::HAVEN].iter/'" \
  "a_second_play_by_a_throne_room_out_of_play_owes_nothing"
expect owed_record_counts_a_play_by_the_way "test result: FAILED" \
  "edit src/selfcheck.rs 's/if card != id::TACTICIAN \&\& card != id::BARGE \{/if card != id::TACTICIAN \&\& card != id::BARGE \&\& false {/'" \
  "a_play_followed_in_the_step_that_starts_the_next_turn_is_owed"
expect owed_record_credits_another_card_s_play_to_the_throne_room "test result: FAILED" \
  "edit src/selfcheck.rs 's/let its_own = how == Play::Again \|\| !k\.entered;/let its_own = true;/'" \
  "the_owed_record_keeps_a_throne_room_only_for_its_own_plays"
expect way_record_allows_no_first_mate_draw "test result: FAILED" \
  "edit src/selfcheck.rs 's/!\(due\.mate \&\& has == drawn_up\)/!(due.mate \&\& has == drawn_up \&\& false)/'" \
  "the_way_record_allows_the_cards_first_mate_draws_up_to"
expect owed_record_owes_for_a_plain_way "test result: FAILED" \
  "edit src/selfcheck.rs 's/if way != id::WAY_OF_THE_MOUSE && s\.has_way\(\) \{\n                self\.used_a_way\(\);/if way != id::WAY_OF_THE_MOUSE \&\& false {\n                self.used_a_way();/'" \
  "a_throne_room_is_not_kept_for_a_duration_played_by_a_plain_way"
expect way_record_reads_the_hand_after_clean_up "test result: FAILED" \
  "edit src/selfcheck.rs 's/s\.turn\.phase == Phase::Cleanup \{\n                    \(has\[2\]/false {\n                    (has[2]/'" \
  "the_way_record_reads_no_hand_after_clean_up"
expect started_turn_not_compared "test result: FAILED" \
  "edit src/selfcheck.rs 's/turns\.iter\(\)\.find_map/turns.iter().skip(1).find_map/'" \
  "a_play_followed_in_the_step_that_starts_the_next_turn_is_owed"
expect only_the_last_started_turn_kept "test result: FAILED" \
  "edit src/frame.rs 's/self\.started\.push\(/self.started.clear();\n            self.started.push(/'" \
  "a_turn_that_passes_within_a_step_is_compared"
expect opened_turn_not_compared "test result: FAILED" \
  "edit src/selfcheck.rs 's/steps\.take_opened\(\)\.iter\(\)\.find_map/steps.take_opened().iter().skip(1).find_map/'" \
  "the_step_that_closes_the_start_of_turn_window_is_compared"
expect opened_hand_not_compared "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(now\.hand != hand\)\.then/(now.hand != hand \&\& false).then/'" \
  "what_a_turn_opens_with_is_compared_with_what_it_owed"
expect opened_hand_discards_past_the_hand "test result: FAILED" \
  "edit src/selfcheck.rs 's/let gone = discarded\.min\(hand\);/let gone = discarded;/'" \
  "what_a_turn_opens_with_is_compared_with_what_it_owed"
expect opened_reads_the_next_turn_s_choices "test result: FAILED" \
  "edit src/selfcheck.rs 's/n == number\)\.map/n >= number).map/'" \
  "what_a_turn_opens_with_is_compared_with_what_it_owed"
expect debt_paid_in_the_window_not_read "test result: FAILED" \
  "edit src/selfcheck.rs 's/now\.coins \+ at\.debt - now\.debt/now.coins/'" \
  "what_a_turn_opens_with_is_compared_with_what_it_owed"
expect untold_replay_not_counted "test result: FAILED" \
  "edit src/selfcheck.rs 's/Some\(card\) => played\(&before, before\.turn\.player, card, 1, &mut plays\),/Some(_) => {}/'" \
  "a_replay_the_record_cannot_tell_is_read_from_the_log"

# Menagerie Ways (m2-menagerie-ways): one mistake a Way, and setup's refusals.
expect way_ox_gives_one_action "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_ox.rs 's/add_actions\(2\)/add_actions(1)/'" \
  "cards::menagerie::way_of_the_ox::"
expect way_sheep_gives_one_coin "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_sheep.rs 's/add_coins\(2\)/add_coins(1)/'" \
  "cards::menagerie::way_of_the_sheep::"
expect way_mole_draws_two "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_mole.rs 's/p\.draw\(me\.owner\(\), 3\)/p.draw(me.owner(), 2)/'" \
  "cards::menagerie::way_of_the_mole::"
expect way_owl_draws_to_seven "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_owl.rs 's/6u16\.saturating_sub/7u16.saturating_sub/'" \
  "cards::menagerie::way_of_the_owl::"
expect way_rat_discards_any_card "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_rat.rs 's/s\.types_of\(c\)\.has\(Types::TREASURE\)/c != self.copy/'" \
  "cards::menagerie::way_of_the_rat::"
expect way_squirrel_draws_one "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_squirrel.rs 's/draw\(f\.player, 2\)/draw(f.player, 1)/'" \
  "cards::menagerie::way_of_the_squirrel::"
expect way_record_blind_to_buys "test result: FAILED" \
  "edit src/selfcheck.rs 's/pile, u16::from\(s\.turn\.buys\)\]/pile, 0]/'" \
  "the_way_record_reports_a_buy_too_many"
expect owl_shows_its_draw "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_owl.rs 's/\.draw_up\(me\.owner\(\), short as u8\)/.reveal_top(me.owner(), short as u8)/'" \
  "way_of_the_owl::tests::the_other_player_does_not_learn_the_draw"
expect setup_allows_two_ways "test result: FAILED" \
  "edit src/setup.rs 's/\(ways\.next\(\), ways\.next\(\)\)/(ways.next(), None::<CardId>)/'" \
  "cards::menagerie::way_of_the_rat::"
# The seven plain Ways of pool 62, and the records of a card one sends back.
expect way_otter_draws_one "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_otter.rs 's/draw\(me\.owner\(\), 2\)/draw(me.owner(), 1)/'" \
  "cards::menagerie::way_of_the_otter::"
expect way_otter_draws_three "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_otter.rs 's/draw\(me\.owner\(\), 2\)/draw(me.owner(), 3)/'" \
  "cards::menagerie::way_of_the_otter::"
expect way_pig_gives_no_action "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_pig.rs 's/p\.add_actions\(1\);//'" \
  "cards::menagerie::way_of_the_pig::"
expect way_pig_draws_two "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_pig.rs 's/draw\(me\.owner\(\), 1\)/draw(me.owner(), 2)/'" \
  "cards::menagerie::way_of_the_pig::"
expect way_monkey_gives_no_buy "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_monkey.rs 's/p\.add_buys\(1\);//'" \
  "cards::menagerie::way_of_the_monkey::"
expect way_monkey_gives_two_coins "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_monkey.rs 's/add_coins\(1\)/add_coins(2)/'" \
  "cards::menagerie::way_of_the_monkey::"
expect way_mule_gives_no_action "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_mule.rs 's/p\.add_actions\(1\);//'" \
  "cards::menagerie::way_of_the_mule::"
expect way_mule_gives_no_coin "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_mule.rs 's/p\.add_coins\(1\);//'" \
  "cards::menagerie::way_of_the_mule::"
expect way_goat_trashes_nothing "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_goat.rs 's/h\.plan\(\)\.trash\([^;]*;/let _ = (h, card);/'" \
  "cards::menagerie::way_of_the_goat::"
expect way_goat_asks_from_the_supply "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_goat.rs 's/Among::hand\(self\.owner\)/Among::supply()/'" \
  "cards::menagerie::way_of_the_goat::"
expect way_horse_draws_one "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_horse.rs 's/draw\(me\.owner\(\), 2\)/draw(me.owner(), 1)/'" \
  "cards::menagerie::way_of_the_horse::"
expect way_horse_stays_in_play "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_horse.rs 's/p\.to_pile\(me\);//'" \
  "cards::menagerie::way_of_the_horse::"
expect way_butterfly_gains_two_more "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_butterfly.rs 's/plus\(1\)/plus(2)/'" \
  "cards::menagerie::way_of_the_butterfly::"
expect way_butterfly_keeps_the_card "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_butterfly.rs 's/p\.to_pile\(self\.me\);//'" \
  "cards::menagerie::way_of_the_butterfly::"
expect way_butterfly_offers_a_card_with_no_pile "test result: FAILED" \
  "edit src/state.rs 's/self\.zones\.has_pile\(rec\.card\(\)\)/self.zones.has_pile(rec.card()) || true/'" \
  "cards::menagerie::way_of_the_butterfly::"
expect way_butterfly_compares_printed_costs "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_butterfly.rs 's/s\.cost_of\(card\) == s\.cost_of\(self\.returned\)\.plus\(1\)/crate::ids::info(s.id(card)).cost == crate::ids::info(s.id(self.returned)).cost.map(|c| c.plus(1))/'" \
  "cards::menagerie::way_of_the_butterfly::"
expect way_sends_back_a_card_with_no_pile "test result: FAILED" \
  "edit src/turn.rs 's/if to == Loc::Supply && !s\.can_return\(me\) => none/if false => none/'" \
  "cards::menagerie::way_of_the_horse::"
expect setup_allows_a_duration_to_be_sent_back "test result: FAILED" \
  "edit src/setup.rs 's/if lasting && REPEATS/if false \&\& lasting \&\& REPEATS/'" \
  "cards::menagerie::way_of_the_horse::"
expect island_record_counts_a_sent_back_island "test result: FAILED" \
  "edit src/selfcheck/mats.rs 's/of == \(p, id::ISLAND\)/false/'" \
  "the_records_follow_a_card_a_way_sends_back"
expect reckless_record_forgets_a_sent_back_card "test result: FAILED" \
  "edit src/selfcheck.rs 's/let gone = gone \+ self\.sent;/let gone = gone;/'" \
  "the_records_follow_a_card_a_way_sends_back"
# Alchemy (m2-alchemy-a): one or two mistakes a card, and the self-check's records of the Stone's
# coins and of the Potions made blind.
expect familiar_curse_to_the_hand "test result: FAILED" \
  "edit src/cards/alchemy/familiar.rs 's/curse, GainTo::Discard\)/curse, GainTo::Hand)/'" \
  "cards::alchemy::familiar::"
expect familiar_draws_two "test result: FAILED" \
  "edit src/cards/alchemy/familiar.rs 's/p\.draw\(me\.owner\(\), 1\);/p.draw(me.owner(), 2);/'" \
  "cards::alchemy::familiar::"
expect university_takes_a_potion_cost "test result: FAILED" \
  "edit src/cards/alchemy/university.rs 's/s\.cost_of\(card\)\.le\(Cost::coins\(5\)\)/s.cost_of(card).coins <= 5/'" \
  "cards::alchemy::university::"
expect university_asks_with_nothing_to_gain "test result: FAILED" \
  "edit src/cards/alchemy/university.rs 's/a\.map_or_else\(\|\| s\.any\(Loc::Supply, &\|k\| gainable\(s, k\)\), \|k\| gainable\(s, k\)\)/a.is_none_or(|k| gainable(s, k))/'" \
  "cards::alchemy::university::"
expect crossroads_gives_actions_every_time "test result: FAILED" \
  "edit src/cards/hinterlands/crossroads.rs 's/<= 1;/<= 99;/'" \
  "cards::hinterlands::crossroads::"
expect margrave_cuts_to_four "test result: FAILED" \
  "edit src/cards/hinterlands/margrave.rs 's/if n > 3 \{/if n > 4 {/'" \
  "cards::hinterlands::margrave::"
expect oasis_gives_no_coin "test result: FAILED" \
  "edit src/cards/hinterlands/oasis.rs 's/p\.add_coins\(1\)/p.add_coins(0)/'" \
  "cards::hinterlands::oasis::"
expect stables_draws_two "test result: FAILED" \
  "edit src/cards/hinterlands/stables.rs 's/p\.draw\(self\.owner, 3\)/p.draw(self.owner, 2)/'" \
  "cards::hinterlands::stables::"
expect spice_merchant_gives_one_coin "test result: FAILED" \
  "edit src/cards/hinterlands/spice_merchant.rs 's/p\.add_coins\(2\)/p.add_coins(1)/'" \
  "cards::hinterlands::spice_merchant::"
expect wheelwright_gains_any_type "test result: FAILED" \
  "edit src/cards/hinterlands/wheelwright.rs 's/s\.types_of\(card\)\.has\(Types::ACTION\) && //'" \
  "cards::hinterlands::wheelwright::"
expect witchs_hut_curses_for_one_action "test result: FAILED" \
  "edit src/cards/hinterlands/witch_s_hut.rs 's/Types::ACTION\) == 2/Types::ACTION) >= 1/'" \
  "cards::hinterlands::witch_s_hut::"
expect jack_fills_to_four "test result: FAILED" \
  "edit src/cards/hinterlands/jack_of_all_trades.rs 's/5u16\.saturating_sub/4u16.saturating_sub/'" \
  "cards::hinterlands::jack_of_all_trades::"
expect develop_gains_two_more "test result: FAILED" \
  "edit src/cards/hinterlands/develop.rs 's/cost\.plus\(1\)/cost.plus(2)/'" \
  "cards::hinterlands::develop::"
expect cartographer_looks_at_three "test result: FAILED" \
  "edit src/cards/hinterlands/cartographer.rs 's/look_top\(me\.owner\(\), 4\)/look_top(me.owner(), 3)/'" \
  "cards::hinterlands::cartographer::"
expect scrap_record_reads_the_printed_cost "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/\(Asker::Card\(id::SCRAP\), 0, Choice::Card\(_\)\) => \{/(Asker::Card(id::SCRAP), 0, Choice::Card(card)) => {\n let named = info(card).cost.map(|x| (info(card).types, x));/'" \
  "a_scrap_after_a_highway_owes_one_pick_less"
expect turn_counts_blind_to_ways "test result: FAILED" \
  "edit src/selfcheck.rs 's/self\.counts\.see\(s, c\);//'" \
  "the_turn_s_costs_are_not_lowered_by_a_highway_played_by_a_plain_way"
expect highway_lowers_nothing "test result: FAILED" \
  "edit src/cards/hinterlands/highway.rs 's/p\.lower_costs\(1\)/p.lower_costs(0)/'" \
  "cards::hinterlands::highway::"
# The cards of pool 63.
expect bridge_lowers_nothing "test result: FAILED" \
  "edit src/cards/intrigue/bridge.rs 's/p\.lower_costs\(1\)/p.lower_costs(0)/'" \
  "cards::intrigue::bridge::"
expect mining_village_offered_after_its_trash "test result: FAILED" \
  "edit src/cards/intrigue/mining_village.rs 's/a == Fate::Keep \|\| s\.still_in_play\(self\.me\)/true/'" \
  "cards::intrigue::mining_village::"
expect nomads_pays_no_trash "test result: FAILED" \
  "edit src/cards/hinterlands/nomads.rs 's/Trigger \{ when: When::Trash, live: Live::Moved, optional: false, fire: paid \},//'" \
  "cards::hinterlands::nomads::"
expect nomads_pays_the_turn_of_another "test result: FAILED" \
  "edit src/cards/hinterlands/nomads.rs 's/if f\.player == h\.state\(\)\.turn_player\(\) \{/if true {/'" \
  "cards::hinterlands::nomads::"
expect nomads_leaves_the_token_out_of_turn "test result: FAILED" \
  "edit src/cards/hinterlands/nomads.rs 's/h\.plan\(\)\.coins_out_of_turn\(f\.player\);//'" \
  "cards::hinterlands::nomads::"
expect border_village_gains_at_its_own_cost "test result: FAILED" \
  "edit src/cards/hinterlands/border_village.rs 's/\.lt\(s\.cost_of\(self\.border\)\)/.le(s.cost_of(self.border))/'" \
  "cards::hinterlands::border_village::"
expect farmland_gains_a_farmland "test result: FAILED" \
  "edit src/cards/hinterlands/farmland.rs 's/ && s\.id\(card\) != id::FARMLAND//'" \
  "cards::hinterlands::farmland::"
expect inn_shuffles_any_card "test result: FAILED" \
  "edit src/cards/hinterlands/inn.rs 's/a\.is_none_or\(\|card\| s\.types_of\(card\)\.has\(Types::ACTION\)\)/true/'" \
  "cards::hinterlands::inn::"
expect inn_leaves_the_deck_as_it_was "test result: FAILED" \
  "edit src/cards/hinterlands/inn.rs 's/p\.shuffle_aside_into_deck\(self\.owner\);//'" \
  "cards::hinterlands::inn::"
expect inn_shows_the_discard_pile_to_both "test result: FAILED" \
  "edit src/cards/hinterlands/inn.rs 's/p\.look_discard\(f\.player\);/p.reveal_discard(f.player);/'" \
  "cards::hinterlands::inn::tests::the_rest_of_the_discard_pile_is_the_owner_s_to_know"
expect stack_bound_counts_one_cheap_souk "test result: FAILED" \
  "edit src/setup.rs 's/kingdom_pile_size\(id::SOUK\) as usize \} else/1 } else/'" \
  "a_cheap_souk_and_catacombs_stay_within_the_stack_bound"
expect souk_record_blind_to_the_loss_after_the_payments "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/_ if goes_on => loses_alone\(before\)\.then\(Cost::default\),//'" \
  "a_souk_s_coins_are_counted_at_the_play_and_after_the_payments"
expect souk_keeps_its_coins "test result: FAILED" \
  "edit src/cards/hinterlands/souk.rs 's/p\.lose_coins\(held\);//'" \
  "cards::hinterlands::souk::"
expect souk_trashes_one "test result: FAILED" \
  "edit src/cards/hinterlands/souk.rs 's/max: 2/max: 1/'" \
  "cards::hinterlands::souk::"
expect way_record_forgets_what_the_mole_s_discard_brings "test result: FAILED" \
  "edit src/selfcheck.rs 's/due\.has\[2\] = due\.has\[2\]\.max\(n\.min\(has\[2\] \+ left\)\);/let _ = n;/'" \
  "the_way_record_allows_what_the_mole_s_discard_brings_to_draw"
expect moved_record_asks_a_shuffled_inn_for_its_place "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/&& !shuffled //'" \
  "an_inn_put_on_the_deck_is_shuffled_in_the_same_step"
expect village_record_reads_the_costs_after_the_turn "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/let at = if ended \{ before \} else \{ s \};/let at = s;/'" \
  "a_border_village_that_costs_nothing_brings_no_card"
expect a_kept_mining_village_ends_in_no_window "test result: FAILED" \
  "edit src/selfcheck.rs 's/const MOVES_ITSELF: \[CardId; 10\] = \[/const MOVES_ITSELF: [CardId; 11] = [\n    id::MINING_VILLAGE,/'" \
  "a_carriage_called_on_a_kept_mining_village_is_counted"
expect apprentice_ignores_the_potion "test result: FAILED" \
  "edit src/cards/alchemy/apprentice.rs 's/\{ 2 \} else/{ 0 } else/'" \
  "cards::alchemy::apprentice::"
expect transmute_gives_one_gain_only "test result: FAILED" \
  "edit src/cards/alchemy/transmute.rs 's/gains\.into_iter\(\)\.flatten\(\)/gains.into_iter().flatten().take(1)/'" \
  "cards::alchemy::transmute::"
expect transmute_planned_gain_unreached "test result: FAILED" \
  "edit src/frame.rs 's/Step::Gain { player: _, card: _, to: _, own: _, bought: _ } => {}/Step::Gain { player: _, card: _, to: _, own: _, bought: _ } => { v.unreached(\"a planned step\") }/'" \
  "cards::alchemy::transmute::"
expect stone_counts_the_discard_pile_only "test result: FAILED" \
  "edit src/cards/alchemy/philosopher_s_stone.rs 's/s\.size\(Loc::Deck\(owner\)\) \+ //'" \
  "cards::alchemy::philosopher_s_stone::"
expect stone_left_to_play_all "test result: FAILED" \
  "edit src/cards/alchemy/philosopher_s_stone.rs 's/Autoplay::Unsafe;/Autoplay::Safe;/'" \
  "cards::alchemy::philosopher_s_stone::"
expect vineyard_counts_estates_under_inheritance "test result: FAILED" \
  "edit src/state.rs 's/info\(self\.id\(k\)\)\.types\.has\(t\)\);/self.types_of(k).has(t));/'" \
  "cards::alchemy::vineyard::"
expect vineyard_a_point_per_two "test result: FAILED" \
  "edit src/cards/alchemy/vineyard.rs 's/\/ 3\) as i16/\/ 2) as i16/'" \
  "cards::alchemy::vineyard::"
expect one_act_s_cards_listed_in_slot_order "test result: FAILED" \
  "edit src/view.rs 's/out\.sort\(\);\n    out\n/out\n/'" \
  "one_act_lists_its_cards_as_two_acts_do"
expect card_taken_from_the_open_group_read_as_gone "test result: FAILED" \
  "edit src/obscheck.rs 's/ \\| \"reveal into the hand\" \\| PUT_BACK\)/ | PUT_BACK)/'" \
  "a_card_taken_from_the_open_group_to_the_hand_is_shown_there"
expect placed_card_looked_for_in_the_next_turn "test result: FAILED" \
  "edit src/selfcheck.rs 's/ \|\| !turn_goes_on\(before, s\) \|\| log\.iter\(\)\.any\(shown\)/ || log.iter().any(shown)/'" \
  "the_placed_card_is_looked_for_in_its_own_turn_only"
expect counted_coins_record_blind_to_the_coins "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(got != want\)\.then\(\|\| format!\(\"\{got\} coins, and the log/(got > want + 9).then(|| format!(\"{got} coins, and the log/'" \
  "the_counted_coins_record_reports_a_wrong_count"
expect stone_record_blind_to_the_coins "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(got != want\)\.then\(\|\| format!\(\"Philosopher/(got > want + 99).then(|| format!(\"Philosopher/'" \
  "the_stone_record_reports_a_wrong_count"
expect potion_record_blind "test result: FAILED" \
  "edit src/selfcheck.rs 's/cost\.potion\) != potion => Some\(card\),/cost.debt > 99) != potion => Some(card),/'" \
  "a_potion_cost_among_the_choices_up_to_coins_is_reported"
expect potion_not_spent_by_a_purchase "test result: FAILED" \
  "edit src/turn.rs 's/t\.potions = t\.potions\.saturating_sub\(cost\.potion as u8\);//'" \
  "a_purchase_spends_the_potion"
expect potion_money_record_blind "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(got != want\)\.then\(\|\| format!\(\"the turn/(got > want + 99).then(|| format!(\"the turn/'" \
  "the_potion_money_record_reports_a_wrong_count"
expect earth_s_gift_takes_a_potion_cost "test result: FAILED" \
  "edit src/cards/nocturne/the_earth_s_gift.rs 's/s\.cost_of\(a\)\.le\(Cost::coins\(4\)\)/s.cost_of(a).coins <= 4/'" \
  "cards::nocturne::the_earth_s_gift::"
expect remodel_cap_admits_a_potion "test result: FAILED" \
  "edit src/cards/dominion/remodel.rs 's/h\.state\(\)\.cost_of\(card\)\.plus\(2\);/Cost { potion: true, ..h.state().cost_of(card).plus(2) };/'" \
  "cards::dominion::remodel::"
expect mine_cap_admits_a_potion "test result: FAILED" \
  "edit src/cards/dominion/mine.rs 's/h\.state\(\)\.cost_of\(card\)\.plus\(3\);/Cost { potion: true, ..h.state().cost_of(card).plus(3) };/'" \
  "cards::dominion::mine::"

# Intrigue (m2-intrigue-a).
expect replace_gains_three_more "test result: FAILED" \
  "edit src/cards/intrigue/replace.rs 's/\.plus\(2\)/.plus(3)/'" \
  "cards::intrigue::replace::"
expect torturer_takes_one_discard "test result: FAILED" \
  "edit src/cards/intrigue/torturer.rs 's/min: n, max: n/min: n.min(1), max: n/'" \
  "cards::intrigue::torturer::"
expect steward_takes_one_trash "test result: FAILED" \
  "edit src/cards/intrigue/steward.rs 's/min: n, max: n/min: n.min(1), max: n/'" \
  "cards::intrigue::steward::"
expect shanty_town_draws_with_an_estate_in_hand "test result: FAILED" \
  "edit src/cards/intrigue/shanty_town.rs 's/if !h\.state\(\)\.hand_has\(self\.owner, Types::ACTION\)/if !h.state().hand_has(self.owner, Types::ACTION) || h.state().slot_of(id::ESTATE).is_some_and(|e| h.state().count(Loc::Hand(self.owner), e) > 0)/'" \
  "cards::intrigue::shanty_town::"
expect duke_misses_a_duchy_on_a_mat "test result: FAILED" \
  "edit src/cards/intrigue/duke.rs 's/s\.owned_of\(p, duchy\) as i16/s.owned_of(p, duchy) as i16 - i16::from(s.count(Loc::IslandMat(p), duchy))/'" \
  "cards::intrigue::duke::"
expect ironworks_offers_a_potion_cost "test result: FAILED" \
  "edit src/cards/intrigue/ironworks.rs 's/s\.cost_of\(card\)\.le\(Cost::coins\(4\)\)/s.cost_of(card).coins <= 4/'" \
  "cards::intrigue::ironworks::"
expect replace_offers_a_potion_cost "test result: FAILED" \
  "edit src/cards/intrigue/replace.rs 's/s\.cost_of\(card\)\.le\(self\.cap\)/s.cost_of(card).coins <= self.cap.coins/'" \
  "cards::intrigue::replace::"
expect upgrade_ignores_the_potion "test result: FAILED" \
  "edit src/cards/intrigue/upgrade.rs 's/s\.cost_of\(card\) == self\.cost/s.cost_of(card).coins == self.cost.coins/'" \
  "cards::intrigue::upgrade::"
expect swindler_ignores_the_potion "test result: FAILED" \
  "edit src/cards/intrigue/swindler.rs 's/s\.cost_of\(card\) == self\.cost/s.cost_of(card).coins == self.cost.coins/'" \
  "cards::intrigue::swindler::"
expect swindler_discards_the_card "test result: FAILED" \
  "edit src/cards/intrigue/swindler.rs 's/trash_from_deck\(victim, 0\)/discard_from_deck(victim, 0)/'" \
  "selfcheck::tests::selfcheck_runs_clean_with_the_intrigue_cards"
expect wishing_well_name_is_not_heard "test result: FAILED" \
  "edit src/view.rs 's/\|\| asker == Asker::Card\(id::WISHING_WELL\) \|\|/||/'" \
  "view::tests::the_name_for_a_wishing_well_is_in_the_other_players_log"
expect harem_pays_one_coin "test result: FAILED" \
  "edit src/cards/intrigue/harem.rs 's/add_coins\(2\)/add_coins(1)/'" \
  "cards::intrigue::harem::"
expect duke_worth_one_point "test result: FAILED" \
  "edit src/cards/intrigue/duke.rs 's/s\.owned_of\(p, duchy\) as i16/1 + 0 * s.owned_of(p, duchy) as i16/'" \
  "cards::intrigue::duke::"
expect mill_pays_for_one_discard "test result: FAILED" \
  "edit src/cards/intrigue/mill.rs 's/sel\.len\(\) == 2/sel.len() >= 1/'" \
  "cards::intrigue::mill::"
expect courtyard_draws_two "test result: FAILED" \
  "edit src/cards/intrigue/courtyard.rs 's/draw\(me\.owner\(\), 3\)/draw(me.owner(), 2)/'" \
  "cards::intrigue::courtyard::"
expect courtyard_shows_the_card_put_back "test result: FAILED" \
  "edit src/cards/intrigue/courtyard.rs 's/h\.plan\(\)\.topdeck\(self\.owner, card\);/h.plan().reveal_topdeck(self.owner, card);/'" \
  "cards::intrigue::courtyard::"
expect shanty_town_draws_with_an_action "test result: FAILED" \
  "edit src/cards/intrigue/shanty_town.rs 's/if !h\.state\(\)\.hand_has/if h.state().hand_has/'" \
  "cards::intrigue::shanty_town::"
expect baron_gains_after_a_discard "test result: FAILED" \
  "edit src/cards/intrigue/baron.rs 's/p\.add_coins\(4\);/p.add_coins(4); if let Some(e) = estate { p.gain(self.owner, e, GainTo::Discard); }/'" \
  "cards::intrigue::baron::"
expect trading_post_silver_for_one "test result: FAILED" \
  "edit src/cards/intrigue/trading_post.rs 's/sel\.len\(\) == 2/sel.len() >= 1/'" \
  "cards::intrigue::trading_post::"
expect upgrade_takes_a_cheaper_card "test result: FAILED" \
  "edit src/cards/intrigue/upgrade.rs 's/s\.cost_of\(card\) == self\.cost/s.cost_of(card).le(self.cost)/'" \
  "cards::intrigue::upgrade::"
expect ironworks_no_card_for_victory "test result: FAILED" \
  "edit src/cards/intrigue/ironworks.rs 's/p\.draw\(self\.owner, 1\);/p.draw(self.owner, 0);/'" \
  "cards::intrigue::ironworks::"
expect replace_leaves_the_card_in_the_discard "test result: FAILED" \
  "edit src/cards/intrigue/replace.rs 's/p\.discard_to_deck_shown\(owner, card, 1\);/p.add_coins(0);/'" \
  "cards::intrigue::replace::"
expect replace_curses_for_any_card "test result: FAILED" \
  "edit src/cards/intrigue/replace.rs 's/if types\.has\(Types::VICTORY\)/if types.has(Types::VICTORY) || did.lies()/'" \
  "cards::intrigue::replace::"
expect swindler_swaps_for_a_cheaper_card "test result: FAILED" \
  "edit src/cards/intrigue/swindler.rs 's/s\.cost_of\(card\) == self\.cost/s.cost_of(card).le(self.cost)/'" \
  "cards::intrigue::swindler::"
expect wishing_well_takes_any_card "test result: FAILED" \
  "edit src/cards/intrigue/wishing_well.rs 's/did\.card == Some\(self\.name\) \&\& /did.card.is_some() \&\& /'" \
  "cards::intrigue::wishing_well::"
expect steward_draws_one "test result: FAILED" \
  "edit src/cards/intrigue/steward.rs 's/p\.draw\(self\.owner, 2\)/p.draw(self.owner, 1)/'" \
  "cards::intrigue::steward::"
expect nobles_draws_two "test result: FAILED" \
  "edit src/cards/intrigue/nobles.rs 's/p\.draw\(self\.owner, 3\)/p.draw(self.owner, 2)/'" \
  "cards::intrigue::nobles::"
expect minion_cycles_a_hand_of_four "test result: FAILED" \
  "edit src/cards/intrigue/minion.rs 's/h\.hand_size\(victim\) >= 5/h.hand_size(victim) >= 4/'" \
  "cards::intrigue::minion::"
expect torturer_curse_to_discard "test result: FAILED" \
  "edit src/cards/intrigue/torturer.rs 's/curse, GainTo::Hand/curse, GainTo::Discard/'" \
  "cards::intrigue::torturer::"
expect pawn_takes_one_twice "test result: FAILED" \
  "edit src/cards/intrigue/pawn.rs 's/mode != self\.first/mode != self.first || true/'" \
  "cards::intrigue::pawn::"
expect courtier_one_choice "test result: FAILED" \
  "edit src/cards/intrigue/courtier.rs 's/let left = types\.min\([^;]*;/let left = types.min(1) as u8;/'" \
  "cards::intrigue::courtier::"

# Druid (m1-druid): the chosen Boon replaced by one of the deck; The River's Gift drawn before the
# hand for the next turn; the empty Will-o'-Wisp pile counted among the empty Supply piles, and the
# pile offered to a card that gains from the Supply; a card a Will-o'-Wisp leaves on the deck
# forgotten by the other player; its line at three coins; a Gold for fewer than three cards; the
# order at the end of a possessed turn not asked; the Boons kept in front of players shuffled in,
# or never discarded, or received out of the receiver's turn without a stop; the Boons left out of
# the bounds; a game with Druid encoded; the self-check's record blind to Druid's three, looking on
# the deck for a shown card drawn since, or blind to the other player forgetting that card in the
# hand; a receipt of one of Druid's Boons left out of the public log.
expect druid_s_boon_replaced_from_the_deck "test result: FAILED" \
  "edit src/turn.rs 's/(imp\.receive\(&\*s, steps, player\);)/\$1 if let Some(b) = held { let new = Boon::take(\&mut s.fate.boons, chance); s.fate.boons_discard |= b.bit(); if let Some(t) = s.fate.druid.as_mut() { for x in t.iter_mut() { if *x == b { *x = new; } } } }/'" \
  "a_boon_must_be_chosen_and_stays_with_druid selfcheck_runs_clean_with_druid"
expect river_s_gift_before_the_next_hand "test result: FAILED" \
  "edit src/turn.rs 's/(    steps\.push\(step\(Step::Draw \{ player: p, left, kind: Drawing::Cards \}\)\);\n)(    steps\.push\(Frame::Engine\(window\(When::TurnEnd, p, About::Nothing\)\)\);\n)/\$2\$1/'" \
  "the_river_s_gift_draws_after_the_next_hand_once_for_each_receipt selfcheck_runs_clean_with_druid"
expect empty_wisp_pile_ends_the_game "test result: FAILED" \
  "edit src/zones.rs 's/p\.in_supply \&\& self\.supply\.emptied\(p\)/self.supply.emptied(p)/'" \
  "will_o_wisps_come_from_the_swamp_s_gift_only_and_their_empty_pile_ends_nothing"
expect wisps_offered_as_a_supply_card "test result: FAILED" \
  "edit src/decision.rs 's/if s\.in_supply\(k\) \{/if s.count(Loc::Supply, k) > 0 {/'" \
  "will_o_wisps_come_from_the_swamp_s_gift_only_and_their_empty_pile_ends_nothing"
expect shown_card_forgotten_by_the_other_player "test result: FAILED" \
  "edit src/zones.rs 's/(Move::RevealInPlace\(n\) => )self\.look\(p, n, l, pick\),/\$1\{ let d = self.look(p, n, l, pick); let deck = \&mut self.own[p.index()].deck; if let Some(ix) = deck.at(0) { deck.cells[ix] = deck.cells[ix].without(p.other()); } d \}/'" \
  "the_card_turned_up_goes_to_the_hand_up_to_two_coins selfcheck_runs_clean_with_druid"
expect wisp_takes_a_card_of_three_coins "test result: FAILED" \
  "edit src/cards/nocturne/will_o_wisp.rs 's/Cost::coins\(2\)/Cost::coins(3)/'" \
  "the_card_turned_up_goes_to_the_hand_up_to_two_coins"
expect sky_s_gift_gold_for_two_cards "test result: FAILED" \
  "edit src/cards/nocturne/the_sky_s_gift.rs 's/sel\.len\(\) == 3/sel.len() >= 2/'" \
  "the_sky_s_gift_gives_a_gold_for_three_cards_only"
expect possessed_trash_returned_unasked "test result: FAILED" \
  "edit src/turn.rs 's/self\.when == When::TurnEnd && waiting\.get\(\)/self.when == When::TurnEnd \&\& false/'" \
  "the_possessor_orders_the_river_s_gift_and_the_return_of_the_trash"
expect kept_boons_shuffled_into_the_deck "test result: FAILED" \
  "edit src/turn.rs 's/(fate\.boons = core::mem::take\(&mut fate\.boons_discard\))/\$1 | s.tokens[1].kept_boons/'" \
  "the_deck_is_the_discard_pile_shuffled_and_nothing_else"
expect kept_boons_never_discarded "test result: FAILED" \
  "edit src/turn.rs 's/s\.fate\.boons_discard \|= core::mem::take\(&mut tokens\.kept_boons\);/let _ = \&tokens;/'" \
  "a_kept_boon_stays_in_front_of_its_receiver_until_clean_up"
expect kept_boon_received_out_of_turn "test result: FAILED" \
  "edit src/turn.rs 's/player == s\.turn\.player \|\| !imp\.keep_until_cleanup\(\)/true/'" \
  "a_boon_that_acts_on_the_turn_stops_the_engine_out_of_the_receiver_s_turn"
expect boons_left_out_of_the_bounds "test result: FAILED" \
  "edit src/setup.rs 's/cards\.extend\(BOONS\);/cards.extend(\&BOONS[..0]);/'" \
  "druid_bounds_and_the_kingdoms_setup_refuses"
expect druid_game_encoded "test result: FAILED" \
  "edit src/encode.rs 's/obs\.druid_boons\(\)\.next\(\)\.is_some\(\)/false/'" \
  "a_game_with_druid_is_refused_by_the_encoding_and_not_drawn_for_it"
expect druid_record_blind_to_the_three "test result: FAILED" \
  "edit src/selfcheck.rs 's/s\.fate\.druid\.map\(\|three\| three\.map\(\|b\| b\.id\(\)\)\) != Some\(self\.three\)/false/'" \
  "the_druid_record_reports_each_difference"
expect druid_record_misses_the_draw_of_a_shown_card "test result: FAILED" \
  "edit src/selfcheck.rs 's/drawn\.append\(&mut top\)/{}/'" \
  "a_shown_card_drawn_in_the_same_step_is_known_in_the_hand"
expect druid_record_drops_a_taken_card_with_the_shown_ones "test result: FAILED" \
  "edit src/selfcheck.rs 's/(Verb::Draw if top\.len\(\) > 1 => )top\.clear\(\),/\$1(top, drawn, taken) = (Vec::new(), Vec::new(), Vec::new()),/'" \
  "a_card_taken_stays_followed_when_a_card_of_several_shown_is_drawn"
expect druid_record_blind_to_a_shown_card_in_the_hand "test result: FAILED" \
  "edit src/selfcheck.rs 's/>= copies\(c\)/>= copies(c).min(0)/'" \
  "a_shown_card_drawn_in_the_same_step_is_known_in_the_hand"
expect druid_receipt_left_out_of_the_log "test result: FAILED" \
  "edit src/turn.rs 's/(if let Some\(j\) = chance\.journal\(\)) (\{\n                j\.received)/\$1.filter(|_| held.is_none()) \$2/'" \
  "selfcheck_runs_clean_with_druid"
# Menagerie, pool 47.
expect horse_stays_in_play "test result: FAILED" \
  "edit src/cards/menagerie/horse.rs 's/p\.to_pile\(me\);//'" \
  "cards::menagerie::horse::"
expect a_returned_horse_played_again_takes_another "test result: FAILED" \
  "edit src/zones.rs 's/let Some\(ix\) = self\.live\(r\) else \{ return NONE \};(\s+if !self\.has_room\(to\))/let Some(ix) = self.live(r).or_else(|| self.play.live.iter().find(|_| to == Loc::Supply)) else { return NONE };\$1/' && edit src/turn.rs 's/if to == Loc::Supply && !s\.can_return\(me\) => none/if false => none/; s/This::InPlay => apply\(s, me\.owner, Move::LeavePlay/This::InPlay | This::Gone => apply(s, me.owner, Move::LeavePlay/; s/This::Gone \| (This::Supply \| This::Aside => none,\n        \},)/\$1/'" \
  "cards::menagerie::horse::tests::a_second_play_returns_no_other_horse_in_play"
expect supplies_horse_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/menagerie/supplies.rs 's/GainTo::DeckTop/GainTo::Discard/'" \
  "cards::menagerie::supplies::"
expect groom_gains_to_five "test result: FAILED" \
  "edit src/cards/menagerie/groom.rs 's/Cost::coins\(4\)/Cost::coins(5)/'" \
  "cards::menagerie::groom::"
expect scrap_gives_nothing_for_one_coin "test result: FAILED" \
  "edit src/cards/menagerie/scrap.rs 's/coins > 0 \{/coins > 1 {/'" \
  "cards::menagerie::scrap::"
expect scrap_takes_a_benefit_twice "test result: FAILED" \
  "edit src/cards/menagerie/scrap.rs 's/self\.picked >> i == 0 && /i < 8 \&\& /'" \
  "cards::menagerie::scrap::"
expect hunting_lodge_draws_four "test result: FAILED" \
  "edit src/cards/menagerie/hunting_lodge.rs 's/p\.draw\(self\.owner, 5\);/p.draw(self.owner, 4);/'" \
  "cards::menagerie::hunting_lodge::"
expect paddock_counts_one_empty_pile "test result: FAILED" \
  "edit src/cards/menagerie/paddock.rs 's/p\.add_actions\(empty\);/p.add_actions(empty.min(1));/'" \
  "cards::menagerie::paddock::"
expect barge_put_off_and_not_owed "test result: FAILED" \
  "edit src/cards/menagerie/barge.rs 's/Turn::Next if self\.lasts => p\.at_next_turn\(self\.me, NextTurn\),/Turn::Next if self.lasts => { let _ = NextTurn; }/'" \
  "cards::menagerie::barge::"
expect a_play_that_does_not_last_registers_after_a_decision "test result: FAILED" \
  "edit src/cards/menagerie/barge.rs 's/let lasts = h\.lasts\(\);/let lasts = true;/'" \
  "cards::menagerie::barge::"
expect a_trashed_card_waiting_under_a_window_is_left_in_place "test result: FAILED" \
  "edit src/turn.rs 's/Step::Trash \{ \.\. \}\s*\| Step::TrashFromDeck/Step::TrashFromDeck/'" \
  "a_decision_over_the_trashed_card_is_observed"

# Werewolf (m1-werewolf): a Hex for each player, not one for all; Deluded returned as the Buy phase
# ends, not as it begins; Miserable's points counted again when it is turned over; the card put back
# for Haunting shown; Famine's cards put back without the shuffle, left set aside, or not shuffled
# when it puts none back; a Hex received by one player alone left out of the discard pile; a player
# Moat protected following the Hex; Deluded returned with no effect on the turn; the Hexes left out of
# the bounds; a game with Werewolf encoded; the self-check's record blind to the States; the
# observation check forgetting all Famine revealed.
expect a_hex_for_each_player "test result: FAILED" \
  "edit src/turn.rs 's/(            steps\.push\(step\(Step::DiscardHex\(hex\)\)\);\n            none)/            if let Some(h) = next_hex(s, chance) { steps.push(step(Step::DiscardHex(h))); }\n\$1/'" \
  "moat_comes_before_the_hex_which_is_turned_over_for_nobody selfcheck_runs_clean_with_werewolf"
expect deluded_returned_after_the_buy_phase "test result: FAILED" \
  "edit src/cards/nocturne/envious_deluded.rs 's/when: When::BuyPhaseStart,(\s+live: Live::Held\(Held::State\(StateCard::Deluded\)\))/when: When::TurnEnd,\$1/'" \
  "deluded_keeps_actions_out_of_one_buy_phase selfcheck_runs_clean_with_werewolf"
expect miserable_counted_again_when_turned_over "test result: FAILED" \
  "edit src/cards/nocturne/miserable_twice_miserable.rs 's/-4/-6/'" \
  "misery_costs_two_points_then_four"
expect haunting_shows_the_card "test result: FAILED" \
  "edit src/cards/nocturne/haunting.rs 's/plan\(\)\.topdeck/plan().reveal_topdeck/'" \
  "haunting_puts_a_card_back_unseen_from_four_cards selfcheck_runs_clean_with_werewolf"
expect famine_without_the_shuffle "test result: FAILED" \
  "edit src/zones.rs 's/(let mut pool = o\.deck\.contents\(\);\n        pool\.add_all\(&o\.aside\);\n)/if true { for (k, n) in o.aside.iter() { for _ in 0..n { o.deck.push(Cell::known(k, Seen::BOTH)); } } o.aside = Counts::default(); return did(n as u16, None); }\n        \$1/'" \
  "famine_discards_the_actions_of_three_and_shuffles_the_rest selfcheck_runs_clean_with_werewolf"
expect famine_leaves_the_cards_aside "test result: FAILED" \
  "edit src/cards/nocturne/famine.rs 's/    plan\.shuffle_aside_into_deck\(p\);\n//'" \
  "selfcheck_runs_clean_with_werewolf"
expect famine_shuffles_only_what_it_puts_back "test result: FAILED" \
  "edit src/zones.rs 's/if n == 0 && o\.deck\.cells\(\)\.iter\(\)\.all\(\|c\| c\.card\(\)\.is_none\(\)\) \|\|/if n == 0 ||/'" \
  "famine_discards_the_actions_of_three_and_shuffles_the_rest"
expect famine_keeps_an_older_mark "test result: FAILED" \
  "edit src/zones.rs 's/        o\.deck = Deck \{ pool, len: \(len \+ n\) as u16, \.\.Deck::EMPTY \};/        let old = o.deck;\n        for c in old.cells() { if let Some((k, _)) = c.card() { pool.remove(k); } }\n        o.deck = Deck { pool, len: (len + n) as u16, cells: old.cells };\n        o.deck.cells[len..len + n].fill(Cell::UNKNOWN);/'" \
  "famine_discards_the_actions_of_three_and_shuffles_the_rest"
expect bad_omens_takes_its_coppers_one_by_one "test result: FAILED" \
  "edit src/zones.rs 's/(            done \+= 1;\n)(        \}\n        if done == 0 \{)/\$1            if let Some(t) = pick.top(p, \&o.discard) { o.show_top(t); }\n\$2/'" \
  "copies_put_on_the_deck_in_one_move_show_one_new_top"
expect single_hex_never_discarded "test result: FAILED" \
  "edit src/turn.rs 's/if turned\.is_none\(\) \{/if turned.is_none() \&\& false {/'" \
  "one_player_receives_the_next_hex_and_it_is_discarded"
expect protected_player_follows_the_hex "test result: FAILED" \
  "edit src/turn.rs 's/if !me\.spares\(victim\) \{/if s.zones.find(me.host).is_some() {/'" \
  "moat_comes_before_the_hex_which_is_turned_over_for_nobody throne_room_and_reckless_do_it_twice"
expect an_attack_whose_card_is_gone_forgets_the_moat "test result: FAILED" \
  "edit src/turn.rs 's/(playing\.expect\(\"the Attack waits below its window\"\)\.spare_the_other\(\);)/if s.zones.find(attack).is_some() { \$1 }/'" \
  "a_moat_holds_for_a_play_whose_card_has_left_play"
expect a_repeated_attack_keeps_the_moat "test result: FAILED" \
  "edit src/turn.rs 's/plan_play\(s, steps, me, played, plays_left - 1, repeats_last, repeats_last\);/let mut me = me;\n                    me.spare_the_other();\n                    plan_play(s, steps, me, played, plays_left - 1, repeats_last, repeats_last);/; s/let me = me\.follows\(if gone \{ This::Gone \} else \{ me\.this\(\) \}, me\.card\);/let _ = gone;/'" \
  "a_moat_shown_to_one_of_two_plays_answers_that_one"
expect a_trashed_card_keeps_what_it_repeated "test result: FAILED" \
  "edit src/turn.rs 's/\n    lose_lasting\(s, chance\);//'" \
  "a_trashed_throne_room_keeps_no_second_play_of_a_duration"
expect a_play_again_forgets_who_repeats_it "test result: FAILED" \
  "edit src/turn.rs 's/(plan_one\(s, steps, me, card, true\))\.repeated_by\(by\)/\$1/'" \
  "the_middle_one_takes_with_it_what_it_repeated_in_all_its_plays"
expect a_specialist_s_play_forgets_who_repeats_it "test result: FAILED" \
  "edit src/turn.rs 's/(Me::new\(owner, r, This::InPlay, card\))\.repeated_by\(by\)/\$1/'" \
  "a_replayer_that_left_play_keeps_no_second_play_of_a_treasure_duration"
expect the_first_play_is_lost_with_the_repeats "test result: FAILED" \
  "edit src/turn.rs 's/plan_one\(s, steps, me, card, true\)\.repeated_by\(by\)/plan_one(s, steps, me.repeated_by(by), card, true)/'" \
  "a_trashed_throne_room_keeps_no_second_play_of_a_duration"
expect a_duration_out_of_play_keeps_its_effect "test result: FAILED" \
  "edit src/state.rs 's/!live\(host\.into\(\)\) \|\| //'" \
  "a_duration_sent_back_in_its_second_play_loses_its_effect"
expect a_treasure_under_a_crypt_keeps_its_repeats "test result: FAILED" \
  "edit src/zones.rs 's/\n                \| Move::SelectedToWaiting\(Loc::InPlay\(_\), \.\.\)//'" \
  "a_crypt_takes_the_repeats_of_the_treasure_it_takes"
expect a_treasure_trashed_among_others_keeps_its_repeats "test result: FAILED" \
  "edit src/zones.rs 's/\n                \| Move::TrashMany\(Loc::InPlay\(_\)\)//'" \
  "a_king_s_cache_trashed_among_others_leaves_one_play_of_its_treasure"
expect a_lost_haven_leaves_its_card_to_the_others "test result: FAILED" \
  "edit src/turn.rs 's/Lost::Aside\(p, card\) => apply\(s, p, Move::StrandOne\(card, Group::haven\(p\)\), chance\),/Lost::Aside(..) => continue,/'" \
  "a_haven_gives_back_the_card_of_the_play_that_stands"
expect the_other_player_sees_which_play_set_a_card_aside "test result: FAILED" \
  "edit src/observe.rs 's/masked\.pending\.hide_aside\(other\);//'" \
  "the_other_player_does_not_learn_which_play_set_which_card_aside"
expect a_sampled_haven_names_no_card "test result: FAILED" \
  "edit src/state.rs 's/card\.unwrap_or\(Slot::FIRST\)\.index\(\) as u8;/Share::NO_CARD;\n            let _ = card;/'" \
  "the_other_player_does_not_learn_which_play_set_which_card_aside"
expect the_owed_record_keeps_what_a_card_that_left_repeated "test result: FAILED" \
  "edit src/selfcheck.rs 's/-= k\.again;/-= 0 * k.again;/'" \
  "the_records_judge_what_a_card_that_left_play_had_repeated"
expect the_group_record_keeps_what_a_card_that_left_repeated "test result: FAILED" \
  "edit src/selfcheck/groups.rs 's/for_each\(\|g\| g\.lost = true\)/for_each(|g| g.lost = false)/'" \
  "the_records_judge_what_a_card_that_left_play_had_repeated"
expect the_lasting_record_keeps_what_a_card_that_left_repeated "test result: FAILED" \
  "edit src/selfcheck/lasting.rs 's/self\.gone\.extend\(hosts\);/drop(hosts);/'" \
  "the_records_judge_what_a_card_that_left_play_had_repeated"
expect the_mats_record_keeps_what_a_card_that_left_repeated "test result: FAILED" \
  "edit src/selfcheck/mats.rs 's/self\.may_strand\[at\] \+= gone\.len\(\) as i32;//'" \
  "the_records_judge_what_a_card_that_left_play_had_repeated"
expect the_owed_record_asks_whose_turn_it_is_after_the_step "test result: FAILED" \
  "edit src/selfcheck.rs 's/if d\.subject == whose => Act::Trash/if d.subject == s.turn.player \&\& whose == whose => Act::Trash/'" \
  "a_trash_the_run_loop_answers_belongs_to_the_turn_it_was_asked_in"
expect the_mouse_s_attack_inherits_the_moat "test result: FAILED" \
  "edit src/card.rs 's/Me \{ by: self\.by, \.\./Me { by: self.by, stand: this as u8 | self.stand \& Me::SPARES, ../'" \
  "an_attack_played_by_the_mouse_for_an_attack_has_its_own_moat"
expect a_lighthouse_only_against_a_card_in_play "test result: FAILED" \
  "edit src/turn.rs 's/if s\.pending\.unaffected_by\(me\.owner, victim\) \{/if !gone \&\& s.pending.unaffected_by(me.owner, victim) {/'" \
  "a_lighthouse_keeps_off_a_play_whose_card_left_play"
expect two_havens_with_one_card_are_one_share "test result: FAILED" \
  "edit src/state.rs 's/let alone = one\.aside\(\)\.is_some\(\);/let alone = false;/'" \
  "the_other_player_does_not_see_that_two_havens_hold_the_same_card"
expect a_card_that_left_takes_every_repeat_of_the_name "test result: FAILED" \
  "edit src/state.rs 's/for e in self\.shares\.as_mut_slice\(\)\.iter_mut\(\)\.filter\(\|e\| !e\.is_lost\(\) && gone\(e\.host, e\.by\)\) \{/let dead: Vec<usize> = self.shares.as_slice().iter().filter(|e| !e.is_lost() \&\& gone(e.host, e.by)).map(|e| e.entry()).collect();\n        for e in self.shares.as_mut_slice().iter_mut().filter(|e| !e.is_lost() \&\& (gone(e.host, e.by) || e.host != e.by \&\& dead.contains(\&e.entry()))) {/'" \
  "of_two_throne_rooms_the_trashed_one_takes_its_own_caravan_s_repeat"
expect the_records_forget_a_repeater_after_a_turn "test result: FAILED" \
  "edit src/selfcheck/repeats.rs 's/self\.once\.clear\(\);/self.once.clear();\n        self.hosts.clear();/'" \
  "the_records_agree_where_repeaters_often_leave"
expect practice_loses_the_second_play "test result: FAILED" \
  "edit src/card.rs 's/\n        None => \(None, true\),/\n        None => (None, false),/'" \
  "practice_keeps_both_plays_of_a_duration"
expect a_knight_that_fell_is_the_procession_s "test result: FAILED" \
  "edit src/selfcheck/again.rs 's/ && std::mem::take\(&mut offer\) \|\| fell;/ \&\& std::mem::take(\&mut offer);/'" \
  "a_knight_under_a_procession_is_trashed_once_and_the_records_agree"
expect a_cursed_village_judged_after_a_specialist_s_copy "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/return if over \{ self\.village_stopped_short\(s\) \} else \{ None \};/return if over \&\& false { self.village_stopped_short(s) } else { None };/'" \
  "a_cursed_village_is_judged_before_the_copy_a_specialist_gains"
expect a_procession_owed_a_card_the_step_sold_out "test result: FAILED" \
  "edit src/selfcheck/again.rs 's/!sold_out\.contains\(\&k\) \&\& //'" \
  "a_procession_gains_nothing_when_its_card_took_the_last_one"
expect a_duration_refusal_names_procession "test result: FAILED" \
  "edit src/setup.rs 's/id::CROWN, id::SPECIALIST, id::PRACTICE\];/id::CROWN, id::PROCESSION, id::PRACTICE];/'" \
  "a_duration_sent_back_in_its_second_play_loses_its_effect"
expect procession_s_gain_is_one_more_or_less "test result: FAILED" \
  "edit src/cards/dark_ages/procession.rs 's/s\.cost_of\(card\) == s\.cost_of\(self\.card\)\.plus\(1\)/s.cost_of(card).le(s.cost_of(self.card).plus(1))/'" \
  "keeps_the_potion_of_a_cost_and_gains_nothing_without_a_match"
expect the_record_forgets_a_missing_trash "test result: FAILED" \
  "edit src/selfcheck/again.rs 's/if !self\.trashed && !self\.gone \{/if false {/'" \
  "the_record_reports_an_effect_that_does_not_happen_and_one_that_happens_twice"
expect the_record_forgets_where_a_card_came_from "test result: FAILED" \
  "edit src/selfcheck/again.rs 's/\(c != Choice::Stop\)\.then_some\(Loc::Deck\(p\)\)/None/'" \
  "the_record_reports_an_effect_that_does_not_happen_and_one_that_happens_twice"
expect crown_plays_its_card_once "test result: FAILED" \
  "edit src/cards/empires/crown.rs 's/Some\(self\.me\), 2\);/Some(self.me), 1);/'" \
  "plays_an_action_twice_in_the_action_phase"
expect crown_takes_a_treasure_in_the_action_phase "test result: FAILED" \
  "edit src/cards/empires/crown.rs 's/Phase::Action => Some\(Types::ACTION\)/Phase::Action => Some(Types::TREASURE)/'" \
  "plays_an_action_twice_in_the_action_phase"
expect procession_leaves_the_card_in_play "test result: FAILED" \
  "edit src/cards/dark_ages/procession.rs 's/p\.trash_played\(play\);//'" \
  "plays_twice_trashes_and_gains_one_that_costs_one_more"
expect procession_takes_a_duration "test result: FAILED" \
  "edit src/cards/dark_ages/procession.rs 's/ \&\& !t\.has\(Types::DURATION\)//'" \
  "plays_twice_trashes_and_gains_one_that_costs_one_more may_play_nothing"
expect crystal_ball_plays_from_the_hand "test result: FAILED" \
  "edit src/cards/prosperity/crystal_ball.rs 's/p\.play\(owner, card, from, None, 1\)/p.play(owner, card, Loc::Hand(owner), None, 1)/'" \
  "an_action_played_from_the_deck_draws_the_card_below_it"
expect specialist_plays_its_card_once "test result: FAILED" \
  "edit src/cards/allies/specialist.rs 's/p\.replay\(self\.play, Some\(self\.me\)\);//'" \
  "plays_a_card_then_plays_it_again_or_gains_a_copy"
expect specialist_does_not_stay_for_a_second_play "test result: FAILED" \
  "edit src/cards/allies/specialist.rs 's/p\.replay\(self\.play, Some\(self\.me\)\);/p.replay(self.play, None);/'" \
  "stays_in_play_with_a_duration_it_played_twice"
expect raze_s_record_takes_procession_s_trash "test result: FAILED" \
  "edit src/selfcheck/looks.rs 's/Some\(cost\(trashed\(Some\(id::RAZE\)\)\)\)/Some(cost(trashed(None)))/'" \
  "the_other_records_know_whose_trash_it_is"
expect a_pixie_left_in_play_is_traded "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/\(Asker::Card\(id::PIXIE\), Choice::Card\(_\)\)/(Asker::Card(id::PIXIE), _)/'" \
  "the_other_records_know_whose_trash_it_is"
expect the_way_record_misses_procession_s_trash "test result: FAILED" \
  "edit src/selfcheck.rs 's/self\.way_gifts\.trashed\(\&r\.trashed\);//'" \
  "the_other_records_know_whose_trash_it_is"
expect the_record_reads_the_next_hand "test result: FAILED" \
  "edit src/selfcheck/again.rs 's/\&\& !self\.ended//'" \
  "the_next_hand_says_nothing_of_a_play_that_ended_the_turn"
expect states_left_out_of_the_buy_window "test result: FAILED" \
  "edit src/cards/nocturne/envious_deluded.rs 's/p\.set_flag\(Flag::NoActionBuys\);//'" \
  "deluded_keeps_actions_out_of_one_buy_phase deluded_keeps_an_inherited_estate_out"
expect hexes_left_out_of_the_bounds "test result: FAILED" \
  "edit src/setup.rs 's/cards\.extend\(HEXES\);/cards.extend(\&HEXES[..0]);/'" \
  "werewolf_bounds_and_the_kingdoms_setup_refuses"
expect werewolf_game_encoded "test result: FAILED" \
  "edit src/encode.rs 's/if obs\.has_hexes\(\)/if false \&\& obs.has_hexes()/'" \
  "a_game_with_werewolf_is_refused_by_the_encoding_and_not_drawn_for_it"
expect hex_record_blind_to_the_states "test result: FAILED" \
  "edit src/selfcheck.rs 's/s\.tokens\[p\.index\(\)\]\.states & !StateCard::LostInTheWoods\.bit\(\) != want/false/'" \
  "the_hex_record_reports_each_difference"
expect lost_in_the_woods_returned_as_a_hex_s_state "test result: FAILED" \
  "edit src/selfcheck.rs 's/ if state != StateCard::LostInTheWoods => Some\(state\)/ => Some(state)/'" \
  "the_hex_record_reports_each_difference"
expect state_s_rule_credited_to_a_later_turn "test result: FAILED" \
  "edit src/selfcheck.rs 's/let returned = latest\.iter\(\)/let _ = latest;\n        let returned = log.iter()/'" \
  "a_state_s_rule_ends_with_its_turn_also_inside_one_step"
expect turn_s_start_missing_from_the_journal "test result: FAILED" \
  "edit src/turn.rs 's/j\.turn_began\(\);/let _ = j;/'" \
  "a_state_s_rule_ends_with_its_turn_also_inside_one_step"
expect replay_by_the_log_without_the_token_s_card "test result: FAILED" \
  "edit src/selfcheck.rs 's/if card == id::ESTATE && !asks_way\(s, p\) \{\n        heir_play\(s, p, n, out\)/if false \&\& !asks_way(s, p) {\n        heir_play(s, p, n, out)/'" \
  "a_call_counted_from_the_log_counts_the_card_under_the_token"
expect haunting_checked_in_a_later_step "test result: FAILED" \
  "edit src/selfcheck.rs 's/self\.haunted\.take\(\)/self.haunted/'" \
  "the_card_put_back_for_haunting_is_checked_in_its_own_step_only"
expect famine_s_whole_reveal_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/reveal\.cards\.get\(k\)\.saturating_sub\(n\)/0/; s/        reveal\.moved = reveal\.cards\.total\(\);/        reveal.cards = Counts::default();/'" \
  "famine_forgets_the_cards_it_shuffled_back_and_no_others"
# Fear asking a hand of four, or reading printed types when it looks for a card to ask for;
# Haunting asking a hand of three.
expect fear_asks_from_four_cards "test result: FAILED" \
  "edit src/cards/nocturne/fear.rs 's/h\.hand_size\(p\) < 5/h.hand_size(p) < 4/'" \
  "fear_takes_an_action_or_a_treasure_from_five_cards"
expect fear_looks_at_printed_types "test result: FAILED" \
  "edit src/cards/nocturne/fear.rs 's/s\.types_of\(c\)\.has/crate::ids::info(s.id(c)).types.has/'" \
  "fear_asks_for_an_inherited_estate"
expect haunting_asks_from_three_cards "test result: FAILED" \
  "edit src/cards/nocturne/haunting.rs 's/h\.hand_size\(p\) >= 4/h.hand_size(p) >= 3/'" \
  "haunting_puts_a_card_back_unseen_from_four_cards"

# Cards that look at a deck or turn a pile over, each showing more than its instructions say: the
# step, the marks and the log agree, so only the rules written in the checker tell (obscheck.rs,
# REVEALS_IN_PLACE, may_show). The last marks a whole deck on its way to the discard pile.
expect lookout_reveals_what_it_looks_at "test result: FAILED" \
  "edit src/cards/seaside/lookout.rs 's/p\.look_top\(me\.owner\(\), 3\);/p.reveal_in_place(me.owner(), 3);/'" \
  "the_cards_that_look_or_reveal_show_only_what_they_may"
expect sea_chart_reveals_two "test result: FAILED" \
  "edit src/cards/seaside/sea_chart.rs 's/reveal_in_place\(me\.owner\(\), 1\)/reveal_in_place(me.owner(), 2)/'" \
  "the_cards_that_look_or_reveal_show_only_what_they_may"
expect war_reveals_the_card_under_the_last "test result: FAILED" \
  "edit src/cards/nocturne/war.rs 's/(p\.trash\(owner, card, Loc::Aside\(owner\)\);)/\$1 p.reveal_in_place(owner, 1);/'" \
  "the_cards_that_look_or_reveal_show_only_what_they_may"
expect bad_omens_shows_the_pile_whatever_it_took "test result: FAILED" \
  "edit src/cards/nocturne/bad_omens.rs 's/if held < 2 \{/if held < 99 {/'" \
  "the_cards_that_look_or_reveal_show_only_what_they_may"
expect bad_omens_marks_the_deck_it_discards "test result: FAILED" \
  "edit src/zones.rs 's/cell\.card\(\)\.filter\(\|\(_, s\)\| s\.by\(p\.other\(\)\)\)/cell.card().filter(|_| false)/; s/(let moving = o\.deck\.contents\(\);\n        let Some\(top\) = pick\.top\(p, &moving\) else \{ return NONE \};)/\$1 o.discard_seen.add_all(\&moving);/'" \
  "the_cards_that_look_or_reveal_show_only_what_they_may"

# The top of a discard pile that other cards leave (Q-0004; zones.rs, lost_top, take, uncover): it
# stays while one of its kind is left, the last of its kind is known where it went, a card named as
# the top goes itself, and several that leave at once leave one top; the log and the reading of
# the two-world check say the same.
expect the_top_is_drawn_again_whichever_card_left "test result: FAILED" \
  "edit src/zones.rs 's/let gone = self\.discard_top == Some\(card\) && \(named \|\| self\.discard\.get\(card\) == 0\);/let gone = self.discard_top.is_some() || named || self.discard.get(card) == 0;/'" \
  "row_discard_to_deck harbinger_takes_a_card_from_under_the_top_and_the_top_stays"
expect the_top_goes_with_its_twin "test result: FAILED" \
  "edit src/zones.rs 's/\(named \|\| self\.discard\.get\(card\) == 0\)/(named || card == card)/'" \
  "the_other_player_cannot_tell_the_top_s_twin_from_another_card"
expect the_top_that_went_stays_hidden "test result: FAILED" \
  "edit src/zones.rs 's/let l = if gone \{ Seen::BOTH \} else \{ l \};/let _ = gone;/'" \
  "the_last_of_the_top_s_kind_is_known_where_it_went the_other_player_sees_the_last_of_the_top_s_kind_go_onto_the_deck"
expect a_card_taken_under_the_top_is_shown "test result: FAILED" \
  "edit src/zones.rs 's/let l = if gone \{ Seen::BOTH \} else \{ l \};/let _ = gone; let l = Seen::BOTH;/'" \
  "the_other_player_cannot_tell_the_top_s_twin_from_another_card"
expect cards_that_leave_together_show_the_tops_between "test result: FAILED" \
  "edit src/zones.rs 's/(        let Some\(knows\) = self\.take\(from, card, l\) else \{ return false \};\n)/\$1        if let Loc::Discard(p) = from { let o = \&mut self.own[p.index()]; let low = o.discard.iter().next(); if let (None, Some((t, _))) = (o.discard_top, low) { o.show_top(t); } }\n/'" \
  "cards_that_leave_the_discard_pile_together_leave_one_top"
expect vassal_plays_any_copy "test result: FAILED" \
  "edit src/cards/dominion/vassal.rs 's/Loc::DiscardTop\(self\.owner\), None/Loc::Discard(self.owner), None/'" \
  "vassal_plays_the_card_on_top_and_not_its_twin_under_it"
expect the_log_hides_the_top_that_went "test result: FAILED" \
  "edit src/view.rs 's/(before\.discard_top != after\.discard_top)\s*\{/\$1 \&\& false {/'" \
  "the_log_names_a_card_put_on_the_deck_when_the_top_of_the_pile_went"
expect the_reading_misses_the_top_that_went "test result: FAILED" \
  "edit src/obscheck.rs 's/shown\.extend\(top\);/let _ = top;/'" \
  "the_top_that_went_onto_the_deck_is_read_where_it_lies"
expect the_only_card_taken_reads_as_a_shuffle "test result: FAILED" \
  "edit src/obscheck.rs 's/ && left > deck && !put_back \{/ \&\& left > deck {/; s/let put_back = matches!\(top, /let _ = matches!(top, /'" \
  "the_top_that_went_onto_the_deck_is_read_where_it_lies"

# What the two-world check counts as known and as forgotten (m1-obscheck-forget; obscheck.rs,
# places, held, read_apart): a deck card that only the engine's marks show the viewer fails the
# pair, whether the mark or the card's own step shows too much (Sentry's look, the card under
# the one Will-o'-Wisp reveals); a passing top of the discard pile is forgotten when the pile's
# marks hold it or it may have left, and not otherwise; and what a step showed is compared where
# it lies at the end of the step.
expect a_look_marked_for_both_players "test result: FAILED" \
  "edit src/zones.rs 's/Move::Look\(n\) => self\.look\(p, n, l, pick\)/Move::Look(n) => self.look(p, n, Seen::BOTH, pick)/'" \
  "two_worlds_the_viewer_cannot_tell_apart_observe_the_same"
expect sentry_reveals_what_it_looks_at "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/p\.look_top\(me\.owner\(\), 2\);/p.reveal_in_place(me.owner(), 2);/'" \
  "two_worlds_the_viewer_cannot_tell_apart_observe_the_same"
expect a_reveal_marks_the_card_under_it "test result: FAILED" \
  "edit src/zones.rs 's/Move::RevealInPlace\(n\) => self\.look\(p, n, l, pick\)/Move::RevealInPlace(n) => self.look(p, n + 1, l, pick)/'" \
  "a_deck_card_only_the_marks_show_fails_the_pair"
expect a_deck_mark_is_its_own_evidence "test result: FAILED" \
  "edit src/obscheck.rs 's/if va != vb && va\.but_the_marks\(&vb\) && ra == rb && !told \|\| marked_unshown\(\[a, b\], viewer, \[&ra, &rb\]\) \{/if false {/; s/fn marked_unshown/#[allow(dead_code)]\nfn marked_unshown/'" \
  "a_deck_card_only_the_marks_show_fails_the_pair"
expect a_map_that_war_trashed_counts_twice "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/\(Verb::Trash, _\) => by == id::WAR/(Verb::Trash, _) => false/'" \
  "a_map_that_war_trashes_is_counted_once"
expect cards_put_back_in_their_order_keep_the_marks "test result: FAILED" \
  "edit src/zones.rs 's/if !l\.by\(p\.other\(\)\) && end > at \+ 1 \{/if !l.by(p.other()) \&\& from < to {/'" \
  "the_order_of_cards_put_back_shows_in_no_mark"
expect sentry_moves_nothing_when_the_order_stays "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/if let Some\(card\) = top \{/if let (Some(card), OnTop::Second) = (top, a) {/'" \
  "the_other_player_cannot_tell_whether_sentry_changed_the_order"
expect a_card_put_back_marked_for_both_players "test result: FAILED" \
  "edit src/zones.rs 's/(Move::Topdeck\(card\) \| Move::RevealTopdeck\(card\) => self\.mv\(Loc::Hand\(p\), card, Loc::Deck\(p\), )l, pick/\${1}Seen::BOTH, pick/'" \
  "a_hidden_choice_is_not_steered_by_the_marks_it_leaves"
expect a_shuffled_discard_from_the_deck_explains_nothing "test result: FAILED" \
  "edit src/obscheck.rs 's/ra == rb && !told/ra == rb/'" \
  "a_discard_from_the_deck_that_was_shuffled_away_explains_the_card_that_stayed"
expect any_card_that_left_a_deck_explains_any_mark "test result: FAILED" \
  "edit src/obscheck.rs 's/x\.get\(k\) <= y\.get\(k\) \+ lost_y\.get\(k\) && y\.get\(k\) <= x\.get\(k\) \+ lost_x\.get\(k\)/{ let _ = (x.get(k), y.get(k), lost_x, lost_y); true }/'" \
  "a_discard_from_the_deck_that_was_shuffled_away_explains_the_card_that_stayed"
expect a_mark_of_a_waiting_card_is_its_own_evidence "test result: FAILED" \
  "edit src/obscheck.rs 's/if p != viewer && unlike && !acts/if false \&\& p != viewer \&\& unlike \&\& !acts/'" \
  "a_waiting_card_only_the_marks_show_fails_the_pair"
expect a_mark_must_stay_when_its_card_left_unseen "test result: FAILED" \
  "edit src/obscheck.rs 's/in_x > in_y \+ left_y\.saturating_sub\(left_x\) \|\| in_y > in_x \+ left_x\.saturating_sub\(left_y\)/{ let _ = (left_x, left_y); in_x != in_y }/'" \
  "a_card_that_leaves_a_group_unseen_takes_a_mark_of_its_kind"
expect a_mark_of_a_waiting_card_goes_with_any_card "test result: FAILED" \
  "edit src/obscheck.rs 's/in_x > in_y \+ left_y\.saturating_sub\(left_x\)/false/'" \
  "a_card_that_leaves_a_group_unseen_takes_a_mark_of_its_kind"
expect a_mark_of_a_waiting_card_tells_the_worlds_apart "test result: FAILED" \
  "edit src/obscheck.rs 's/&& groups\(waiting\) == groups\(&other\.waiting\)/\&\& groups(waiting) == groups(\&other.waiting) \&\& waiting == \&other.waiting/'" \
  "a_waiting_card_only_the_marks_show_fails_the_pair"
expect a_card_seen_waiting_stays_set_aside "test result: FAILED" \
  "edit src/obscheck.rs 's/\(CAME_BACK, Place::Waiting\) if /(CAME_BACK, Place::Waiting) if false \&\& /'" \
  "a_card_seen_waiting_is_followed_back_to_the_hand"
expect a_card_put_on_a_mat_is_read_in_the_hand "test result: FAILED" \
  "edit src/obscheck.rs 's/\(TAKEN_TO_MAT, Place::Deck\(ix\)\) if e\.at == Some\(ix\) => Place::Rest/(TAKEN_TO_MAT, Place::Deck(ix)) if e.at == Some(ix) => Place::Hand/'" \
  "a_card_shown_on_the_deck_is_followed_to_the_mat"
expect a_shuffled_discard_explains_no_mark_of_the_hand "test result: FAILED" \
  "edit src/obscheck.rs 's/if va != vb && va\.but_the_marks\(&vb\)/if va.but_the_marks(\&vb)/'" \
  "a_discard_that_was_shuffled_away_explains_a_mark_of_the_hand"
expect a_shuffled_discard_explains_a_mark_of_the_deck "test result: FAILED" \
  "edit src/obscheck.rs 's/let \[ra, rb\] = \[read_a, read_b\]\.map\(\|r\| lasting\(&forgotten_by_famine\(r\)\)\);/let [ra, rb] = [read_a.clone(), read_b.clone()];/'" \
  "a_discard_that_was_shuffled_away_explains_a_mark_of_the_hand"
expect a_card_in_the_hand_read_by_its_verb "test result: FAILED" \
  "edit src/obscheck.rs 's/    in_one_hand\((&but_the_held\(&lasting\(&forgotten_by_famine\(read\)\), s, viewer\))\)/    (\$1).clone()/'" \
  "a_draw_and_a_card_turned_up_into_one_possessed_hand"
expect the_cards_of_the_hand_not_compared "test result: FAILED" \
  "edit src/obscheck.rs 's/verb: IN_HAND, player, cards, moved,/verb: IN_HAND, player, cards: { let _ = cards; Counts::default() }, moved,/'" \
  "a_draw_and_a_card_turned_up_into_one_possessed_hand"
expect a_hand_shown_twice_added_up "test result: FAILED" \
  "edit src/obscheck.rs 's/                acts\.clear\(\);\n//'" \
  "a_hand_shown_twice_is_the_hand_shown_last"
expect a_hand_shown_twice_read_once "test result: FAILED" \
  "edit src/obscheck.rs 's/            if whole \{\n                acts\.clear\(\);/            if whole \&\& acts.contains_key(IN_HAND) {\n                continue;/'" \
  "a_hand_shown_twice_is_the_hand_shown_last"
expect a_card_that_left_the_hand_kept_there "test result: FAILED" \
  "edit src/obscheck.rs 's/all\.get\(k\)\.saturating_sub\(n\)\)\);/{ let _ = n; all.get(k) }));/'" \
  "a_hand_shown_twice_is_the_hand_shown_last"
expect any_card_may_reveal_in_place "test result: FAILED" \
  "edit src/obscheck.rs 's/\(IN_PLACE, player, n\.min\(may\)\)/{ let _ = may; (IN_PLACE, player, n) }/'" \
  "a_deck_card_only_the_marks_show_fails_the_pair"
expect a_passing_top_forgotten_whatever_the_marks "test result: FAILED" \
  "edit src/obscheck.rs 's/e\.cards\.iter\(\)\.all\(\|\(k, _\)\| known\.get\(k\) > 0\)/{ let _ = known; true }/'" \
  "a_top_covered_in_the_step_is_forgotten_only"
expect a_passing_top_never_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/e\.verb == TOP && place == Place::Discard && /false \&\& place == Place::Discard \&\& /'" \
  "a_top_covered_in_the_step_is_forgotten_only"
expect a_top_that_left_the_pile_kept "test result: FAILED" \
  "edit src/obscheck.rs 's/if x\.verb == TOP && \(e\.moved > 0/if false \&\& (e.moved > 0/'" \
  "a_top_that_may_have_left_the_pile_is_forgotten"
expect drawn_under_possession_summed_over_a_clean_up "test result: FAILED" \
  "edit src/obscheck.rs 's/let place = if e\.verb == REVEALED \{/let place = if matches!(e.verb, REVEALED | DRAWN_POSSESSED) {/'" \
  "on_either_side_of_a_clean_up_are_read_apart"
expect a_possessed_hand_not_read_at_the_turn_s_start "test result: FAILED" \
  "edit src/obscheck.rs 's/if s\.turn\.kind == TurnKind::Possessed && player != viewer \{/if false {/'" \
  "the_hand_of_a_possessed_turn_that_passes_within_the_step_is_read"
expect a_mark_of_the_deck_excused_by_another_act "test result: FAILED" \
  "edit src/obscheck.rs 's/!told \|\| marked_unshown\(\[a, b\], viewer, \[&ra, &rb\]\)/!told/; s/fn marked_unshown/#[allow(dead_code)]\nfn marked_unshown/'" \
  "a_deck_card_only_the_marks_show_fails_the_pair"
expect a_card_picked_from_under_the_top_read_as_the_top "test result: FAILED" \
  "edit src/obscheck.rs 's/if kept == now\.len\(\) \{/if kept > now.len() {/'" \
  "a_known_top_moves_down_when_a_card_under_it_is_discarded"
expect a_shuffle_that_left_nothing_kept "test result: FAILED" \
  "edit src/obscheck.rs 's/e\.verb == SHUFFLE \|\| e\.verb == TOP/e.verb == TOP/'" \
  "cards_passed_over_by_two_plays_are_read_where_they_end"
expect a_card_taken_openly_read_as_drawn "test result: FAILED" \
  "edit src/obscheck.rs 's/let verb = if openly \{ TAKEN_OPENLY \} else \{ TAKEN \};/let verb = if openly { TAKEN } else { TAKEN };/; s/\(TAKEN_OPENLY, Place::Deck\(ix\)\) if e\.at == Some\(ix\) => Place::Nowhere/(TAKEN_OPENLY, Place::Deck(ix)) if e.at == Some(ix) => Place::Hand/'" \
  "cards_passed_over_by_two_plays_are_read_where_they_end"
expect a_card_below_that_left_moves_nothing "test result: FAILED" \
  "edit src/obscheck.rs 's/is_some_and\(\|at\| at < ix\)/is_some_and(|at| at > 999 \&\& at < ix)/'" \
  "a_card_revealed_on_the_deck_is_read_where_it_lies"
expect a_shuffle_forgets_the_open_group "test result: FAILED" \
  "edit src/obscheck.rs 's/\(SHUFFLE, Place::Discard\)/(SHUFFLE, Place::Discard | Place::TurnedUp)/'" \
  "cards_passed_over_by_two_plays_are_read_where_they_end"
expect a_group_gone_unshown_forgotten "test result: FAILED" \
  "edit src/obscheck.rs 's/\(GROUP_GONE, Place::TurnedUp\) => Place::Discard/(GROUP_GONE, Place::TurnedUp) => Place::Nowhere/'" \
  "cards_passed_over_by_two_plays_are_read_where_they_end"
expect a_card_put_back_alone_not_read "test result: FAILED" \
  "edit src/obscheck.rs 's/\(open && cards\.total\(\) == 1\)\.then_some/(open \&\& cards.total() == 99).then_some/'" \
  "a_card_put_back_alone_and_turned_up_again_is_forgotten"
expect the_first_of_two_kinds_read_as_put_back_openly "test result: FAILED" \
  "edit src/obscheck.rs 's/iter\(\)\.count\(\) == 1 && !unshown/iter().count() >= 1 \&\& !unshown/'" \
  "the_order_of_two_cards_put_back_is_not_read"
expect only_a_card_alone_read_as_put_back_openly "test result: FAILED" \
  "edit src/obscheck.rs 's/all\(before, group\)\.iter\(\)\.count\(\) == 1 && !unshown/all(before, group).total() == 1 \&\& !unshown/'" \
  "cards_of_one_kind_put_back_in_the_open_read_the_same"
expect the_last_of_two_put_back_read_as_put_back_alone "test result: FAILED" \
  "edit src/obscheck.rs 's/ == 1 && !unshown\[player\.index\(\)\];/ == 1 \&\& (!unshown[player.index()] || true);/'" \
  "the_order_of_two_cards_put_back_is_not_read"
expect a_card_put_back_alone_forgotten_on_the_deck "test result: FAILED" \
  "edit src/obscheck.rs 's/LOOK \| IN_PLACE \| PUT_BACK \| TOP_TO_DECK \| SHOWN_TO_DECK =>/PUT_BACK => Place::Nowhere,\n            LOOK | IN_PLACE | TOP_TO_DECK | SHOWN_TO_DECK =>/'" \
  "a_card_put_back_alone_that_stays_on_the_deck_is_compared"
expect a_card_shown_to_the_deck_not_read_there "test result: FAILED" \
  "edit src/obscheck.rs 's/ \| TOP_TO_DECK \| SHOWN_TO_DECK =>/ | TOP_TO_DECK =>/'" \
  "a_card_shown_on_its_way_from_the_discard_pile_is_read_on_the_deck"
expect a_revealed_card_not_followed_off_the_deck "test result: FAILED" \
  "edit src/obscheck.rs 's/\(TAKEN, Place::Deck\(ix\)\) if e\.at == Some\(ix\) =>/(TAKEN, Place::Deck(ix)) if false \&\& e.at == Some(ix) =>/'" \
  "a_card_revealed_on_the_deck_is_read_where_it_lies"
expect two_hands_shown_in_a_step_added_up "test result: FAILED" \
  "edit src/obscheck.rs 's/hands\[e\.player\.index\(\)\] \+= 1;/hands[e.player.index()] = 1;/'" \
  "two_hands_shown_in_a_step_are_compared_one_by_one"

# Plunder, pool 49.
expect silver_mine_gains_its_own_price "test result: FAILED" \
  "edit src/cards/plunder/silver_mine.rs 's/\.lt\(s\.cost_of/.le(s.cost_of/'" \
  "cards::plunder::silver_mine::"
expect tools_looks_at_one_player_s_play_area "test result: FAILED" \
  "edit src/cards/plunder/tools.rs 's/\[Player::P0, Player::P1\]/[Player::P0]/'" \
  "cards::plunder::tools::"
expect pilgrim_draws_three "test result: FAILED" \
  "edit src/cards/plunder/pilgrim.rs 's/p\.draw\(me\.owner\(\), 4\);/p.draw(me.owner(), 3);/'" \
  "cards::plunder::pilgrim::"
expect maroon_draws_one_card_a_type "test result: FAILED" \
  "edit src/cards/plunder/maroon.rs 's/2 \* types/types/'" \
  "cards::plunder::maroon::"
expect swamp_shacks_counts_by_two "test result: FAILED" \
  "edit src/cards/plunder/swamp_shacks.rs 's/\/ 3\) as u8/\/ 2) as u8/'" \
  "cards::plunder::swamp_shacks::"
expect pendant_counts_actions "test result: FAILED" \
  "edit src/cards/plunder/pendant.rs 's/has\(Types::TREASURE\)/has(Types::ACTION)/'" \
  "cards::plunder::pendant::"
expect crucible_pays_one_coin "test result: FAILED" \
  "edit src/cards/plunder/crucible.rs 's/p\.add_coins\(coins\);/p.add_coins(coins.min(1));/'" \
  "cards::plunder::crucible::"
expect figurine_pays_two_coins "test result: FAILED" \
  "edit src/cards/plunder/figurine.rs 's/p\.add_coins\(1\);/p.add_coins(2);/'" \
  "cards::plunder::figurine::"
expect first_mate_draws_to_five "test result: FAILED" \
  "edit src/cards/plunder/first_mate.rs 's/6u16/5u16/'" \
  "cards::plunder::first_mate::"
expect first_mate_takes_another_name "test result: FAILED" \
  "edit src/cards/plunder/first_mate.rs 's/c == self\.name && //'" \
  "cards::plunder::first_mate::"
expect king_s_cache_plays_twice "test result: FAILED" \
  "edit src/cards/plunder/king_s_cache.rs 's/Some\(self\.me\), 3\)/Some(self.me), 2)/'" \
  "cards::plunder::king_s_cache::"
expect king_s_cache_stays_for_nothing "test result: FAILED" \
  "edit src/cards/plunder/king_s_cache.rs 's/Some\(self\.me\), 3\)/None, 3)/'" \
  "cards::plunder::king_s_cache::"
expect rope_draws_two "test result: FAILED" \
  "edit src/cards/plunder/rope.rs 's/p\.draw\(f\.player, 1\);/p.draw(f.player, 2);/'" \
  "cards::plunder::rope::"
expect longship_draws_one "test result: FAILED" \
  "edit src/cards/plunder/longship.rs 's/draw\(f\.player, 2\)/draw(f.player, 1)/'" \
  "cards::plunder::longship::"
expect enlarge_caps_at_three_more "test result: FAILED" \
  "edit src/cards/plunder/enlarge.rs 's/plus\(2\)/plus(3)/'" \
  "cards::plunder::enlarge::"
expect enlarge_owes_nothing "test result: FAILED" \
  "edit src/cards/plunder/enlarge.rs 's/p\.at_next_turn\(me, NextTurn\);/let _ = NextTurn;/'" \
  "cards::plunder::enlarge::"
expect first_mate_keeps_no_frame_below_its_play "test result: FAILED" \
  "edit src/setup.rs 's/\.pins\(1\)\.under\(1\),/.pins(1),/'" \
  "a_chain_of_first_mates_stays_within_the_bound"
expect count_record_blind_to_counts "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(got != want\)\.then\(\|\| format!\(\"\{what\}/(got > want + 99).then(|| format!(\"{what}/'" \
  "the_count_record_reports"
expect count_record_allows_every_gain "test result: FAILED" \
  "edit src/selfcheck.rs 's/if !ok \{/if !ok \&\& false {/'" \
  "the_count_record_reports"
expect owed_record_deaf_to_the_possessor_s_lost_city "test result: FAILED" \
  "edit src/selfcheck.rs 's/if kind == TurnKind::Possessed => Act::Drew/if false \&\& kind == TurnKind::Possessed => Act::Drew/'" \
  "a_lost_city_gained_as_a_possessed_turn_starts_draws_for_its_player"
expect owed_record_blind_to_the_kept_host "test result: FAILED" \
  "edit src/selfcheck.rs 's/< hosts\.len\(\) \{/> hosts.len() + 99 {/'" \
  "the_owed_record_reports_a_host_gone_from_play"

# Adventures, pool 46.
expect treasure_trove_gains_two_golds "test result: FAILED" \
  "edit src/cards/adventures/treasure_trove.rs 's/\[id::GOLD, id::COPPER\]/[id::GOLD, id::GOLD]/'" \
  "cards::adventures::treasure_trove::"
expect treasure_trove_in_play_all "test result: FAILED" \
  "edit src/cards/adventures/treasure_trove.rs 's/Autoplay::Unsafe;/Autoplay::Safe;/'" \
  "cards::adventures::treasure_trove::"
expect artificer_gains_any_cheaper "test result: FAILED" \
  "edit src/cards/adventures/artificer.rs 's/s\.cost_of\(c\) == Cost::coins\(self\.coins\)/s.cost_of(c).le(Cost::coins(self.coins))/'" \
  "cards::adventures::artificer::"
expect magpie_gains_nothing_for_a_victory_card "test result: FAILED" \
  "edit src/cards/adventures/magpie.rs 's/ \|\| types\.has\(Types::VICTORY\)//'" \
  "cards::adventures::magpie::"
expect trade_waiting_silver_counted_as_hidden "test result: FAILED" \
  "edit src/frame.rs 's/(Step::Gain \{ player: _, card: _, to: _, own: _, bought: _ \} =>) \{\}/\$1 v.unreached(\"a gain\"),/'" \
  "cards::adventures::trade::"
expect record_keeps_a_guide_that_left_play "test result: FAILED" \
  "edit src/selfcheck.rs 's/    id::GUIDE,\n    id::TRANSMOGRIFY,\n/    id::TRANSMOGRIFY,\n/; s/MOVES_ITSELF: \[CardId; 10\]/MOVES_ITSELF: [CardId; 9]/'" \
  "a_play_of_a_card_that_put_itself_on_the_mat"
expect trade_gains_one_silver "test result: FAILED" \
  "edit src/cards/adventures/trade.rs 's/0\.\.trashed \{/0..trashed.min(1) {/'" \
  "cards::adventures::trade::"
expect dungeon_discards_one "test result: FAILED" \
  "edit src/cards/adventures/dungeon.rs 's/min\(2\) as u8/min(1) as u8/'" \
  "cards::adventures::dungeon::"
expect dungeon_draws_one_next_turn "test result: FAILED" \
  "edit src/cards/adventures/dungeon.rs 's/p\.draw\(f\.player, 2\);/p.draw(f.player, 1);/'" \
  "cards::adventures::dungeon::"
expect amulet_pays_two "test result: FAILED" \
  "edit src/cards/adventures/amulet.rs 's/p\.add_coins\(1\);/p.add_coins(2);/'" \
  "cards::adventures::amulet::"
expect guide_draws_four "test result: FAILED" \
  "edit src/cards/adventures/guide.rs 's/p\.draw\(f\.player, 5\);/p.draw(f.player, 4);/'" \
  "cards::adventures::guide::"
expect transmogrify_allows_two_more "test result: FAILED" \
  "edit src/cards/adventures/transmogrify.rs 's/\.plus\(1\);/.plus(2);/'" \
  "cards::adventures::transmogrify::"
expect transmogrify_limit_reads_coins_alone "test result: FAILED" \
  "edit src/cards/adventures/transmogrify.rs 's/s\.cost_of\(card\)\.le\(self\.cap\)/s.cost_of(card).coins <= self.cap.coins/'" \
  "cards::adventures::transmogrify::"
expect transmogrify_gains_to_discard "test result: FAILED" \
  "edit src/cards/adventures/transmogrify.rs 's/card, GainTo::Hand\)/card, GainTo::Discard)/'" \
  "cards::adventures::transmogrify::"
expect distant_lands_scores_anywhere "test result: FAILED" \
  "edit src/cards/adventures/distant_lands.rs 's/SCORES_ON_MAT: bool = true/SCORES_ON_MAT: bool = false/'" \
  "cards::adventures::distant_lands::"
expect miser_pays_one_at_most "test result: FAILED" \
  "edit src/cards/adventures/miser.rs 's/p?add_coins\(coins\)/add_coins(coins.min(1))/'" \
  "cards::adventures::miser::"
expect adventure_record_blind_to_the_gains "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(had - n\.min\(had\) != has\)\.then/(had - n.min(had) != has \&\& false).then/'" \
  "the_adventure_record_reports_a_wrong_count"
# The records of cards that trash or gain read their count too early or leave out what the moved
# card did: the questions of a card Trade trashed, the card a Rats draws under Maroon, the window of
# the card a Groom gained.
expect trade_record_reads_before_the_trashed_card_answered "test result: FAILED" \
  "edit src/selfcheck.rs 's/Asker::Card\(_\) => true,/Asker::Card(_) => false,/'" \
  "trade_s_silvers_wait_for_what_the_trashed_card_asks"
expect trade_record_leaves_out_a_catacombs_silver "test result: FAILED" \
  "edit src/selfcheck.rs 's/self\.brought \+= self\.beside \+ grown\[2\];/self.brought += 0;/'" \
  "trade_s_silvers_wait_for_what_the_trashed_card_asks"
expect maroon_record_leaves_out_the_rats_card "test result: FAILED" \
  "edit src/selfcheck.rs 's/let first = draws_when_trashed\(before\.id\(k\)\);/let first = 0;/'" \
  "the_hand_after_a_maroon_holds_the_card_a_trashed_rats_draws"
expect count_record_counts_the_pool_as_the_step_began "test result: FAILED" \
  "edit src/selfcheck.rs 's/\.min\(could\);/.min(left);/'" \
  "a_maroon_can_draw_the_card_its_trashed_card_gained"
expect count_record_counts_over_a_card_under_it "test result: FAILED" \
  "edit src/selfcheck.rs 's/ \|\| !all_done \|\| / || /'" \
  "a_count_is_not_made_while_a_reckless_shop_has_its_second_time_left"
expect owed_record_keeps_a_market_square_in_hand "test result: FAILED" \
  "edit src/selfcheck.rs 's/(Took\(id::MARKET_SQUARE\) => \(hand, left\) = )\(hand - 1, left \+ 1\)/\$1(hand, left)/'" \
  "a_trash_after_a_guide_changes_the_new_hand"
expect owed_record_misses_the_rats_card_after_a_guide "test result: FAILED" \
  "edit src/selfcheck.rs 's/(Act::Drew\(n\) => \{\n\s*let n = )left\.min\(less\(n\)\);/\${1}0 * n;/'" \
  "a_trash_after_a_guide_changes_the_new_hand"
expect way_record_counts_one_port_of_two "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(2 \* taken\)\.min\(pile\)/taken.min(pile)/'" \
  "the_way_record_counts_both_ports_of_a_rat"
expect groom_record_takes_the_horse_before_the_gain_is_over "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/if !groom_waits\(s\)/if true || !groom_waits(s)/'" \
  "a_groom_s_horse_waits_for_the_window_of_the_card_it_gained"

# Menagerie's Events (pool 61): the cards, and the self-check's record of them.
expect ride_gains_no_horse "test result: FAILED" \
  "edit src/cards/menagerie/ride.rs 's/p\.gain\(buyer, pile, GainTo::Discard\)|h\.plan\(\)\.gain\(buyer, pile, GainTo::Discard\);/let _ = (pile, buyer);/'" \
  "cards::menagerie::ride::"
expect stampede_counts_six_in_play "test result: FAILED" \
  "edit src/cards/menagerie/stampede.rs 's/> 5 \{/> 6 {/'" \
  "cards::menagerie::stampede::"
expect bargain_keeps_its_horse "test result: FAILED" \
  "edit src/cards/menagerie/bargain.rs 's/p\.gain\(buyer\.other\(\), pile/p.gain(buyer, pile/'" \
  "cards::menagerie::bargain::"
expect alliance_takes_five_piles "test result: FAILED" \
  "edit src/cards/menagerie/alliance.rs 's/for pile in piles \{/for pile in piles.into_iter().take(5) {/'" \
  "cards::menagerie::alliance::"
expect toil_gives_no_buy "test result: FAILED" \
  "edit src/cards/menagerie/toil.rs 's/p\.add_buys\(1\);/p.add_buys(0);/'" \
  "cards::menagerie::toil::"
expect demand_gains_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/menagerie/demand.rs 's/gain\(self\.buyer, card, GainTo::DeckTop\)/gain(self.buyer, card, GainTo::Discard)/'" \
  "cards::menagerie::demand::"
expect gamble_plays_no_treasure "test result: FAILED" \
  "edit src/cards/menagerie/gamble.rs 's/ \|\| t\.has\(Types::TREASURE\)//'" \
  "cards::menagerie::gamble::"
expect desperation_twice_a_turn "test result: FAILED" \
  "edit src/cards/menagerie/desperation.rs 's/const ONCE_PER_TURN: bool = true;/const ONCE_PER_TURN: bool = false;/'" \
  "cards::menagerie::desperation::"
expect march_plays_a_treasure "test result: FAILED" \
  "edit src/cards/menagerie/march.rs 's/has\(Types::ACTION\)/has(Types::ACTION) || s.types_of(c).has(Types::TREASURE)/'" \
  "cards::menagerie::march::"
expect enhance_gains_one_more "test result: FAILED" \
  "edit src/cards/menagerie/enhance.rs 's/\.plus\(2\);/.plus(3);/'" \
  "cards::menagerie::enhance::"
expect populate_takes_any_pile "test result: FAILED" \
  "edit src/cards/menagerie/populate.rs 's/ \&\& s\.pile_types\(card\)\.has\(Types::ACTION\)//'" \
  "cards::menagerie::populate::"
expect event_record_takes_no_horse_for_stampede "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/took = 5,/took = 0,/'" \
  "the_records_agree_with_each_menagerie_event"
expect event_record_gives_gamble_no_buy "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/id::TOIL \| id::GAMBLE\)\)/id::TOIL))/'" \
  "the_records_agree_with_each_menagerie_event"

expect report_tells_two_games_of_one_failure_apart "test result: FAILED" \
  "edit src/selfcheck.rs 's/words\(a\) == words\(b\)/a == b/'" \
  "a_report_names_the_first_game_of_each_distinct_failure"
expect horse_record_leaves_no_later_pass_of_supplies "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/id::SUPPLIES => \*follow,/id::SUPPLIES => 0,/'" \
  "horses_still_to_gain_are_left_out_while_a_window_asks"
expect horse_record_leaves_no_planned_gain "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/u8::from\(Some\(\*card\) == horse\)/u8::from(Some(*card) != horse)/'" \
  "horses_still_to_gain_are_left_out_while_a_window_asks"

expect empires_record_reads_the_next_turns_gain_as_the_events "test result: FAILED" \
  "edit src/selfcheck.rs 's/if i < own \{/if i < own + log.len() {/'" \
  "a_gain_of_the_next_turn_is_not_the_events"

expect listener_record_counts_a_returned_port_as_left_in_the_pile "test result: FAILED" \
  "edit src/selfcheck/listeners.rs 's/> back\);/> 0 * back);/'" \
  "a_port_back_in_the_pile_after_the_purchase_was_not_there_to_gain"

expect rats_record_reads_the_next_pass_draw_as_the_rats "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/if nothing_below &&/if !nothing_below \&\&/'" \
  "a_reckless_sentry_draws_the_rats_it_kept_after_the_one_it_trashed"

expect hex_record_counts_the_next_turns_trash "test result: FAILED" \
  "edit src/selfcheck.rs 's/let n = trashed\[p\.index\(\)\];/let n = trashed[p.index()] + ended.iter().chain(begun).filter(|e| matches!(e, Entry::Moved { verb: Verb::Trash, .. })).count() as u64;/'" \
  "a_trash_of_the_next_turn_is_not_the_hexes"

expect plain_play_record_reads_the_hand_after_the_games_end "test result: FAILED" \
  "edit src/selfcheck.rs 's/(== before\.turn\.number) \&\& s\.result\.is_none\(\) \&\& !s\.stack/\$1 \&\& !s.stack/'" \
  "a_play_that_ends_the_game_is_not_counted_on_the_hand_after_it"

expect menagerie_record_without_the_coin_of_the_realms_actions "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/self\.called \+= 2,/self.called += 0,/'" \
  "a_coin_of_the_realm_called_before_a_hunting_lodge_adds_its_actions"

expect menagerie_record_leaves_out_a_paddocks_second_coins "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/to_come\.coins \+= 2 \* u16::from\(follow\);/to_come.coins += 0;/'" \
  "the_menagerie_record_counts_what_a_gain_window_holds_back"

expect menagerie_record_leaves_out_the_planned_actions "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/to_come\.actions \+= n,/to_come.actions += 0 * n,/'" \
  "the_menagerie_record_counts_what_a_gain_window_holds_back"

expect menagerie_record_holds_a_groom_back_for_its_horses_window "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/if !groom_waits\(s\) \{/if !open(When::Gain) {/'" \
  "the_menagerie_record_counts_what_a_gain_window_holds_back"

expect menagerie_record_gives_one_of_two_trashes_of_a_step "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/self\.all_six \+= 1,/self.all_six = 1,/'" \
  "the_menagerie_record_counts_two_effects_of_one_step"

expect highway_record_does_not_wait_for_a_way "test result: FAILED" \
  "edit src/selfcheck.rs 's/if !s\.decision\(\)\.is_some_and\(\|d\| d\.kind\.asker == Asker::Turn\(Phase::Buy\) && d\.kind\.step == 0\) \{/if !s.decision().is_some_and(|d| d.kind.asker == Asker::Turn(Phase::Buy)) {/'" \
  "the_highway_record_waits_for_a_way_asked_in_the_buy_phase"

expect desperation_stays_bought_for_the_next_turn "test result: FAILED" \
  "edit src/turn.rs 's/tokens\[p\.index\(\)\]\.events_used &= /tokens[p.other().index()].events_used \&= /'" \
  "desperation_is_on_offer_again_in_an_outpost_turn"

expect prosperity_record_keeps_only_the_last_pick "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/self\.chosen\.push\(card\);/self.chosen = vec![card];/'" \
  "each_unasked_pick_of_a_forge_under_kings_court_is_matched_with_its_gain"

# The cards with a trigger of their own, the Reactions that leave the hand, and the calls after an
# Action that left play (pool 44).
expect own_trigger_for_the_turn_player "test result: FAILED" \
  "edit src/turn.rs 's/let fired = w\.fired\(s, src, None\);\n(\s+)steps\.own_fired/let fired = Fired { player: s.turn.player, ..w.fired(s, src, None) };\n\$1steps.own_fired/'" \
  "gained_from_a_possessed_turn_it_draws both_ports_of_a_possessed_turn"
expect own_trigger_twice_for_one_move "test result: FAILED" \
  "edit src/turn.rs 's/m\.own &= j != top;/m.own \&= true;/'" \
  "gained_to_the_hand_it_acts_once each_rats_trashed_draws_one_card"
expect own_triggers_of_one_move_not_offered_together "test result: FAILED" \
  "edit src/turn.rs 's/own: true, more: left > 0, by \}/own: true, more: false, by }/'" \
  "act_in_either_order with_a_hunting_grounds_trashed_beside_it_both_gain"
expect second_market_square_not_offered "test result: FAILED" \
  "edit src/turn.rs 's/Live::HandDiscard => s\.count/Live::HandDiscard => self.unused(s, k) \&\& s.count/' && edit src/card.rs 's/Live::Hand \| Live::InPlay\)/Live::Hand | Live::InPlay | Live::HandDiscard)/'" \
  "two_answer_one_trash two_answer_one_attack"
expect trigger_record_blind_to_the_fires "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/fired\.own_fired != self\.due/false/'" \
  "the_trigger_record_reports_each_difference"
expect event_of_a_window_not_read "test result: FAILED" \
  "edit src/obscheck.rs 's/Window\(w\)\)\) => decision\.map/Window(w))) if w.player == viewer => decision.map/'" \
  "the_event_a_window_asks_about_is_read"
expect waiting_windows_excused_at_the_viewer_s_own_decision "test result: FAILED" \
  "edit src/obscheck.rs 's/if theirs \{ w\.group\(s\)\.filter\(\|g\| !unseen\(g\)\)\.count\(\) \} else \{ 0 \}/w.group(s).filter(|g| !unseen(g)).count()/'" \
  "the_number_of_windows_waiting_is_read_at_the_other_player_s_decision_only"
expect card_of_a_window_not_read "test result: FAILED" \
  "edit src/obscheck.rs 's/\.map\(\|about\| \(about, w\.used_landscapes\)\)/.map(|_| (About::Nothing, 0))/'" \
  "the_card_a_window_asks_about_is_read_at_the_other_player_s_decision"
# Sewers between a Treasure Map's two trashes: the two records that read that step.
expect treasure_map_record_deaf_to_sewers "test result: FAILED" \
  "edit src/selfcheck/mats.rs 's/if cause\.is_some\(\) \{/if cause.is_some() \&\& *cause != Some(id::SEWERS) {/'" \
  "a_card_sewers_trashes_during_a_treasure_map_is_not_part_of_it"
expect maps_own_copy_read_as_sewers_twice "test result: FAILED" \
  "edit src/selfcheck/owned.rs 's/ \&\& cards\.first\(\) != Some\(\&id::TREASURE_MAP\)//'" \
  "a_card_sewers_trashes_during_a_treasure_map_is_not_part_of_it"
# The Key's coin at its holder's start of turn, in the two records that count coins there.
expect key_s_coin_not_owed "test result: FAILED" \
  "edit src/selfcheck.rs 's/holder\(crate::ids::Artifact::Key\) == Some\(next\)/holder(crate::ids::Artifact::Key) == Some(next) \&\& false/'" \
  "the_key_s_coin_takes_the_coin_token"
expect key_s_coin_leaves_the_coin_token "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/ \|\| s\.holder\(Artifact::Key\) == Some\(p\)//'" \
  "the_key_s_coin_takes_the_coin_token"
# A window left open below that only a hidden card explains: a reading of every open window
# would excuse it.
expect window_left_open_below_excused "test result: FAILED" \
  "edit src/obscheck.rs 's/w\.group\(s\)\.filter\(\|g\| !unseen\(g\)\)\.count\(\) \} else/s.stack.as_slice().iter().filter(|f| matches!(f, Frame::Engine(EngineFrame::Window(_)))).count() } else/'" \
  "the_card_a_window_asks_about_is_read_at_the_other_player_s_decision"
expect rats_trashes_a_rats "test result: FAILED" \
  "edit src/cards/dark_ages/rats.rs 's/s\.id\(card\) != id::RATS/s.id(card) != id::CURSE/'" \
  "rats_brings_a_rats_and_trashes_a_card_that_is_not_one"
expect a_draw_takes_the_cards_looked_at "test result: FAILED" \
  "edit src/turn.rs 's/match apart\(s, owner, m\.names_the_top\(\)\) \{/match 0 * apart(s, owner, m.names_the_top()) {/'" \
  "a_rats_trashed_while_cards_are_looked_at_draws_the_card_under_them the_moves_of_another_card_pass_over"
expect cards_looked_at_count_for_a_draw "test result: FAILED" \
  "edit src/turn.rs 's/ - apart\(s, p, named\);/ - 0 * apart(s, p, named);/'" \
  "a_rats_trashed_while_cards_are_looked_at_draws_the_card_under_them a_draw_past_the_cards_under_them"
expect sentry_trashes_the_first_card_at_its_fate "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/p\.swap_looked\(owner\);/p.trash_from_deck(owner, 0);/'" \
  "sentry_trashes_both_cards_before_either_acts"
expect sentry_discards_before_it_trashes "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/(    match trash\[\.\.\] \{.*?\n    \}\n)(    match discard\[\.\.\] \{.*?\n    \}\n)/\$2\$1/s'" \
  "sentry_discards_after_the_trash_and_what_it_sets_off"
expect sentry_names_the_card_it_discards_after_a_trash "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/\[_\] => \{\n            p\.discard_from_deck\(owner, 0\);/[card] => {\n            p.discard(owner, card, Loc::DeckTop(owner, 1));/'" \
  "the_card_sentry_discards_after_a_trash_is_hidden_until_then"
expect a_draw_of_a_card_looked_at_not_compared "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/\(!kept\)\.then/(false \&\& !kept).then/'" \
  "the_trigger_record_reports_each_difference"
expect sentry_trashes_two_cards_one_at_a_time "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/p\.trash_top\(owner, 2\);/p.trash_from_deck(owner, 0);\n            p.trash_from_deck(owner, 0);/'" \
  "sentry_trashes_both_cards_before_either_acts"
expect squire_gains_any_action "test result: FAILED" \
  "edit src/cards/dark_ages/squire.rs 's/has\(Types::ATTACK\)/has(Types::ACTION)/'" \
  "a_trashed_squire_gains_an_attack_from_the_supply"
expect hunting_grounds_gains_two_estates "test result: FAILED" \
  "edit src/cards/dark_ages/hunting_grounds.rs 's/\(id::ESTATE, 3\)/(id::ESTATE, 2)/'" \
  "trashed_it_gains_a_duchy_or_three_estates"
expect catacombs_gains_a_card_of_its_cost "test result: FAILED" \
  "edit src/cards/dark_ages/catacombs.rs 's/\.lt\(s\.cost_of/.le(s.cost_of/'" \
  "a_trashed_catacombs_gains_a_cheaper_card"
expect catacombs_reveals_the_three "test result: FAILED" \
  "edit src/cards/dark_ages/catacombs.rs 's/p\.look_top\(/p.reveal_in_place(/'" \
  "the_cards_looked_at_and_taken_stay_hidden catacombs_takes_the_three"
expect market_square_gains_to_the_hand "test result: FAILED" \
  "edit src/cards/dark_ages/market_square.rs 's/gold, GainTo::Discard/gold, GainTo::Hand/'" \
  "a_trash_lets_its_holder_discard_it_for_a_gold"
expect beggar_s_last_silver_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/dark_ages/beggar.rs 's/(silver, GainTo::)DeckTop(\);\n.*?silver, GainTo::)Discard/\$1Discard\$2DeckTop/s'" \
  "a_last_silver_goes_onto_the_deck"
expect lost_city_draws_its_gainer_a_card "test result: FAILED" \
  "edit src/cards/adventures/lost_city.rs 's/f\.player\.other\(\)/f.player/'" \
  "gained_it_draws_the_other_player_a_card"
expect second_port_brings_a_third "test result: FAILED" \
  "edit src/cards/adventures/port.rs 's/gain_plain\(/gain(/'" \
  "a_gained_port_brings_one_more_and_no_third"
expect coin_of_the_realm_gives_one_action "test result: FAILED" \
  "edit src/cards/adventures/coin_of_the_realm.rs 's/add_actions\(2\)/add_actions(1)/'" \
  "called_after_an_action_in_play_it_gives_two_actions"
expect first_mate_s_next_pick_ends_no_play "test result: FAILED" \
  "edit src/selfcheck.rs 's/self\.next_pick\(c\);/let _ = Self::next_pick;/'" \
  "a_carriage_called_on_a_first_mate_replays_it_and_not_a_card_it_played_earlier"

# Listeners for the turn (m2-k-l1): the marks of an event, the purchase, and the three cards.
expect each_listener_acts_twice "test result: FAILED" \
  "edit src/state.rs 's/= u8::try_from\(e\.count\)\s*\.expect\([^)]*\);/= 2 * e.count as u8;/'" \
  "cards::prosperity::hoard::"
expect equal_listeners_act_as_one "test result: FAILED" \
  "edit src/state.rs 's/= u8::try_from\(e\.count\)\s*\.expect\([^)]*\);/= 1;/'" \
  "cards::prosperity::collection::"
expect marks_shared_by_the_windows_of_one_move "test result: FAILED" \
  "edit src/turn.rs 's/stack\.swap\(i - 1, top - 1\);//'" \
  "the_marks_stay_with_their_window"
expect only_the_last_window_of_a_kind_has_marks "test result: FAILED" \
  "edit src/turn.rs 's/steps\.push\(marks\);//'" \
  "two_copies_act_once_on_each_card_of_a_bulk_trash"
expect every_gain_counts_as_bought "test result: FAILED" \
  "edit src/turn.rs 's/By::gain\(player, bought\)/By::gain(player, true)/'" \
  "cards::prosperity::hoard::"
expect gear_s_cards_never_return "test result: FAILED" \
  "edit src/cards/adventures/gear.rs 's/return_group\(group\)/strand_group(group)/'" \
  "cards::adventures::gear::"
expect archive_sets_aside_two "test result: FAILED" \
  "edit src/cards/empires/archive.rs 's/for _ in 0\.\.3 /for _ in 0..2 /'" \
  "cards::empires::archive::"
expect crypt_takes_a_duration "test result: FAILED" \
  "edit src/cards/nocturne/crypt.rs 's/ && !types\.has\(Types::DURATION\)//'" \
  "cards::nocturne::crypt::"
expect crypt_takes_a_kept_copy_first "test result: FAILED" \
  "edit src/zones.rs 's/self\.settle_leaving\(p, hosts\);/let _ = (hosts, Self::settle_leaving);/'" \
  "of_two_copies_it_takes_first_the_one_nothing_keeps"
expect the_known_card_back_from_one_kind_is_forgotten "test result: FAILED" \
  "edit src/zones.rs 's/let told = self\.waiting_in\(group\)\.all\(/let told = false \&\& self.waiting_in(group).all(/'" \
  "of_one_seen_kind_the_card_that_comes_back_stays_known"
expect a_group_gives_twice_in_a_turn "test result: FAILED" \
  "edit src/state.rs 's/e\.marks \|= GroupEffect::DONE;/e.marks \&= !GroupEffect::DONE;/'" \
  "one_card_comes_at_once_and_one_at_each_of_the_next_two_turns"
expect the_order_of_two_groups_unasked "test result: FAILED" \
  "edit src/turn.rs 's/if s\.pending\.another\(g\)\.is_none\(\) \{/if s.pending.another(g).is_some() {/'" \
  "the_owner_chooses_which_group_gives_its_card_first"
expect the_order_of_equal_groups_unasked "test result: FAILED" \
  "edit src/turn.rs 's/if s\.pending\.another\(g\)\.is_none\(\) \{/if s.pending.another(g).map_or(true, \|o\| s.zones.waiting.as_slice().iter().filter(\|w\| w.group == o).map(\|w\| w.card).eq(s.zones.waiting.as_slice().iter().filter(\|w\| w.group == g).map(\|w\| w.card))) {/'" \
  "the_order_is_asked_of_equal_groups_as_of_different_ones"
expect a_numbered_group_keeps_the_marks_of_a_hidden_leaver "test result: FAILED" \
  "edit src/zones.rs 's/self\.forget_waiting\(group, p\.other\(\)\);/if group == Group::haven(p) { self.forget_waiting(group, p.other()); }/'" \
  "which_card_came_back_is_hidden_from_the_other_player"
expect a_copy_keeps_the_target_s_waiting_cards "test result: FAILED" \
  "edit src/zones.rs 's/self\.waiting\.copy_live\(waiting\);/let _ = waiting;/'" \
  "a_copy_over_longer_and_shorter_tables_is_equal"
expect a_copy_keeps_the_target_s_groups "test result: FAILED" \
  "edit src/state.rs 's/self\.groups\.copy_live\(groups\);/let _ = groups;/'" \
  "a_copy_over_longer_and_shorter_tables_is_equal"
expect a_group_outlives_its_duration "test result: FAILED" \
  "edit src/turn.rs 's/\n    lose_lasting\(s, chance\);//'" \
  "the_group_of_an_archive_that_left_play_stays_aside"
expect a_group_from_the_deck_set_aside_face_up "test result: FAILED" \
  "edit src/zones.rs 's/\n            \| Move::TopToWaiting\(_\)//; s/\| Move::ToMat\(\.\.\) => Vis::Public,/| Move::ToMat(..) | Move::TopToWaiting(_) => Vis::Public,/'" \
  "the_cards_of_the_group_are_hidden_from_the_other_player"
expect a_group_s_acts_name_one_card "test result: FAILED" \
  "edit src/view.rs 's/Move::SelectedToWaiting\(\.\.\) => less\(kinds, &before\.selected, &after\.selected\),//'" \
  "the_acts_of_a_group_name_each_of_its_cards"
expect the_waiting_cap_refuses_a_kingdom "test result: FAILED" \
  "edit src/zones.rs 's/WAITING_CAP: usize = 352;/WAITING_CAP: usize = 340;/'" \
  "group_bounds_and_the_worst_kingdom"
expect a_lost_group_taken_for_a_haven_s "test result: FAILED" \
  "edit src/selfcheck/mats.rs 's/None => add\(&mut self\.lost\[at\], c, 1\),/None => {}/'" \
  "a_gear_played_again_by_a_throne_room_out_of_play_loses_one_group"
expect haggler_gains_a_victory_card "test result: FAILED" \
  "edit src/cards/hinterlands/haggler.rs 's/ && !s\.types_of\(card\)\.has\(Types::VICTORY\)//'" \
  "cards::hinterlands::haggler::"
expect haggler_hears_every_gain "test result: FAILED" \
  "edit src/cards/hinterlands/haggler.rs 's/\n        f\.bought\n/\n        f.moved.is_some()\n/'" \
  "cards::hinterlands::haggler::"
expect hoard_hears_every_purchase "test result: FAILED" \
  "edit src/cards/prosperity/hoard.rs 's/f\.bought && f\.moved\.is_some_and\(\|card\| s\.types_of\(card\)\.has\(Types::VICTORY\)\)/f.bought/'" \
  "cards::prosperity::hoard::"
expect collection_hears_victory_cards "test result: FAILED" \
  "edit src/cards/prosperity/collection.rs 's/s\.types_of\(card\)\.has\(Types::ACTION\)/!s.types_of(card).has(Types::TREASURE)/'" \
  "cards::prosperity::collection::"
expect listener_record_owes_one_act_a_card "test result: FAILED" \
  "edit src/selfcheck/listeners.rs 's/self\.owed\[i\] \+= self\.made\[i\];/self.owed[i] += self.made[i].min(1);/'" \
  "selfcheck_runs_clean_with_the_listeners"
expect a_chosen_hoard_effect_gains_nothing "after buying" \
  "edit src/cards/prosperity/hoard.rs 's/h\.plan\(\)\.gain\(f\.player, gold, GainTo::Discard\);/let _ = gold;/'" \
  "selfcheck_runs_clean_with_the_listeners"
expect a_chosen_hoard_effect_gains_twice "after buying" \
  "edit src/cards/prosperity/hoard.rs 's/h\.plan\(\)\.gain\(f\.player, gold, GainTo::Discard\);/let mut p = h.plan(); p.gain(f.player, gold, GainTo::Discard); p.gain(f.player, gold, GainTo::Discard);/'" \
  "selfcheck_runs_clean_with_the_listeners"
expect haggler_s_card_goes_to_the_hand "not onto the discard pile" \
  "edit src/cards/hinterlands/haggler.rs 's/card, GainTo::Discard\);/card, GainTo::Hand);/'" \
  "selfcheck_runs_clean_with_the_listeners"
expect lost_city_waits_after_any_game_with_a_listener "test result: FAILED" \
  "edit src/selfcheck/listeners.rs 's/self\.made != \[0; 3\] \|\| log/true || log/'" \
  "the_listener_record_reports_each_difference"
expect a_listening_row_without_its_column "Haggler: no on_gain" \
  "edit src/setup.rs 's/(row\(id::HAGGLER[^\n]*?)\.on_gain\(\d+\)/\$1/'" \
  "each_listening_row_has_the_column_of_its_window"

# Prosperity (m2-prosperity-a): one mistake a card, two where the card has two sides, and the
# self-check's recount.
expect workers_village_without_its_buy "test result: FAILED" \
  "edit src/cards/prosperity/worker_s_village.rs 's/p\.add_buys\(1\);//'" \
  "cards::prosperity::worker_s_village::"
expect monument_gives_two_tokens "test result: FAILED" \
  "edit src/cards/prosperity/monument.rs 's/p\.add_vp\(me\.owner\(\), 1\);/p.add_vp(me.owner(), 2);/'" \
  "cards::prosperity::monument::"
expect bank_does_not_count_itself "test result: FAILED" \
  "edit src/cards/prosperity/bank.rs 's/add_coins\(treasures\)/add_coins(treasures.saturating_sub(1))/'" \
  "cards::prosperity::bank::"
expect expand_gains_two_more_only "test result: FAILED" \
  "edit src/cards/prosperity/expand.rs 's/plus\(3\)/plus(2)/'" \
  "cards::prosperity::expand::"
expect bishop_a_token_a_coin "test result: FAILED" \
  "edit src/cards/prosperity/bishop.rs 's/\.coins \/ 2;/.coins;/'" \
  "cards::prosperity::bishop::"
expect bishop_other_player_not_asked "test result: FAILED" \
  "edit src/cards/prosperity/bishop.rs 's/p\.ask\(MayTrash \{ other: owner\.other\(\) \}\);//'" \
  "cards::prosperity::bishop::"
expect rabble_order_shown_to_the_attacker "test result: FAILED" \
  "edit src/cards/prosperity/rabble.rs 's/let shown = h\.state\(\)\.only_kind\(aside\)\.is_some\(\);/let shown = true;/'" \
  "cards::prosperity::rabble::"
expect rabble_top_card_shown "test result: FAILED" \
  "edit src/cards/prosperity/rabble.rs 's/p\.aside_to_deck\(self\.victim, card, false\);/p.aside_to_deck(self.victim, card, true);/'" \
  "the_attacker_does_not_see_the_order"
expect city_buys_with_one_empty_pile "test result: FAILED" \
  "edit src/cards/prosperity/city.rs 's/empty >= 2/empty >= 1/'" \
  "cards::prosperity::city::"
expect magnate_hides_the_hand "test result: FAILED" \
  "edit src/cards/prosperity/magnate.rs 's/p\.reveal_hand\(owner\);//'" \
  "cards::prosperity::magnate::"
expect vault_draws_for_one_discard "test result: FAILED" \
  "edit src/cards/prosperity/vault.rs 's/u8::from\(n == 2\)/u8::from(n >= 1)/'" \
  "cards::prosperity::vault::"
expect anvil_gains_up_to_five "test result: FAILED" \
  "edit src/cards/prosperity/anvil.rs 's/Cost::coins\(4\)/Cost::coins(5)/'" \
  "cards::prosperity::anvil::"
expect anvil_left_to_play_all "test result: FAILED" \
  "edit src/cards/prosperity/anvil.rs 's/Autoplay::Unsafe;/Autoplay::Safe;/'" \
  "cards::prosperity::anvil::"
expect forge_gains_a_cheaper_card "test result: FAILED" \
  "edit src/cards/prosperity/forge.rs 's/s\.cost_of\(card\) == Cost::coins\(self\.coins\)/s.cost_of(card).le(Cost::coins(self.coins))/'" \
  "cards::prosperity::forge::"
expect king_s_court_plays_twice "test result: FAILED" \
  "edit src/cards/prosperity/king_s_court.rs 's/Some\(self\.me\), 3\)/Some(self.me), 2)/'" \
  "cards::prosperity::king_s_court::"
expect rabble_keeps_the_revealed_actions "test result: FAILED" \
  "edit src/cards/prosperity/rabble.rs 's/Types::ACTION\.with\(Types::TREASURE\)/Types::TREASURE/'" \
  "cards::prosperity::rabble::"
expect expand_forgets_potion_and_debt "test result: FAILED" \
  "edit src/cards/prosperity/expand.rs 's/h\.state\(\)\.cost_of\(card\)\.plus\(3\)/Cost::coins(h.state().cost_of(card).coins + 3)/'" \
  "cards::prosperity::expand::"
expect vault_shows_the_other_hand "test result: FAILED" \
  "edit src/cards/prosperity/vault.rs 's/(        p\.draw\(self\.other, u8::from\(n == 2\)\);\n)/\$1        p.reveal_hand(self.other);\n/'" \
  "cards::prosperity::vault::"
expect bishop_declined_shows_the_hand "test result: FAILED" \
  "edit src/cards/prosperity/bishop.rs 's/if let Some\(card\) = a \{/if a.is_none() { h.plan().reveal_hand(self.other); } else if let Some(card) = a {/'" \
  "cards::prosperity::bishop::"
expect anvil_declined_shows_the_hand "test result: FAILED" \
  "edit src/cards/prosperity/anvil.rs 's/let Some\(card\) = a else \{ return \};/let Some(card) = a else { h.plan().reveal_hand(self.owner); return };/'" \
  "cards::prosperity::anvil::"
expect king_s_court_declined_shows_the_hand "test result: FAILED" \
  "edit src/cards/prosperity/king_s_court.rs 's/let Some\(card\) = a else \{ return \};/let Some(card) = a else { h.plan().reveal_hand(self.me.owner()); return };/'" \
  "cards::prosperity::king_s_court::"
expect one_window_a_kind_of_a_large_set "test result: FAILED" \
  "edit src/turn.rs 's/if n > 1 \{\n(\s+)\/\/ The marks/if n > 99 {\n\$1\/\/ The marks/'" \
  "each_card_of_a_large_set_has_its_window"
expect own_windows_of_a_large_set_out_of_the_stack_bound "test result: FAILED" \
  "edit src/setup.rs 's/if own\(c\) && !in_chain\(c\) \{ kingdom_pile_size\(c\) as usize \}/if own(c) \&\& !in_chain(c) { 1 }/'" \
  "prosperity_bounds_and_the_kingdoms_setup_refuses"
expect prosperity_record_reads_costs_after_the_step "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/cost\(before, c\)/cost(s, c)/g'" \
  "a_highway_of_the_ended_turn_still_lowers_what_the_prosperity_record_reads"
expect prosperity_record_counts_a_play_by_a_plain_way "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/if way != id::WAY_OF_THE_MOUSE \{/if false \&\& way != id::WAY_OF_THE_MOUSE {/'" \
  "the_records_agree_on_the_newer_cards_played_by_a_way"
expect prosperity_record_counts_over_a_card_under_it "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/ \&\& !ran_on\(before, s, card\)//'" \
  "a_monument_is_not_counted_while_a_reckless_shop_has_its_second_time_left"
expect allies_record_counts_a_town_with_what_follows "test result: FAILED" \
  "edit src/selfcheck/allies.rs 's/ \&\& !ran_on\(before, s, id::TOWN\)//'" \
  "a_town_and_an_innkeeper_are_counted_alone"
expect allies_record_counts_an_innkeeper_with_what_follows "test result: FAILED" \
  "edit src/selfcheck/allies.rs 's/ \&\& !ran_on\(before, s, card\)//'" \
  "a_town_and_an_innkeeper_are_counted_alone"
expect hex_record_refuses_a_treasure_a_card_plays_at_night "test result: FAILED" \
  "edit src/selfcheck.rs 's/ \&\& !called \&\& !by_a_card/ \&\& !called/'" \
  "a_courier_plays_a_treasure_at_night"
expect trash_record_misses_a_horn_of_plenty_by_courier "test result: FAILED" \
  "edit src/selfcheck.rs 's/by == id::COURIER \|\| plays_picked/plays_picked/'" \
  "each_horn_of_plenty_a_courier_plays_is_counted"
expect followed_record_counts_the_draw_of_a_shop_around "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/mate \|\| goes_on_around\(before, f\.card\)/mate/'" \
  "hideout_scholar_and_old_witch_are_followed"
expect followed_record_counts_the_draw_of_a_first_mate "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/mate \|\| goes_on_around/goes_on_around/'" \
  "hideout_scholar_and_old_witch_are_followed"
expect allies_record_takes_a_spent_coffers_for_an_answer "test result: FAILED" \
  "edit src/selfcheck/allies.rs 's/!c\.is_token_move\(d\.kind\)/c != Choice::PAY_DEBT/'" \
  "the_later_records_allow_for_the_spent_tokens"
expect allies_record_forgets_the_trash_at_a_spent_coffers "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(&mut self\.allies, c\.is_token_move\(d\.kind\)\)/(\&mut self.allies, c == Choice::PAY_DEBT)/'" \
  "the_later_records_allow_for_the_spent_tokens"
expect sea_trade_record_counts_a_spent_coffers_as_a_pick "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/matches!\(c, Choice::Card\(_\)\)/c != Choice::Stop/'" \
  "the_later_records_allow_for_the_spent_tokens"
expect followed_record_blind_to_the_card_token "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/due: cards_due\(before, p, &log\[\.\.i\], text\)/due: text/'" \
  "the_later_records_allow_for_the_spent_tokens"
expect way_record_draws_for_the_pig_under_the_card_token "test result: FAILED" \
  "edit src/selfcheck.rs 's/cards_due\(s, p, &\[\], 1\)/1/'" \
  "the_later_records_allow_for_the_spent_tokens"
expect token_record_misses_the_draw_of_a_sea_trade "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/event: id::SEA_TRADE \}/event: id::AMASS }/'" \
  "the_later_records_allow_for_the_spent_tokens"
expect prosperity_record_deaf_to_first_mate "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/if mate_left\(before, s\) \{/if false \&\& mate_left(before, s) {/'" \
  "a_first_mate_that_draws_up_is_not_a_wrong_count"
expect prosperity_record_allows_six_without_a_first_mate_leaving "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/if mate_left\(before, s\) \{/if true {/'" \
  "six_cards_are_allowed_only_when_a_first_mate_left"
expect rabble_record_blind_to_the_discard "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/\(discarded != want\)\.then/(false \&\& discarded != want).then/'" \
  "the_rabble_record_reports_a_wrong_discard"
expect vault_record_outlives_the_vault "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/if pick\(d\) &&/if false \&\& pick(d) \&\&/; s/ \|\| self\.turn != before\.turn\.number//'" \
  "a_vault_that_discards_nothing_is_not_read_into_the_next_turn"
expect prosperity_record_blind_to_bank "test result: FAILED" \
  "edit src/selfcheck/prosperity.rs 's/\(got != want\)\.then\(\|\| format!\(\"Bank/(got > want + 99).then(|| format!(\"Bank/'" \
  "the_prosperity_records_report_a_wrong_count"
expect allies_record_deaf_to_first_mate "test result: FAILED" \
  "edit src/selfcheck/allies.rs 's/let drew_up = mate_left\(before, s\)/let drew_up = false/'" \
  "a_first_mate_s_draw_is_not_the_innkeeper_s"
expect town_gives_one_action "test result: FAILED" \
  "edit src/cards/allies/town.rs 's/p\.add_actions\(2\)/p.add_actions(1)/'" \
  "cards::allies::town::"
expect innkeeper_discards_two_after_three "test result: FAILED" \
  "edit src/cards/allies/innkeeper.rs 's/n: 3 \}/n: 2 }/'" \
  "cards::allies::innkeeper::"
expect marquis_cuts_to_nine "test result: FAILED" \
  "edit src/cards/allies/marquis.rs 's/saturating_sub\(10\)/saturating_sub(9)/'" \
  "cards::allies::marquis::"
expect hunter_takes_no_victory "test result: FAILED" \
  "edit src/cards/allies/hunter.rs 's/\(at\.\.3\)\.find/(at..2).find/'" \
  "cards::allies::hunter::"
expect sentinel_trashes_one "test result: FAILED" \
  "edit src/cards/allies/sentinel.rs 's/looked\.min\(2\)/looked.min(1)/'" \
  "cards::allies::sentinel::"
expect modify_gains_three_more "test result: FAILED" \
  "edit src/cards/allies/modify.rs 's/\.plus\(2\)/.plus(3)/'" \
  "cards::allies::modify::"
expect carpenter_never_trashes "test result: FAILED" \
  "edit src/cards/allies/carpenter.rs 's/if empty == 0 \{/if empty < 9 {/'" \
  "cards::allies::carpenter::"
expect courier_offers_any_card "test result: FAILED" \
  "edit src/cards/allies/courier.rs 's/a\.is_none_or\(\|c\| s\.types_of\(c\)\.has\(Types::ACTION\.with\(Types::TREASURE\)\)\)/true/'" \
  "cards::allies::courier::"
expect barbarian_gives_a_dearer_card "test result: FAILED" \
  "edit src/cards/allies/barbarian.rs 's/\.lt\(s\.cost_of\(self\.trashed\)\)/.le(s.cost_of(self.trashed))/'" \
  "cards::allies::barbarian::"
expect barbarian_curses_for_three "test result: FAILED" \
  "edit src/cards/allies/barbarian.rs 's/Cost::coins\(3\)/Cost::coins(4)/'" \
  "cards::allies::barbarian::"
expect hideout_curses_for_a_treasure "test result: FAILED" \
  "edit src/cards/renaissance/hideout.rs 's/has\(Types::VICTORY\)/has(Types::TREASURE)/'" \
  "cards::renaissance::hideout::"
expect scholar_draws_six "test result: FAILED" \
  "edit src/cards/renaissance/scholar.rs 's/p\.draw\(me\.owner\(\), 7\)/p.draw(me.owner(), 6)/'" \
  "cards::renaissance::scholar::"
expect seer_takes_a_five_cost "test result: FAILED" \
  "edit src/cards/renaissance/seer.rs 's/\(2\.\.=4\)\.contains/(2..=5).contains/'" \
  "cards::renaissance::seer::"
expect a_shown_card_reaches_the_hand_unknown "test result: FAILED" \
  "edit src/zones.rs 's/Some\(i\) => (self\.from_deck\(p, i, Loc::Hand\(p\), l, pick\)),/Some(i) => { let d = \$1; self.own[p.index()].hand_seen.forget(card); d }/'" \
  "zones::tests::row_shown_to_hand cards::renaissance::seer::"
expect a_shown_card_leaves_from_the_top "test result: FAILED" \
  "edit src/zones.rs 's/kinds\?\.iter\(\)\.position\(\|&k\| k == card\)/kinds?.contains(&card).then_some(0)/'" \
  "zones::tests::row_shown_to_hand cards::renaissance::seer::"
expect a_card_is_taken_openly_from_among_hidden_ones "test result: FAILED" \
  "edit src/zones.rs 's/top\.map\(\|c\| c\.card\(\)\.filter\(\|&\(_, seen\)\| seen == Seen::BOTH\)/top.map(|c| c.card()/'" \
  "zones::tests::row_shown_to_hand"
expect a_card_shown_twice_in_place_counts_twice "test result: FAILED" \
  "edit src/obscheck.rs 's/x\.verb == IN_PLACE && e\.at == Some\(ix\) && e\.cards == x\.cards/false/'" \
  "obscheck::tests::a_card_two_plays"
expect another_card_shown_there_hides_the_first "test result: FAILED" \
  "edit src/obscheck.rs 's/ && e\.cards == x\.cards =>/ =>/'" \
  "obscheck::tests::a_card_revealed_on_the_deck"
expect a_tally_reads_a_turn_that_ended "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/s\.turn\.number != before\.turn\.number \|\| //'" \
  "a_turn_that_ends_in_the_step_of_a_judged_card"
expect old_witch_trashes_any_non_copper "test result: FAILED" \
  "edit src/cards/renaissance/old_witch.rs 's/s\.id\(c\) == id::CURSE/s.id(c) != id::COPPER/'" \
  "cards::renaissance::old_witch::"
expect aristocrat_forgets_the_fifth "test result: FAILED" \
  "edit src/cards/rising_sun/aristocrat.rs 's/1 \| 5 =>/1 =>/'" \
  "cards::rising_sun::aristocrat::"
expect artist_counts_every_name "test result: FAILED" \
  "edit src/cards/rising_sun/artist.rs 's/s\.count\(at, k\) == 1/s.count(at, k) > 0/'" \
  "cards::rising_sun::artist::"
expect rice_counts_one_card_s_types "test result: FAILED" \
  "edit src/cards/rising_sun/rice.rs 's/types\.get\(\) \| s\.types_of\(k\)\.0/s.types_of(k).0/'" \
  "cards::rising_sun::rice::"
expect rice_broker_draws_four_for_an_action "test result: FAILED" \
  "edit src/cards/rising_sun/rice_broker.rs 's/p\.draw\(self\.owner, 5\)/p.draw(self.owner, 4)/'" \
  "cards::rising_sun::rice_broker::"
expect amass_stops_at_four "test result: FAILED" \
  "edit src/cards/rising_sun/amass.rs 's/Cost::coins\(5\)/Cost::coins(4)/'" \
  "cards::rising_sun::amass::"
expect gather_gains_the_dearest_first "test result: FAILED" \
  "edit src/cards/rising_sun/gather.rs 's/for coins in 3\.\.=5/for coins in (3..=5).rev()/'" \
  "cards::rising_sun::gather::"
expect sea_trade_trashes_one_more "test result: FAILED" \
  "edit src/cards/rising_sun/sea_trade.rs 's/max: self\.n \}/max: self.n + 1 }/'" \
  "cards::rising_sun::sea_trade::"

expect chariot_race_s_shown_card_not_read "test result: FAILED" \
  "edit src/obscheck.rs 's/\(id::CHARIOT_RACE, 1\),/(id::CHARIOT_RACE, 0),/'" \
  "a_deck_card_only_the_marks_show_fails_the_pair"

# Empires (m2-empires-a): City Quarter drawing for every card held; Royal Blacksmith discarding one
# Copper; Delve without its Buy; Windfall over a full discard pile; Chariot Race winning a tie;
# Sacrifice giving a Victory card that is an Action no tokens; Dominate and Ritual going on with no card gained; Wedding's
# tokens doubled; Salt the Earth taking any card; a game with victory tokens encoded.
expect city_quarter_draws_for_every_card_held "test result: FAILED" \
  "edit src/cards/empires/city_quarter.rs 's/count_of\(Loc::Hand\(owner\), Types::ACTION\)/size(Loc::Hand(owner)) as u8/'" \
  "cards::empires::city_quarter::"
expect royal_blacksmith_discards_one_copper "test result: FAILED" \
  "edit src/cards/empires/royal_blacksmith.rs 's/p\.then\(self\);\n/\n/'" \
  "cards::empires::royal_blacksmith::"
expect delve_gives_no_buy "test result: FAILED" \
  "edit src/cards/empires/delve.rs 's/p\.add_buys\(1\);/p.add_buys(0);/'" \
  "cards::empires::delve::"
expect windfall_with_a_full_discard_pile "test result: FAILED" \
  "edit src/cards/empires/windfall.rs 's/ && s\.size\(Loc::Discard\(buyer\)\) == 0//'" \
  "cards::empires::windfall::"
expect chariot_race_wins_a_tie "test result: FAILED" \
  "edit src/cards/empires/chariot_race.rs 's/s\.cost_of\(theirs\)\.lt\(s\.cost_of\(mine\)\)/!s.cost_of(mine).lt(s.cost_of(theirs))/'" \
  "cards::empires::chariot_race::"
expect sacrifice_gives_an_action_no_victory_gift "test result: FAILED" \
  "edit src/cards/empires/sacrifice.rs 's/if types\.has\(Types::VICTORY\)/if types.has(Types::VICTORY) && !types.has(Types::ACTION)/'" \
  "cards::empires::sacrifice::"
expect dominate_points_without_a_province "test result: FAILED" \
  "edit src/cards/empires/dominate.rs 's/if did\.moved > 0 \{/{/'" \
  "cards::empires::dominate::"
expect ritual_trashes_without_a_curse "test result: FAILED" \
  "edit src/cards/empires/ritual.rs 's/if did\.moved > 0 \{/{/'" \
  "cards::empires::ritual::"
expect ritual_owes_the_cost_after_the_step "test result: FAILED" \
  "edit src/selfcheck.rs 's/r\.see\(a\.decision, a\.card\);/r.see(a.decision, s.named(a.choice));/'" \
  "a_ritual_after_a_highway_owes_the_lowered_cost"
expect race_compares_the_costs_after_the_step "test result: FAILED" \
  "edit src/selfcheck.rs 's/let cost = \|c: CardId\| before\.slot_of\(c\)\.map\(\|k\| before\.cost_of\(k\)\);/let cost = |c: CardId| s.slot_of(c).map(|k| s.cost_of(k));/'" \
  "a_race_under_highways_compares_the_lowered_costs"
expect empires_record_blind_beside_a_trigger "test result: FAILED" \
  "edit src/selfcheck.rs 's/ \|\| !done \|\| s\.turn\.number/ || !done || others || s.turn.number/'" \
  "sacrifice_s_actions_are_counted_over_a_card_that_draws_when_trashed"
expect wedding_gives_two_tokens "test result: FAILED" \
  "edit src/cards/empires/wedding.rs 's/p\.add_vp\(buyer, 1\);/p.add_vp(buyer, 2);/'" \
  "cards::empires::wedding::"
expect salt_the_earth_takes_any_supply_card "test result: FAILED" \
  "edit src/cards/empires/salt_the_earth.rs 's/s\.types_of\(card\)\.has\(Types::VICTORY\) && //'" \
  "cards::empires::salt_the_earth::"
expect empires_token_game_encoded "test result: FAILED" \
  "edit src/encode.rs 's/TOKEN_GIVERS\.iter\(\)\.find/[id::TOMB].iter().find/'" \
  "a_game_that_can_give_victory_tokens_is_refused_by_the_encoding"
# Legionary cutting the hand to three, or drawing its victim nothing; Advance gaining a card that is no Action; Banquet
# gaining a Victory card; the self-check's Debt record blind to a purchase.
expect legionary_leaves_three_cards "test result: FAILED" \
  "edit src/cards/empires/legionary.rs 's/saturating_sub\(2\)/saturating_sub(3)/'" \
  "cards::empires::legionary::"
expect legionary_victim_draws_nothing "test result: FAILED" \
  "edit src/cards/empires/legionary.rs 's/p\.draw\(victim, 1\);/p.draw(victim, 0);/'" \
  "cards::empires::legionary::"
expect advance_gains_any_card "test result: FAILED" \
  "edit src/cards/empires/advance.rs 's/s\.types_of\(card\)\.has\(Types::ACTION\) && //'" \
  "cards::empires::advance::"
expect banquet_gains_a_victory_card "test result: FAILED" \
  "edit src/cards/empires/banquet.rs 's/!s\.types_of\(card\)\.has\(Types::VICTORY\) && //'" \
  "cards::empires::banquet::"
expect debt_record_takes_no_purchase "test result: FAILED" \
  "edit src/selfcheck.rs 's/self\.0\[controller\.index\(\)\] \+= /self.0[controller.index()] += 0 * /'" \
  "the_debt_record_fails_a_purchase_that_gives_no_debt"
# Legionary: the self-check's record blind to the reveal and to a draw before the cut; the whole hand shown.
# Advance asking for a gain after a refused trash, or stopping at five coins. Chariot Race showing the hand,
# or drawing past the card it revealed.
expect legionary_record_takes_no_reveal "test result: FAILED" \
  "edit src/selfcheck.rs 's/ && !log\.iter\(\)\.any\(shows\)/ \&\& false \&\& !log.iter().any(shows)/'" \
  "the_empires_record_fails_a_wrong_legionary"
expect legionary_record_takes_an_early_draw "test result: FAILED" \
  "edit src/selfcheck.rs 's/Verb::Draw if self\.discarded != self\.due =>/Verb::Draw if false =>/'" \
  "the_empires_record_fails_a_wrong_legionary"
expect legionary_shows_the_hand "test result: FAILED" \
  "edit src/cards/empires/legionary.rs 's/p\.reveal\(self\.me\.owner\(\), gold\);/let _ = gold; p.reveal_hand(self.me.owner());/'" \
  "only_the_gold_is_shown"
expect advance_gains_after_a_refusal "test result: FAILED" \
  "edit src/cards/empires/advance.rs 's/let Some\(card\) = a else \{ return \};\n        let mut p = h\.plan\(\);\n        p\.trash\(self\.buyer, card, Loc::Hand\(self\.buyer\)\);/let mut p = h.plan();\n        if let Some(card) = a { p.trash(self.buyer, card, Loc::Hand(self.buyer)); }/'" \
  "a_refused_trash_asks_for_no_gain"
expect advance_stops_at_five "test result: FAILED" \
  "edit src/cards/empires/advance.rs 's/Cost::coins\(6\)/Cost::coins(5)/'" \
  "an_action_costing_six_is_offered"
expect chariot_race_shows_the_hand "test result: FAILED" \
  "edit src/cards/empires/chariot_race.rs 's/p\.draw\(self\.owner, 1\);/p.draw(self.owner, 1);\n        p.reveal_hand(self.owner);/'" \
  "only_the_card_drawn_is_shown_of_the_hand"
expect chariot_race_draws_past_the_shown_card "test result: FAILED" \
  "edit src/cards/empires/chariot_race.rs 's/p\.put_back\(self\.owner\);/\n/'" \
  "the_card_shown_is_the_card_drawn"
expect fairgrounds_counts_four_names "test result: FAILED" \
  "edit src/cards/cornucopia/fairgrounds.rs 's/\/ 5 \* 2/\/ 4 * 2/'" \
  "cards::cornucopia::fairgrounds::"
expect shop_offers_a_name_in_play "test result: FAILED" \
  "edit src/cards/cornucopia/shop.rs 's/ && s\.count\(Loc::InPlay\(self\.owner\), c\) == 0//'" \
  "cards::cornucopia::shop::"
expect shop_without_the_coin "test result: FAILED" \
  "edit src/cards/cornucopia/shop.rs 's/p\.add_coins\(1\);//'" \
  "cards::cornucopia::shop::"
expect menagerie_allows_a_name_twice "test result: FAILED" \
  "edit src/cards/cornucopia/menagerie.rs 's/> 1\);/> 2);/'" \
  "cards::cornucopia::menagerie::"
expect hamlet_gives_an_action_for_the_buy "test result: FAILED" \
  "edit src/cards/cornucopia/hamlet.rs 's/p\.add_buys\(1\);/p.add_actions(1);/'" \
  "cards::cornucopia::hamlet::"
expect hunting_party_takes_a_name_held_once "test result: FAILED" \
  "edit src/cards/cornucopia/hunting_party.rs 's/c\) > 0\)/c) > 1)/'" \
  "cards::cornucopia::hunting_party::"
expect horn_of_plenty_forgets_itself "test result: FAILED" \
  "edit src/cards/cornucopia/horn_of_plenty.rs 's/names\(Loc::InPlay\(me\.owner\(\)\)\)/names(Loc::InPlay(me.owner())) - 1/'" \
  "cards::cornucopia::horn_of_plenty::"
expect horn_of_plenty_stays_after_a_victory_card "test result: FAILED" \
  "edit src/cards/cornucopia/horn_of_plenty.rs 's/h\.plan\(\)\.trash_this\(self\.me\);//'" \
  "cards::cornucopia::horn_of_plenty::"
expect carnival_takes_every_card "test result: FAILED" \
  "edit src/cards/cornucopia/carnival.rs 's/cards\[\.\.i\]\.contains\(card\)/i > 9/'" \
  "cards::cornucopia::carnival::"
expect remake_gains_up_to_the_cost "test result: FAILED" \
  "edit src/cards/cornucopia/remake.rs 's/s\.cost_of\(card\) == self\.cost/s.cost_of(card).le(self.cost)/'" \
  "cards::cornucopia::remake::"
expect advisor_lets_its_player_pick "test result: FAILED" \
  "edit src/cards/guilds/advisor.rs 's/self\.owner\.other\(\)/self.owner/'" \
  "cards::guilds::advisor::"
expect jester_curses_a_treasure "test result: FAILED" \
  "edit src/cards/cornucopia/jester.rs 's/has\(Types::VICTORY\)/has(Types::TREASURE)/'" \
  "cards::cornucopia::jester::"
expect jester_gives_mine_away "test result: FAILED" \
  "edit src/cards/cornucopia/jester.rs 's/Side::Mine => self\.owner,/Side::Mine => self.victim,/'" \
  "cards::cornucopia::jester::"
expect soothsayer_draws_without_a_curse "test result: FAILED" \
  "edit src/cards/guilds/soothsayer.rs 's/did\.moved > 0/true/'" \
  "cards::guilds::soothsayer::"
expect baker_gives_no_coffers "test result: FAILED" \
  "edit src/cards/guilds/baker.rs 's/p\.add_coffers\(me\.owner\(\), 1\);//'" \
  "cards::guilds::baker::"
expect spent_coffers_gives_no_coin "test result: FAILED" \
  "edit src/turn.rs 's/gain_coins\(s, 1\);//'" \
  "cards::guilds::baker::"
expect relic_gives_the_token_to_its_player "test result: FAILED" \
  "edit src/cards/adventures/relic.rs 's/give_minus_card\(victim\)/give_minus_card(victim.other())/'" \
  "cards::adventures::relic::"
expect token_record_compares_a_coffers_over_a_step_that_went_on "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/ && s\.stack\.as_slice\(\) == before\.stack\.as_slice\(\)//'" \
  "a_coffers_spent_where_the_step_goes_on"
expect token_record_misses_an_empty_draw_before_clean_up "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/if to_draw\(before, p\) == 0 \{/if false {/'" \
  "an_empty_draw_that_ends_the_turn"
expect menagerie_record_takes_a_spent_coffers_off_the_coins "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/(super::coins_due\(s, is\.coins\)),/\$1 - coffers,/'" \
  "a_spent_coffers_that_gives_no_coin"
expect desperation_record_ignores_the_coin_token "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/(let want = \(buys, coins \+ )super::coins_due\(before, due\)(\);\n            if )/\$1due\$2/'" \
  "the_coins_at_desperations_question"
expect desperation_record_reads_a_token_move_as_its_answer "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/same_turn && !c\.is_token_move\(d\.kind\)/same_turn/'" \
  "the_coins_at_desperations_question"
expect no_coin_takes_the_coin_token "test result: FAILED" \
  "edit src/turn.rs 's/let less = u8::from\(n > 0 && /let less = u8::from(/'" \
  "no_coin_and_a_draw_of_none"
expect a_draw_of_none_takes_the_card_token "test result: FAILED" \
  "edit src/turn.rs 's/if left == 0 \|\| kind == Drawing::Take/if kind == Drawing::Take/'" \
  "no_coin_and_a_draw_of_none"
expect first_mate_draws_under_the_card_token "test result: FAILED" \
  "edit src/cards/plunder/first_mate.rs 's/\.draw_up\(/.draw(/'" \
  "under_the_card_token_still_draws_to_six"
expect scrap_s_sixth_pick_spends_a_villager "test result: FAILED" \
  "edit src/decision.rs 's/\(self == Choice::SPEND_VILLAGER && kind == [^\n]*?\}\)/self == Choice::SPEND_VILLAGER/'" \
  "scrap_keeps_its_sixth_pick"
expect journey_token_never_turns_back "test result: FAILED" \
  "edit src/turn.rs 's/marks \^= Tokens::JOURNEY_DOWN/marks |= Tokens::JOURNEY_DOWN/'" \
  "the_journey_token_turns_back"
expect one_coffers_too_many_removed "test result: FAILED" \
  "edit src/turn.rs 's/saturating_sub\(n as u16\);(\s*\}\s*Counter::MinusCard)/saturating_sub(n as u16 + 1);\$1/'" \
  "the_journey_token_turns_back"
expect minus_card_token_takes_no_card "test result: FAILED" \
  "edit src/turn.rs 's/let left = lose_minus_card\(s, player, left, kind\);/lose_minus_card(s, player, left, kind);/'" \
  "cards::adventures::relic::"
expect cards_looked_at_are_drawn "test result: FAILED" \
  "edit src/cards/dark_ages/catacombs.rs 's/p\.take_looked\(/p.draw(/'" \
  "cards::dark_ages::catacombs::"
expect chariot_race_shows_a_card_it_did_not_draw "test result: FAILED" \
  "edit src/cards/empires/chariot_race.rs 's/if owes \{/if false {/'" \
  "cards::empires::chariot_race::"
expect token_record_lets_a_token_go_for_nothing "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/self == Lies::Maybe \|\| has == \(self == Lies::Yes\)/!has || self != Lies::No/'" \
  "selfcheck::tokens::"
expect token_record_lets_a_token_last "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/self == Lies::Maybe \|\| has == \(self == Lies::Yes\)/has || self != Lies::Yes/'" \
  "selfcheck::tokens::"
expect token_record_reads_no_next_hand "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/if !late \&\& /if false \&\& /'" \
  "selfcheck::tokens::"
expect token_record_counts_no_coffers "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/let counted = .*/let counted = true;/'" \
  "selfcheck::tokens::"
expect token_record_misses_way_of_the_sheep "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/if \[id::WAY_OF_THE_SHEEP, id::WAY_OF_THE_MONKEY, id::WAY_OF_THE_MULE, id::WAY_OF_THE_SEAL\]\.contains\(&way\) \{/if false {/'" \
  "selfcheck::tokens::"
expect token_record_misses_a_card_that_gives_coins "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/    id::VASSAL,/    id::VILLAGE,/'" \
  "a_vassal_played_as_the_turn_ends every_card_that_gives_coins_or_draws_one_is_listed"
expect token_record_misses_a_card_that_draws_one "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/    id::PAWN,\n    id::SCRAP,/    id::SMITHY,\n    id::SCRAP,/'" \
  "every_card_that_gives_coins_or_draws_one_is_listed"
expect token_record_reads_an_older_clean_up "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/ \|\| s\.turn\.phase == Phase::Cleanup;/;/'" \
  "a_clean_up_that_discards_nothing_and_stops_reads_the_card_token"
expect token_record_misses_a_turn_passed_in_the_step "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/filter\(\|&p\| passed \|\| p == s\.turn\.player\)/filter(|&p| p == s.turn.player)/'" \
  "a_coin_at_the_start_of_a_turn_passed_in_the_step_takes_the_token"
expect ball_is_listed_and_never_drawn "test result: FAILED" \
  "edit src/selfcheck.rs 's/\"Sea Trade\",\n            \"Ball\",/\"Sea Trade\",\n            \"Delve\",/'" \
  "selfcheck::tests::the_token_pool_draws_ball"
expect observation_shows_no_minus_card_token "test result: FAILED" \
  "edit src/observe.rs 's/self\.masked\.has_minus_card\(p\)/false/'" \
  "observe::tests::the_observation_gives_each_player_s_tokens"
expect ducat_trashes_any_card "test result: FAILED" \
  "edit src/cards/renaissance/ducat.rs 's/s\.id\(c\) == id::COPPER/true/'" \
  "cards::renaissance::ducat::"
expect names_record_forgets_the_trashed_cost "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/self\.trashed = cost;/let _ = cost;/'" \
  "selfcheck::names::"
expect names_record_offers_nothing_wrong "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/\(got != want\)\.then/false.then/'" \
  "selfcheck::names::"
expect names_record_reads_no_log "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/if s\.has_way\(\) \{/if true {/'" \
  "selfcheck::names::"
expect names_record_skips_menagerie "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/menagerie\(before, d, \*player, log, i, \(asks, six\)\)/None/'" \
  "selfcheck::names::"
expect names_record_counts_a_later_shop_s_draw "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/\(own\.\.=last\)\.contains\(n\)/(own..=last + 9).contains(n)/'" \
  "selfcheck::names::"
expect names_record_counts_an_earlier_shop_s_draw "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/\(own\.\.=last\)\.contains\(n\)/(0..=last).contains(n)/'" \
  "selfcheck::names::"
expect names_record_reads_first_mate_s_draw "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/drawn > want && !drew_up/drawn > want/'" \
  "a_first_mate_s_draw_is_not_the_menagerie_s"
expect names_record_silent_on_any_hand_after_a_draw_up "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/drew_up \&\& s\.size\(Loc::Hand\(\*player\)\) <= 6/drew_up/'" \
  "a_draw_up_hides_the_menagerie_s_count_only_up_to_six_cards"
expect druid_record_follows_no_two_cards_of_a_minstrel "test result: FAILED" \
  "edit src/selfcheck.rs 's/cards\.windows\(2\)\.any\(\|w\| w\[0\] != w\[1\]\)/cards.len() > 1/'" \
  "minstrel_s_cards_of_one_name_are_followed"
expect horn_of_plenty_played_by_king_s_cache_trashed_before "test result: FAILED" \
  "edit src/selfcheck.rs 's/Asker::Card\(by\) => by == id::COURIER \|\| plays_picked\(by, d\.kind\.step\)\.is_some\(\),/Asker::Card(_) => false,/'" \
  "the_records_agree_where_the_cards_of_two_units_meet"
expect names_record_skips_carnival "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/carnival\(\*player, &log\[i \+ 1\.\.\]\),/None,/'" \
  "selfcheck::names::"
expect names_record_skips_hunting_party "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/hunting_party\(\*player, &log\[i \+ 1\.\.\]\),/None,/'" \
  "selfcheck::names::"
expect names_record_owes_soothsayer_nothing "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/curses\[player\.index\(\)\] \+= count;/let _ = count;/'" \
  "selfcheck::names::"
expect names_record_counts_fairgrounds_by_four "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/names \/ 5 \* 2/names \/ 4 * 2/'" \
  "selfcheck::names::"
expect names_record_trashes_no_horn "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/info\(card\)\.types\.has\(Types::VICTORY\)$/false \&\& info(card).types.has(Types::VICTORY)/m'" \
  "selfcheck::names::"
expect carnival_leaves_the_shown_cards_apart "test result: FAILED" \
  "edit src/cards/cornucopia/carnival.rs 's/p\.put_back\(owner\);//'" \
  "cards::cornucopia::carnival::"
expect hunting_party_leaves_the_shown_card_apart "test result: FAILED" \
  "edit src/cards/cornucopia/hunting_party.rs 's/p\.put_back\(owner\);//'" \
  "cards::cornucopia::hunting_party::"
# Nocturne, the cards that play in every phase (m2-nocturne-b): one edit a card.
expect bard_receives_nothing "test result: FAILED" \
  "edit src/cards/nocturne/bard.rs 's/p\.receive_boon\(me\.owner\(\)\);/let _ = me;/'" \
  "two_coins_and_the_next_boon"
expect tragic_hero_waits_for_nine "test result: FAILED" \
  "edit src/cards/nocturne/tragic_hero.rs 's/< 8 \{/< 9 {/'" \
  "eight_cards_after_the_draw_trash_it_for_a_treasure"
expect conclave_plays_a_name_in_play "test result: FAILED" \
  "edit src/cards/nocturne/conclave.rs 's/ && s\.count\(Loc::InPlay\(self\.owner\), card\) == 0//'" \
  "a_throne_room_cannot_play_the_same_name_twice"
expect cobbler_gains_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/nocturne/cobbler.rs 's/GainTo::Hand/GainTo::Discard/'" \
  "next_turn_a_card_of_four_or_less_to_the_hand"
expect raider_attacks_four_cards "test result: FAILED" \
  "edit src/cards/nocturne/raider.rs 's/< 5 \{/< 4 {/'" \
  "with_no_such_card_the_hand_is_shown_and_four_cards_are_safe"
expect skulk_gained_alone "test result: FAILED" \
  "edit src/cards/nocturne/skulk.rs 's/h\.plan\(\)\.gain\(f\.player, gold, GainTo::Discard\);/let _ = (f, gold);/'" \
  "a_gained_skulk_brings_a_gold"
expect cursed_village_draws_to_five "test result: FAILED" \
  "edit src/cards/nocturne/cursed_village.rs 's/6u16/5u16/'" \
  "two_actions_and_up_to_six_cards"
expect idol_takes_even_for_odd "test result: FAILED" \
  "edit src/cards/nocturne/idol.rs 's/% 2 == 1/% 2 == 0/'" \
  "a_boon_and_then_a_curse"
expect shepherd_draws_one_a_card "test result: FAILED" \
  "edit src/cards/nocturne/shepherd.rs 's/saturating_mul\(2\)/saturating_mul(1)/'" \
  "two_cards_for_each_victory_card_shown_and_discarded"
expect pasture_counts_provinces "test result: FAILED" \
  "edit src/cards/nocturne/pasture.rs 's/id::ESTATE/id::PROVINCE/'" \
  "a_coin_and_a_point_for_each_estate"
expect pixie_receives_once "test result: FAILED" \
  "edit src/cards/nocturne/pixie.rs 's/(            p\.receive_turned\(self\.owner, self\.boon\);\n)\1/\$1/'" \
  "trashed_it_receives_the_boon_twice"
expect goat_gives_two_coins "test result: FAILED" \
  "edit src/cards/nocturne/goat.rs 's/add_coins\(1\)/add_coins(2)/'" \
  "a_coin_and_an_optional_trash"
expect fool_takes_the_state_it_holds "test result: FAILED" \
  "edit src/cards/nocturne/fool.rs 's/if s\.holds_state\(owner, StateCard::LostInTheWoods\) \{/if false {/'" \
  "a_holder_gets_nothing"
expect lucky_coin_gains_no_silver "test result: FAILED" \
  "edit src/cards/nocturne/lucky_coin.rs 's/p\.gain\(me\.owner\(\), silver, GainTo::Discard\);/let _ = (me, silver);/'" \
  "a_coin_and_a_silver"
expect lost_in_the_woods_gives_no_boon "test result: FAILED" \
  "edit src/cards/nocturne/lost_in_the_woods.rs 's/p\.receive_boon\(self\.owner\);\n//'" \
  "a_card_for_a_boon_once_at_the_start_of_the_turn"
# What comes beside a counted card (selfcheck/beside.rs), each part of it left out: a gained Skulk's
# Gold, Conclave's Action, a River's Gift no Druid gave, a Boon at the start of a turn, the cause of
# a gain or a trash another card asked for, a card its trash sets off, a Market Square's answer to
# it, a second Port asking for a third; each record that asks for the cause and does not; the same
# scenes with a wrong count planted in the engine; War's count over a
# Swindler's trash, a Shepherd's over a First Mate, a Tragic Hero's hand after a Market Square, an
# Event's gains over the next turn; a card known on a deck under the one put back in sight, and
# Famine without its shuffle under that card.
expect beside_without_skulk_s_gold "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/id::SKULK => opens\(.*?\),\n/id::SKULK => {}\n/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_conclave_s_action "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/waited - self\.conclaves\.len\(\) \+ leads/0 * waited + leads/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_great_leader_s_action "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/(waited - self\.conclaves\.len\(\)) \+ leads/\${1} + 0 * leads/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_the_river_s_gift "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/\[player\.index\(\)\] \+= 1;/[player.index()] += 0;/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_the_moves_at_a_turn_s_start "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(hand \+ f\.hand, left \+ f\.left\)/{ let _ = f; (hand, left) }/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_takes_the_gain_of_another_card "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/pick\.is_none_or\(\|by\| by == o\.by\)/true/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_a_trashed_card_s_moves "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/\|t\| trashes \&\& t\.0 == c/|t| trashes \&\& t.0 == c \&\& false/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_the_market_square "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/=> Some\(\(id::MARKET_SQUARE, MARKET_SQUARE\.to_vec\(\)\)\)/=> None/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect beside_without_the_tunnel "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/=> Some\(\(id::TUNNEL, TUNNEL\.to_vec\(\)\)\)/=> None/'" \
  "what_a_window_between_two_gains_brings_is_not_the_effect_s"
expect beside_deaf_to_the_answers_of_the_run_loop "test result: FAILED" \
  "edit src/selfcheck.rs 's/autos\.iter\(\)\.for_each\(\|a\| self\.beside.*?\n//'" \
  "a_squire_s_attack_comes_with_a_watchtower_s_answer"
expect beside_asks_for_a_third_port "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/id::PORT \| id::EXPERIMENT if by != Some\(c\) /id::PORT | id::EXPERIMENT if true /'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect a_trashed_castle_s_silver_counted_twice "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/gives\.silvers \+ others\)/gives.silvers + 0 * others)/'" \
  "the_silver_of_a_castle_trashed_comes_after_sewers"
expect beside_without_the_watchtower "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/=> about\(id::WATCHTOWER, Verb::Trash\)/=> None/'" \
  "the_golds_of_two_maps_are_counted_over_the_steps_of_their_windows"
expect start_window_forgets_the_silver_of_a_castle "test result: FAILED" \
  "edit src/selfcheck.rs 's/id::CRUMBLING_CASTLE => Some\(Act::ToDiscard\(in_pile\(id::SILVER\)\.min\(1\)\)\),/id::CRUMBLING_CASTLE => Some(Act::ToDiscard(0)),/'" \
  "a_castle_trashed_as_a_turn_starts_leaves_a_silver_to_draw"
expect rope_draws_none_as_a_turn_starts "test result: FAILED" \
  "edit src/cards/plunder/rope.rs 's/p\.draw\(f\.player, 1\);/let _ = f;/'" \
  "a_castle_trashed_as_a_turn_starts_leaves_a_silver_to_draw"
expect farmland_record_waits_for_the_next_turn "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/if !ended && !s/if !s/'" \
  "a_farmland_is_judged_before_the_clean_up_fills_an_empty_pile"
expect followed_record_reads_the_log_at_its_question_only "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/\[id::AMASS, id::GATHER\]\.iter\(\)\.any\(\|&e\| super::has_landscape\(s, e\)\)/s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Card(id::AMASS | id::GATHER)))/'" \
  "the_experiment_after_the_one_of_an_amass_is_read"
expect an_answer_of_the_next_turn_names_a_gain "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/ \&\& p\.turn <= turn/ \&\& p.turn < turn + 9/'" \
  "a_card_the_next_turn_returns_names_no_gain_of_this_one"
expect a_haggler_s_curse_taken_for_the_hex_s "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/ \&\& \[\[id::COPPER\], \[id::ESTATE\]\]\.iter\(\)\.any\(\|c\| cards == c\)//'" \
  "a_curse_haggler_gives_is_not_the_hex_s"
expect a_castle_s_silver_taken_for_the_hex_s "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/\(Verb::Gain, _\) => false/(Verb::Gain, _) => by == id::LOCUSTS/; s/id::CRUMBLING_CASTLE => opens/id::CRUMBLING_CASTLE if false => opens/; s/\(id::CRUMBLING_CASTLE, gain\(id::SILVER\)\)/(id::CRUMBLING_CASTLE, moves(Verb::Gain, 0, 0, 1))/'" \
  "the_silver_of_a_castle_sewers_trash_is_not_the_hex_s"
expect beside_without_a_haunted_castle_s_gold "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/id::HAUNTED_CASTLE if /id::HAUNTED_CASTLE if false \&\& /'" \
  "the_gold_of_a_haunted_castle_of_locusts_is_not_the_purchase_s"
expect a_trashed_castle_s_silver_taken_for_a_scrap_s "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/gives\.silvers \+ others\)/gives.silvers + 0 * others)/'" \
  "the_silver_of_a_castle_trashed_under_a_scrap_or_a_groom_is_not_theirs"
expect way_record_without_the_hand_of_a_trashed_card "test result: FAILED" \
  "edit src/selfcheck.rs 's/let hand = hand \+ beside\.by_trashed/let hand = hand + 0 * beside.by_trashed/'" \
  "what_a_watchtower_s_trash_brings_is_not_the_way_s"
expect way_record_without_the_gains_of_a_trashed_card "test result: FAILED" \
  "edit src/selfcheck.rs 's/\.chain\(of_trash\)/.chain(of_trash.take(0))/'" \
  "what_a_watchtower_s_trash_brings_is_not_the_way_s"
expect way_record_leaves_out_a_den_of_sin "test result: FAILED" \
  "edit src/selfcheck.rs 's/else \{ GAINED_TO_HAND\.contains\(&card\) \}/else { false }/'" \
  "a_card_a_copy_brings_comes_to_the_hand_of_the_way"
expect old_witch_record_asks_for_a_curse_sewers_took "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/f\.holds = their_curses > 0;\n(\s*\}\n\s*let Some\(f\))/let _ = f;\n\$1/'" \
  "an_old_witch_asks_once_the_gain_s_windows_have_closed"
expect start_record_without_a_watchtower_s_coins "test result: FAILED" \
  "edit src/selfcheck.rs 's/if coins \|\| c == Choice/if coins \&\& false || c == Choice/'" \
  "a_card_trashed_as_a_turn_starts_brings_what_its_trash_does"
expect start_record_without_the_card_of_a_trashed_rats "test result: FAILED" \
  "edit src/selfcheck.rs 's/if sent\.is_some_and\(\|c\| draws_when_trashed\(c\) > 0\) =>/if false =>/'" \
  "a_card_trashed_as_a_turn_starts_brings_what_its_trash_does"
expect start_record_counts_the_possessor_s_hand "test result: FAILED" \
  "edit src/selfcheck.rs 's/_ if possessor \&\& /_ if false \&\& possessor \&\& /; s/ if d\.subject == whose => Act::Trash/ if d.subject == whose || true => Act::Trash/'" \
  "what_the_possessor_gains_as_the_turn_starts_leaves_its_player_s_hand"
expect map_record_counts_what_a_window_moves "test result: FAILED" \
  "edit src/selfcheck/mats.rs 's/if cause\.is_some\(\) \{/if false \{/'" \
  "the_golds_of_two_maps_are_counted_over_the_steps_of_their_windows"
expect a_later_answer_names_a_gain_no_question_does "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/ \&\& !self\.open\.last\(\)\.is_some_and\(at_once\);/; let _ = at_once;/'" \
  "a_card_discarded_names_no_gain_after_it"
expect a_hex_s_answer_names_the_gain_before_it "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/ \&\& received\(p\.by\);/; let _ = received;/'" \
  "a_hex_still_followed_is_not_shuffled_back"
expect beside_asks_for_a_port_that_came_back "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/m\.required \&= m\.card\.is_none_or\(in_pile\);/let _ = (\&mut m, in_pile);/'" \
  "a_card_back_in_its_pile_as_the_turn_ends_was_not_there_to_gain"
expect a_port_another_card_gained_taken_for_the_second "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/c == id::PORT \&\& by == Some\(id::PORT\)/c == id::PORT \&\& (by == Some(id::PORT) || by.is_some())/'" \
  "a_port_gained_before_another_brought_its_second_is_a_first"
expect discard_record_without_a_coffers_spent "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/\*has = super::after_token\(s, c, \*has\);/let _ = (s, c, has);/'" \
  "a_coffers_spent_in_the_window_of_a_discard_is_no_coin_of_the_vault"
expect trashed_rats_under_a_way_draw_two "test result: FAILED" \
  "edit src/cards/dark_ages/rats.rs 's/h\.plan\(\)\.draw\(f\.player, 1\);/h.plan().draw(f.player, 2);/'" \
  "what_a_watchtower_s_trash_brings_is_not_the_way_s"
expect an_old_witch_asks_nothing "test result: FAILED" \
  "edit src/cards/renaissance/old_witch.rs 's/p\.ask\(TrashCurse \{ victim \}\);/if false { p.ask(TrashCurse { victim }); }/'" \
  "an_old_witch_asks_once_the_gain_s_windows_have_closed"
expect two_maps_bring_three_golds "test result: FAILED" \
  "edit src/cards/seaside/treasure_map.rs 's/for _ in 0\.\.4/for _ in 0..3/'" \
  "the_golds_of_two_maps_are_counted_over_the_steps_of_their_windows"
expect two_maps_bring_five_golds "test result: FAILED" \
  "edit src/cards/seaside/treasure_map.rs 's/for _ in 0\.\.4/for _ in 0..5/'" \
  "the_golds_of_two_maps_are_counted_over_the_steps_of_their_windows"
expect the_hexes_shuffled_hold_one_still_followed "test result: FAILED" \
  "edit src/selfcheck.rs 's/ \& !gainer\.map_or\(0, \|g\| g\.1\);/;/'" \
  "a_hex_still_followed_is_not_shuffled_back"
expect a_possessed_player_s_trashed_cards_stay_aside "test result: FAILED" \
  "edit src/turn.rs 's/apply\(s, p, Move::Discard\(k, set_aside\), chance\);/let _ = (\&chance, set_aside, k);/'" \
  "the_tunnels_returned_after_a_possessed_turn_are_not_discarded"
expect a_possessed_player_s_trashed_cards_go_to_the_deck "test result: FAILED" \
  "edit src/turn.rs 's/(apply\(s, p, Move::Discard\(k, set_aside\), chance\);)/\$1 apply(s, p, Move::DiscardToDeck(k), chance);/'" \
  "the_tunnels_returned_after_a_possessed_turn_are_not_discarded"
expect nomads_trashed_as_a_turn_starts_gives_three "test result: FAILED" \
  "edit src/cards/hinterlands/nomads.rs 's/h\.plan\(\)\.add_coins\(2\);/h.plan().add_coins(3);/'" \
  "a_card_trashed_as_a_turn_starts_brings_what_its_trash_does"
expect a_castle_s_trash_brings_two_silvers "test result: FAILED" \
  "edit src/cards/empires/crumbling_castle.rs 's/(p\.gain\(f\.player, silver, GainTo::Discard\);)/\$1 \$1/'" \
  "the_silver_of_a_castle_trashed_under_a_scrap_or_a_groom_is_not_theirs"
expect a_square_that_left_the_hand_still_due "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/next\.filter\(\|n\| !left\(n\)\)/next/'" \
  "a_market_square_sewers_trashed_is_not_offered_again"
expect a_horse_of_the_step_s_picks_counted_as_given "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/\.saturating_sub\(picked\);/;/'" \
  "a_horse_of_a_scrap_s_picks_is_not_that_of_the_six_still_to_come"
expect returned_trash_counted_as_discarded "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/discarded\.min\(back\)/0/'" \
  "the_tunnels_returned_after_a_possessed_turn_are_not_discarded"
expect war_counted_over_a_swindler "test result: FAILED" \
  "edit src/selfcheck.rs 's/let n = trashed\[p\.index\(\)\];/let _ = trashed;\n        let n = log.iter().filter(|e| matches!(e, Entry::Moved { player, verb: Verb::Trash | Verb::TrashFromDeck, .. } if *player == p)).count() as u64;/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect shepherd_counted_over_a_first_mate "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/\|\| six\);/|| six \&\& false);/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect tragic_hero_counted_without_the_reaction "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/ \+ self\.reacted < 8/ < 8/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect a_draw_the_card_token_took_leaves_the_token "test result: FAILED" \
  "edit src/selfcheck.rs 's/if f\.left < 0 \|\| f\.token \{/if f.left < 0 {/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect a_cursed_village_read_in_the_next_turn "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/\(self\.village, self\.hero\) = \(None, None\);\n        \}\n        let asks/}\n        let asks/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect an_idol_played_again_counted_as_another "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/self\.idols \+= u32::from\(\*how == Play::Entered\);/self.idols += 1;/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect a_first_mate_s_second_time_not_to_come "test result: FAILED" \
  "edit src/selfcheck.rs 's/if mate\(me\) => \*follow,/if mate(me) => 0 * *follow,/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect the_window_at_a_turn_s_end_taken_for_the_turn "test result: FAILED" \
  "edit src/selfcheck.rs 's/ && !s\.stack\.as_slice\(\)\.iter\(\)\.any\(at_end\)$/ \&\& { let _ = at_end; true }/m'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect a_hex_after_demand_s_gain_not_seen "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/\|\| hexed\n/|| (hexed \&\& false)\n/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"

# A Hunting Lodge followed twice: its second Actions not counted, or not to come.
expect a_menagerie_from_the_discard_pile_counted_as_a_draw "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/id::COURIER, id::MARCH, id::GAMBLE\]/id::COURIER]/'" \
  "a_menagerie_played_from_the_discard_pile_is_no_card_to_draw"
expect the_lodge_record_counts_one_time "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/actions \+= 2 \* passes/actions += 2/'" \
  "a_hunting_lodge_s_second_time_is_counted"
expect the_lodge_record_forgets_the_second_time "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/actions \+= 2 \* follow/actions += 0 * follow/'" \
  "a_hunting_lodge_s_second_time_is_counted"
expect a_tragic_hero_counted_with_a_later_draw "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/let held = before.size\(Loc::Hand\(p\)\) - 1;/let held = before.size(Loc::Hand(p)) + 2;/'" \
  "a_draw_after_a_tragic_hero_is_not_the_hero_s"

expect a_cursed_village_that_stopped_at_five_passed "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/if drew != want \{/if drew > want \{/'" \
  "a_cursed_village_is_judged_by_its_own_draws"

expect the_next_hand_counted_as_shepherd_s_draws "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/\| Entry::Moved \{ verb: Verb::Cleanup, \.\. \}\)/)/'" \
  "shepherd_s_draws_end_where_the_clean_up_begins"

expect shepherd_s_draws_read_before_the_windows_of_its_discards "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/if whens\.into_iter\(\)/if false \&\& whens.into_iter()/'" \
  "shepherd_s_draws_come_after_the_windows_of_its_discards"
expect shepherd_draws_no_card_that_a_window_brought "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/there \+ moved\(Verb::Gain\)/there/'" \
  "shepherd_s_draws_come_after_the_windows_of_its_discards"

expect a_card_shepherd_drew_too_many_passed "test result: FAILED" \
  "edit src/selfcheck/nocturne.rs 's/let right = drawn == want \|\| drawn > want \&\& /let right = drawn >= want \|\| /'" \
  "only_a_shop_or_a_first_mate_adds_to_shepherd_s_draws"

expect two_placed_cards_in_reverse_passed "test result: FAILED" \
  "edit src/selfcheck.rs 's/placed\.iter\(\)\.rev\(\)\.nth\(usize::from\(i\)\) != Some\(&c\),/!placed.contains(&c) \|\| usize::from(i) >= placed.len(),/'" \
  "a_card_put_on_the_deck_after_a_hex_hides_no_other"

expect a_card_gained_to_the_hand_taken_for_the_deck_s "test result: FAILED" \
  "edit src/selfcheck.rs 's/\.filter\(\|&c\| !to_hand\(c\)\)/.filter(\|\&c\| !to_hand(c) \|\| true)/'" \
  "a_card_put_on_the_deck_after_a_hex_hides_no_other"

expect a_trigger_at_a_trash_beside_does_not_read "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/\(id::SQUIRE, moves/(id::COPPER, moves/'" \
  "every_trigger_at_a_trash_is_read_or_known"

expect lost_in_the_woods_offered_twice "test result: FAILED" \
  "edit src/turn.rs 's/again\.used_landscapes \|= STAYING_STATE/again.used_landscapes |= 0/'" \
  "lost_in_the_woods"

expect a_pixie_s_boon_not_kept "test result: FAILED" \
  "edit src/cards/nocturne/pixie.rs 's/self\.boon, gone\)/self.boon, false)/'" \
  "cards::nocturne::pixie"

expect a_conclave_s_action_taken_for_the_picked_card_s "test result: FAILED" \
  "edit src/selfcheck.rs 's/raised\.turn\.actions \+= self\.beside\.landed;/raised.turn.actions += 0;/'" \
  "a_conclave_s_action_is_in_no_count_of_the_card_it_picks"

expect a_known_card_under_the_one_put_back_passed "test result: FAILED" \
  "edit src/selfcheck.rs 's/placed\.iter\(\)\.rev\(\)\.nth\(usize::from\(i\)\) != Some\(&c\),/placed.iter().rev().nth(usize::from(i)).is_some_and(\|\&x\| x != c),/'" \
  "a_card_put_on_the_deck_after_a_hex_hides_no_other"
expect another_card_in_the_place_of_the_one_put_back_passed "test result: FAILED" \
  "edit src/selfcheck.rs 's/placed\.iter\(\)\.rev\(\)\.nth\(usize::from\(i\)\) != Some\(&c\),/usize::from(i) >= placed.len(),/'" \
  "a_card_put_on_the_deck_after_a_hex_hides_no_other"
expect famine_without_the_shuffle_under_a_card_put_back "test result: FAILED" \
  "edit src/zones.rs 's/(let mut pool = o\.deck\.contents\(\);\n        pool\.add_all\(&o\.aside\);\n)/if true { for (k, n) in o.aside.iter() { for _ in 0..n { o.deck.push(Cell::known(k, Seen::BOTH)); } } o.aside = Counts::default(); return did(n as u16, None); }\n        \$1/'" \
  "a_card_put_on_the_deck_after_a_hex_hides_no_other"

# Landmarks that only score (m2-landmarks): no Landmark scored; each one's count wrong; Obelisk's
# pile drawn from the wrong piles, or a game with it encoded; the self-check's own count wrong.
expect landmarks_left_out_of_the_score "test result: FAILED" \
  "edit src/turn.rs 's/for \&l in s\.landscapes\.ids\.as_slice\(\) \{/for \&l in \&s.landscapes.ids.as_slice()[..0] {/'" \
  "cards::empires::wall::"
expect bandit_fort_spares_the_gold "test result: FAILED" \
  "edit src/cards/empires/bandit_fort.rs 's/ \+ s\.owned_named\(p, id::GOLD\)//'" \
  "cards::empires::bandit_fort::"
expect fountain_from_nine_coppers "test result: FAILED" \
  "edit src/cards/empires/fountain.rs 's/10\.\. => 15/9.. => 15/'" \
  "cards::empires::fountain::"
expect keep_wants_more_than_a_tie "test result: FAILED" \
  "edit src/cards/empires/keep.rs 's/>= s\.owned_of/> s.owned_of/'" \
  "cards::empires::keep::"
expect museum_counts_cards_not_names "test result: FAILED" \
  "edit src/cards/empires/museum.rs 's/s\.owned_names\(p\)/s.owned(p)/'" \
  "cards::empires::museum::"
expect obelisk_chooses_a_pile_that_is_no_action "test result: FAILED" \
  "edit src/setup.rs 's/\&\(usize, \&CardId\)\| pile_types\(c\)/\&(usize, \&CardId)| !pile_types(c)/'" \
  "cards::empires::obelisk::"
expect obelisk_one_point_a_card "test result: FAILED" \
  "edit src/cards/empires/obelisk.rs 's/2 \* s\.owned_of/s.owned_of/'" \
  "cards::empires::obelisk::"
expect obelisk_draw_left_out_of_the_logs "test result: FAILED" \
  "edit src/view.rs 's/(self\.acts\.push\(Act::Fate \{ deck, index \}\);)/if deck != FateDeck::ObeliskPiles { \$1 }/'" \
  "obelisks_draw_is_in_both_players_logs"
expect obelisk_game_encoded "test result: FAILED" \
  "edit src/encode.rs 's/if in_game\(\&id::OBELISK\)/if false/'" \
  "the_encoding_refuses_obelisk_for_its_pile"
expect orchard_from_two_copies "test result: FAILED" \
  "edit src/cards/empires/orchard.rs 's/n >= 3/n >= 2/'" \
  "cards::empires::orchard::"
expect palace_counts_by_the_most "test result: FAILED" \
  "edit src/cards/empires/palace.rs 's/\.min\(\)/.max()/'" \
  "cards::empires::palace::"
expect tower_counts_victory_piles "test result: FAILED" \
  "edit src/cards/empires/tower.rs 's/!types\.has\(Types::VICTORY\) \&\& //'" \
  "cards::empires::tower::"
expect tower_counts_piles_with_cards_left "test result: FAILED" \
  "edit src/cards/empires/tower.rs 's/ \&\& s\.from_empty_pile\(k\)//'" \
  "cards::empires::tower::"
expect tower_counts_piles_beside_the_supply "test result: FAILED" \
  "edit src/zones.rs 's/(let mut piles = self\.supply\.piles\.as_slice\(\)\.iter\(\))\.filter\(\|p\| p\.in_supply\);/\$1;/'" \
  "cards::empires::tower::"
expect triumphal_arch_scores_the_first "test result: FAILED" \
  "edit src/cards/empires/triumphal_arch.rs 's/i16::from\(second\)/i16::from(most)/'" \
  "cards::empires::triumphal_arch::"
expect wall_from_the_fifteenth_card "test result: FAILED" \
  "edit src/cards/empires/wall.rs 's/saturating_sub\(15\)/saturating_sub(14)/'" \
  "cards::empires::wall::"
expect wolf_den_counts_pairs "test result: FAILED" \
  "edit src/cards/empires/wolf_den.rs 's/n == 1/n <= 2/'" \
  "cards::empires::wolf_den::"
expect group_record_gives_back_when_the_next_turn_starts "test result: FAILED" \
  "edit src/selfcheck/groups.rs 's/^            self\.give_back\(\);\n//m'" \
  "selfcheck::groups::"
expect landmark_record_wall_from_the_fifteenth "test result: FAILED" \
  "edit src/selfcheck/landmarks.rs 's/- 15\)\.max\(0\)/- 14).max(0)/'" \
  "selfcheck_runs_clean_with_the_scoring_landmarks"

# Sea Trade's bound without the Will-o'-Wisps; the record of Hideout, Scholar and Old Witch against a
# Scholar that draws six, an Old Witch with no Curse, a Hideout that curses for a Treasure.
expect sea_trade_bound_without_wisps "test result: FAILED" \
  "edit src/setup.rs 's/\.chain\(beside\)/.chain(beside.take(0))/'" \
  "the_stack_bound_holds_the_will_o_wisps"
expect followed_record_fails_a_short_scholar "test result: FAILED" \
  "edit src/cards/renaissance/scholar.rs 's/p\.draw\(me\.owner\(\), 7\)/p.draw(me.owner(), 6)/'" \
  "hideout_scholar_and_old_witch_are_followed"
expect followed_record_fails_an_old_witch_without_a_curse "test result: FAILED" \
  "edit src/cards/renaissance/old_witch.rs 's/p\.gain\(victim, curse, GainTo::Discard\);/let _ = curse;/'" \
  "hideout_scholar_and_old_witch_are_followed"
expect followed_record_fails_a_curse_for_a_treasure "test result: FAILED" \
  "edit src/cards/renaissance/hideout.rs 's/has\(Types::VICTORY\)/has(Types::TREASURE)/'" \
  "hideout_scholar_and_old_witch_are_followed"
expect owned_record_fails_a_project_that_does_not_act "test result: FAILED" \
  "edit src/turn.rs 's/live == Live::Table \|\| live == Live::Owned && s\.owns\(self\.player, l\)/live == Live::Table/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_project_for_both_players "test result: FAILED" \
  "edit src/turn.rs 's/live == Live::Owned && s\.owns\(self\.player, l\)/live == Live::Owned/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_project_that_acts_twice "test result: FAILED" \
  "edit src/cards/renaissance/fair.rs 's/add_buys\(1\)/add_buys(2)/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_project_bought_twice "test result: FAILED" \
  "edit src/state.rs 's/self\.projects >> l & 1 == 0 && //'" \
  "selfcheck_runs_clean_with_the_owned_landscapes a_player_buys_each_project_once_and_two_in_all"
expect owned_record_fails_a_flag_that_draws_nothing "test result: FAILED" \
  "edit src/turn.rs 's/\.saturating_add\(u8::from\(s\.holder\(Artifact::Flag\) == Some\(p\)\)\)//'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_flag_that_draws_two "test result: FAILED" \
  "edit src/turn.rs 's/u8::from\(s\.holder\(Artifact::Flag\) == Some\(p\)\)/2 * u8::from(s.holder(Artifact::Flag) == Some(p))/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_flag_left_with_its_first_holder "test result: FAILED" \
  "edit src/turn.rs 's/if holder\.replace\(player\) != Some\(player\)/if holder.is_none() \&\& holder.replace(player) != Some(player)/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_sewers_that_trashes_nothing "test result: FAILED" \
  "edit src/cards/renaissance/sewers.rs 's/h\.plan\(\)\.trash_unheard\(self\.owner, card, Loc::Hand\(self\.owner\), sewers\);/let _ = (card, sewers);/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect owned_record_fails_a_sewers_that_hears_itself "test result: FAILED" \
  "edit src/cards/renaissance/sewers.rs 's/Loc::Hand\(self\.owner\), sewers\)/Loc::Hand(self.owner), sewers.filter(|_| false))/'" \
  "selfcheck_runs_clean_with_the_owned_landscapes"
expect trash_gainer_said_to_gain_nothing "test result: FAILED" \
  "edit src/setup.rs 's/\(id::CATACOMBS, Some\(\|_\| true\)\)/(id::CATACOMBS, None)/'" \
  "every_card_that_hears_a_trash_says_what_it_gains"
# The record of the piles of several kinds: each of its effects not happening, and happening twice.
expect column_card_back_not_on_the_pile "test result: FAILED" \
  "edit src/zones.rs 's/column\.cards\.push\(k\);\n(\s*\}\n\s*self\.counts\.add)/\1/'" \
  "selfcheck_runs_clean_with_the_columns"
expect column_card_back_on_the_pile_twice "test result: FAILED" \
  "edit src/zones.rs 's/(column\.cards\.push\(k\);)\n(\s*\}\n\s*self\.counts\.add)/\1 \1\n\2/'" \
  "selfcheck_runs_clean_with_the_columns"
expect column_card_gained_stays_on_the_pile "test result: FAILED" \
  "edit src/zones.rs 's/column\.cards\.pop_filled\(Slot::FIRST\);\n/\n/'" \
  "selfcheck_runs_clean_with_the_columns"
expect column_card_gained_leaves_the_pile_twice "test result: FAILED" \
  "edit src/zones.rs 's/(column\.cards\.pop_filled\(Slot::FIRST\);)\n/\1 \1\n/'" \
  "selfcheck_runs_clean_with_the_columns"
expect crumbling_castle_token_not_given "test result: FAILED" \
  "edit src/cards/empires/crumbling_castle.rs 's/p\.add_vp\(f\.player, 1\);/p.add_vp(f.player, 0);/'" \
  "selfcheck_runs_clean_with_the_columns"
expect crumbling_castle_token_given_twice "test result: FAILED" \
  "edit src/cards/empires/crumbling_castle.rs 's/p\.add_vp\(f\.player, 1\);/p.add_vp(f.player, 2);/'" \
  "selfcheck_runs_clean_with_the_columns"
expect opulent_castle_shows_one_of_the_discarded "test result: FAILED" \
  "edit src/cards/empires/opulent_castle.rs 's/discard_selected_shown\(sel\)/discard_selected(sel)/'" \
  "cards::empires::opulent_castle::"
# The shuffled piles: the next card not turned up, one turned up and still counted as hidden, one
# turned up out of the cards already seen. The attack of the Knights and the Ruins Cultist gives.
expect shuffled_pile_turns_nothing_up "test result: FAILED" \
  "edit src/zones.rs 's/if column\.cards\.len\(\) == 0 \&\& column\.hidden > 0 \{/if column.cards.len() == 99 {/'" \
  "cards::dark_ages::abandoned_mine::"
expect shuffled_pile_keeps_the_hidden_count "test result: FAILED" \
  "edit src/zones.rs 's/column\.hidden -= 1;/column.hidden -= 0;/'" \
  "cards::dark_ages::abandoned_mine::"
expect the_next_card_of_a_pile_is_known_too_early "test result: FAILED" \
  "edit src/zones.rs 's/if column\.cards\.len\(\) == 0 \&\& column\.hidden > 0 \{/if column.cards.len() < 2 \&\& column.hidden > 0 {/; s/(column\.cards\.push\(k\);)(\s+column\.hidden -= 1;)/\$1 column.cards.as_mut_slice().rotate_right(1);\$2/'" \
  "what_lies_under_the_top_of_a_shuffled_pile_tells_no_worlds_apart"
expect obscheck_takes_a_pile_together_that_does_not_hold_the_cards "test result: FAILED" \
  "edit src/obscheck.rs 's/lie \&\& cards\.iter\(\)\.all\(\|\(k, n\)\| marks\.get\(k\) >= n\)/lie \&\& marks.total() > 0/'" \
  "a_top_and_a_card_shown_that_change_places_are_one_pile"
expect cultist_gives_no_ruins "test result: FAILED" \
  "edit src/cards/dark_ages/cultist.rs 's/h\.plan\(\)\.gain\(victim, ruins, GainTo::Discard\);/let _ = (victim, ruins);/'" \
  "cards::dark_ages::cultist::"
expect cultist_draws_two_when_trashed "test result: FAILED" \
  "edit src/cards/dark_ages/cultist.rs 's/draw\(f\.player, 3\)/draw(f.player, 2)/'" \
  "cards::dark_ages::cultist::"
expect survivors_swap_does_nothing "test result: FAILED" \
  "edit src/cards/dark_ages/survivors.rs 's/u8::from\(a == Both::BackSwapped\)/u8::from(false)/'" \
  "cards::dark_ages::survivors::"
expect survivors_put_nothing_back_as_they_lie "test result: FAILED" \
  "edit src/cards/dark_ages/survivors.rs 's/on_top\.filter\(\|_\| there == 2\)/on_top.filter(|_| there == 2 \&\& a == Both::BackSwapped)/'" \
  "pile_scenes::survivors_hide_the_order_of_cards_already_known"
expect the_card_turned_up_is_logged_to_one_player "test result: FAILED" \
  "edit src/view.rs 's/(&Act::TurnedUp \{ card \}) => (Entry::TurnedUp \{ card \}),/\$1 if viewer == Player::P0 => \$2,\n        Act::TurnedUp { .. } => return None,/'" \
  "pile_scenes::the_log_tells_both_players_the_card_turned_up"
expect knight_stays_after_a_knight "test result: FAILED" \
  "edit src/card.rs 's/p\.trash_this\(self\.attacker\);/let _ = self.attacker;/'" \
  "cards::dark_ages::dame_anna::"
expect rice_broker_record_forgets_the_cards_of_a_cultist "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/draws \+= super::draws_when_trashed\(trashed\) as u16;/let _ = trashed;/'" \
  "a_cultist_trashed_by_rice_broker"
expect cultist_s_ruins_missing_and_not_said "test result: FAILED" \
  "edit src/selfcheck/knights.rs 's/\(got < due \|\| got > due/(got > due/'" \
  "selfcheck::knights::"
expect sir_vander_s_gold_missing_and_not_said "test result: FAILED" \
  "edit src/selfcheck/knights.rs 's/if golds > 0 &&/if golds > 1 \&\&/'" \
  "selfcheck::knights::"
expect knight_takes_a_card_of_two_coins "test result: FAILED" \
  "edit src/card.rs 's/Cost::coins\(3\)\.le\(cost\)/Cost::coins(2).le(cost)/'" \
  "cards::dark_ages::dame_anna::"
expect knight_leaves_the_rest_aside "test result: FAILED" \
  "edit src/card.rs 's/p\.ask\(TrashOne \{ victim, attacker \}\);\n\s*p\.discard_aside\(victim\);/p.ask(TrashOne { victim, attacker });/'" \
  "cards::dark_ages::dame_anna::"
# The order in which the cards of a Reckless pile of two kinds go back: by the records' indices, lost
# in the observation, lost where a record settles. Then a card that costs 4, a Silver, one kind.
expect columns_go_back_by_the_records_and_not_the_plays "test result: FAILED" \
  "edit src/zones.rs 's/self\.play\.order\.push\(ix as u8\);/\$& self.play.order.as_mut_slice().sort_unstable();/'" \
  "the_columns_record_follows_the_order_of_play"
expect order_of_play_lost_in_the_observation "test result: FAILED" \
  "edit src/zones.rs 's/map_or\(0, \|i\| i as u64 \+ 1\)/map_or(0, |_| 1)/; s/(leaves the order with its record\"\) as u8;\n\s*\})/\$1 self.play.order.as_mut_slice().sort_unstable();/'" \
  "obscheck_runs_clean_with_reckless_on_the_columns"
expect placed_card_settles "test result: FAILED" \
  "edit src/zones.rs 's/\.union\(placed\)/.union({ let _: HostSet = placed; HostSet::EMPTY })/'" \
  "selfcheck_runs_clean_with_reckless_on_the_columns"
expect patrician_takes_a_card_of_four "test result: FAILED" \
  "edit src/cards/empires/patrician.rs 's/coins >= 5/coins >= 4/'" \
  "cards::empires::patrician::"
expect settlers_takes_a_silver "test result: FAILED" \
  "edit src/cards/empires/settlers.rs 's/s\.id\(card\) == id::COPPER/[id::COPPER, id::SILVER].contains(\&s.id(card))/'" \
  "without_a_copper_nothing_is_asked"
expect obelisk_counts_one_kind_of_a_split_pile "test result: FAILED" \
  "edit src/state.rs 's/self\.zones\.kinds_of_pile\(pile\)\.map/self.zones.kinds_of_pile(pile).filter(|\&k| k == pile).map/'" \
  "both_kinds_of_a_split_pile_count"
# Lost in the Woods and an Artifact each have a bit of their own in a window's used sources.
expect lost_in_the_woods_marked_as_the_artifact "test result: FAILED" \
  "edit src/turn.rs 's/const STAYING_STATE: u8 = 1 << 6;/const STAYING_STATE: u8 = 1 << 7;/'" \
  "the_key_and_lost_in_the_woods_both_act_at_one_start_of_turn"
expect root_cellar_takes_no_debt "test result: FAILED" \
  "edit src/cards/rising_sun/root_cellar.rs 's/p\.take_debt\(3\);//'" \
  "cards::rising_sun::root_cellar::"
expect imperial_envoy_takes_one_debt "test result: FAILED" \
  "edit src/cards/rising_sun/imperial_envoy.rs 's/p\.take_debt\(2\);/p.take_debt(1);/'" \
  "cards::rising_sun::imperial_envoy::"
expect forum_buy_out_of_turn "test result: FAILED" \
  "edit src/cards/empires/forum.rs 's/if f\.player == h\.state\(\)\.turn_player\(\) \{/if true {/'" \
  "cards::empires::forum::"
expect forum_discards_one "test result: FAILED" \
  "edit src/cards/empires/forum.rs 's/\.min\(2\) as u8/.min(1) as u8/'" \
  "cards::empires::forum::"
expect craftsman_gains_at_six "test result: FAILED" \
  "edit src/cards/rising_sun/craftsman.rs 's/Cost::coins\(5\)/Cost::coins(6)/'" \
  "cards::rising_sun::craftsman::"
expect gold_mine_debt_needs_a_gold "test result: FAILED" \
  "edit src/cards/rising_sun/gold_mine.rs 's/if a == Vein::Take \{/if a == Vein::Take && h.state().slot_of(id::GOLD).is_some_and(|g| h.state().count(Loc::Supply, g) > 0) {/'" \
  "cards::rising_sun::gold_mine::"
expect engineer_second_without_a_trash "test result: FAILED" \
  "edit src/cards/empires/engineer.rs 's/if did\.moved > 0 \{/if true {/; s/a == Fate::Keep \|\| s\.still_in_play\(self\.me\)/true/'" \
  "cards::empires::engineer::"
expect debt_past_the_row_wraps "test result: FAILED" \
  "edit src/encode.rs 's/obs\.debt\(p\)\.min\(i16::MAX as u32\) as i16/obs.debt(p) as i16/'" \
  "a_debt_past_the_row_reads_as_the_largest_number_it_holds"
# What the self-check knows of Forum and Engineer (the review of pull request 154).
expect forum_buy_read_at_its_gain "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/had\[p\.index\(\)\] \+ forum_gains\(log, p\) - waits\[p\.index\(\)\]/forum_gains(log, p) + 0 * (had[p.index()] + waits[p.index()])/'" \
  "a_forum_s_buy_is_counted_when_it_comes"
expect forum_buy_forgotten_at_a_turn_s_start "test result: FAILED" \
  "edit src/selfcheck.rs 's/\[1 \+ actions \+ given\(\|f\| f\.actions\), 1 \+ buys, coins\]/[1 + actions + given(|f| f.actions), 1 + buys - i64::from(forums), coins]/'" \
  "a_forum_s_buy_is_counted_when_it_comes"
expect forum_buy_to_the_turn_s_player_at_any_gain "test result: FAILED" \
  "edit src/cards/empires/forum.rs 's/if f\.player == h\.state\(\)\.turn_player\(\) \{/if true {/'" \
  "a_forum_s_buy_is_counted_when_it_comes"
expect engineer_that_left_still_a_play_to_call "test result: FAILED" \
  "edit src/selfcheck.rs 's/ \| \(id::ENGINEER, 1\) if c == Choice::Mode\(1\)/ if c == Choice::Mode(1)/'" \
  "an_engineer_that_trashed_itself_is_no_play_to_call"
expect engineer_trash_brings_no_second_gain "test result: FAILED" \
  "edit src/cards/empires/engineer.rs 's/if did\.moved > 0 \{/if did.moved > 9 {/'" \
  "an_engineer_s_gains_are_judged"
expect engineer_gains_at_five "test result: FAILED" \
  "edit src/cards/empires/engineer.rs 's/Cost::coins\(4\)/Cost::coins(5)/'" \
  "an_engineer_s_gains_are_judged"
expect engineer_gains_debt_and_potion_costs "test result: FAILED" \
  "edit src/cards/empires/engineer.rs 's/s\.cost_of\(card\)\.le\(Cost::coins\(4\)\)/s.cost_of(card).coins <= 4/'" \
  "an_engineer_s_gains_are_judged"
expect inventor_cuts_before_its_gain "test result: FAILED" \
  "edit src/cards/renaissance/inventor.rs 's/(    p\.ask\(GainUpToFour \{ owner: me\.owner\(\) \}\);\n)(    p\.lower_costs\(1\);\n)/\$2\$1/'" \
  each_way_of_playing_it_gains_then_cuts
expect expedition_draws_one_more "test result: FAILED" \
  "edit src/cards/adventures/expedition.rs 's/cleanup_draw\(2\)/cleanup_draw(1)/'" \
  each_purchase_draws_two_more
expect outpost_takes_two_off_each_time "test result: FAILED" \
  "edit src/cards/seaside/outpost.rs 's/if first \{/if true {/'" \
  "cards::seaside::outpost::"
expect mountain_village_draws_as_well "test result: FAILED" \
  "edit src/cards/renaissance/mountain_village.rs 's/p\.add_actions\(2\);/p.add_actions(1);/'" \
  "cards::renaissance::mountain_village::"
expect mountain_village_shows_its_take "test result: FAILED" \
  "edit src/cards/renaissance/mountain_village.rs 's/take_discard\(/discard_to_hand(/'" \
  "cards::renaissance::mountain_village::"
expect experiment_stays_in_play "test result: FAILED" \
  "edit src/cards/renaissance/experiment.rs 's/p\.to_pile\(me\);/let _ = me;/'" \
  "cards::renaissance::experiment::"
expect quest_pays_for_one_curse "test result: FAILED" \
  "edit src/cards/adventures/quest.rs 's/let paid = sel\.len\(\) == 2;/let paid = sel.len() >= 1;/'" \
  "cards::adventures::quest::"
expect raze_looks_at_one_more "test result: FAILED" \
  "edit src/cards/adventures/raze.rs 's/let n = self\.coins;/let n = self.coins + 1;/'" \
  "cards::adventures::raze::"
expect scouting_party_discards_two "test result: FAILED" \
  "edit src/cards/adventures/scouting_party.rs 's/\.min\(3\) as u8;/.min(2) as u8;/'" \
  "cards::adventures::scouting_party::"

expect mountain_village_log_hides_the_top_it_took "test result: FAILED" \
  "edit src/view.rs 's/ \| Move::DiscardToHand\(_, false\)//'" \
  "the_log_names_a_card_taken_to_hand_when_the_top_of_the_pile_went"
expect quest_takes_any_card_for_an_attack "test result: FAILED" \
  "edit src/cards/adventures/quest.rs 's/s\.types_of\(card\)\.has\(Types::ATTACK\)/true/'" \
  "cards::adventures::quest::"
expect mountain_village_draws_over_one_card "test result: FAILED" \
  "edit src/cards/renaissance/mountain_village.rs 's/== 0;/<= 1;/'" \
  "cards::renaissance::mountain_village::"
expect quest_counts_what_possession_returns "test result: FAILED" \
  "edit src/selfcheck/looks.rs 's/if !drawn && \*p/if *p/'" \
  "a_quest_s_discards_end_at_the_draws_of_its_step"
expect raze_leaves_the_rest_on_the_deck "test result: FAILED" \
  "edit src/cards/adventures/raze.rs 's/p\.discard_top\(self\.owner, self\.rest\);/let _ = self.rest;/'" \
  "selfcheck_runs_clean_with_the_looks"
expect a_later_reveal_is_the_grand_castle_s "test result: FAILED" \
  "edit src/selfcheck/columns.rs 's/Entry::Played \{ \.\. \} \| Entry::Bought/Entry::Bought/'" \
  "the_tokens_are_counted_from_the_log"
expect a_token_move_compared_with_the_step_after_it "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/s\.stack\.as_slice\(\) == before\.stack\.as_slice\(\)/s.stack.len() == before.stack.len()/'" \
  "the_coins_after_a_coffers_in_the_window_of_a_nomads_are_the_nomads"
expect any_curse_under_a_hideout_is_the_hideout_s "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/ \&\& causes\[i\]\.is_none\(\) => f\.cursed/ => f.cursed/'" \
  "a_curse_a_catacombs_gains_under_a_hideout_is_not_the_hideout_s"
expect a_hideout_gives_a_curse_for_any_card "test result: FAILED" \
  "edit src/cards/renaissance/hideout.rs 's/s\.types_of\(card\)\.has\(Types::VICTORY\)\.then/(card == card).then/'" \
  "a_curse_a_catacombs_gains_under_a_hideout_is_not_the_hideout_s"
expect raze_record_without_a_first_mate "test result: FAILED" \
  "edit src/selfcheck/looks.rs 's/let mate = n == 1/let mate = n == 99/'" \
  "a_first_mate_s_draws_are_not_cards_a_raze_took"
expect raze_takes_two "test result: FAILED" \
  "edit src/cards/adventures/raze.rs 's/p\.take_looked\(self\.owner, 1\);/p.take_looked(self.owner, 2);/'" \
  "selfcheck_runs_clean_with_the_looks"
expect scouting_party_looks_at_four "test result: FAILED" \
  "edit src/cards/adventures/scouting_party.rs 's/p\.look_top\(buyer, 5\);/p.look_top(buyer, 4);/'" \
  "selfcheck_runs_clean_with_the_looks"

# Unit L2: effects that outlive a turn or hear the other player.
expect swamp_hag_hears_a_gain_not_bought "test result: FAILED" \
  "edit src/cards/adventures/swamp_hag.rs 's/        f\.bought\n/        f.bought || true\n/'" \
  "cards::adventures::swamp_hag::"
expect swamp_hag_curses_its_owner "test result: FAILED" \
  "edit src/cards/adventures/swamp_hag.rs 's/gain\(f\.subject, curse/gain(f.player, curse/'" \
  "cards::adventures::swamp_hag::"
expect a_lasting_effect_outlives_its_player_s_next_turn "test result: FAILED" \
  "edit src/state.rs 's/!\(e\.policy\.life == Life::UntilMyTurn && e\.player == p\)/true || e.player == p/'" \
  "cards::seaside::lighthouse::"
expect lighthouse_guards_against_its_owner_too "test result: FAILED" \
  "edit src/state.rs 's/shields\(e\) && e\.player == p && e\.hears\(attacker\)/shields(e) \&\& (e.player == p || e.hears(p))/'" \
  "cards::seaside::lighthouse::"
expect enchantress_replaces_every_action "test result: FAILED" \
  "edit src/state.rs 's/self\.turn\.player == p && !self\.turn\.has\(Flag::ActionPlayed\)/self.turn.player == p/'" \
  "cards::empires::enchantress::"
expect enchantress_s_card_to_its_owner "test result: FAILED" \
  "edit src/cards/empires/enchantress.rs 's/p\.draw\(f\.subject, 1\)/p.draw(f.player, 1)/'" \
  "cards::empires::enchantress::"
expect lasting_record_reads_no_lighthouse "test result: FAILED" \
  "edit src/selfcheck/lasting.rs 's/if self\.holds\.any\(victim, id::LIGHTHOUSE\) \{/if false \&\& self.holds.any(victim, id::LIGHTHOUSE) {/'" \
  "the_record_reports_an_effect_that_does_not_happen_and_one_that_happens_twice"
expect records_skip_every_action_under_enchantress "test result: FAILED" \
  "edit src/selfcheck.rs 's/let mut found = if asks_way\(before, p\) \{/let mut found = if before.slot_of(id::ENCHANTRESS).is_some() {/'" \
  "only_the_first_action_of_a_charmed_turn_is_replaced"
expect replayed_horse_of_an_enchantress_uncounted "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/how == Play::Again && kept/false \&\& kept/'" \
  "a_horse_an_enchantress_kept_in_play_goes_back_when_played_again"
expect horse_stays_under_an_enchantress "by the plays and choices" \
  "edit src/cards/menagerie/horse.rs 's/let mut p = h\.plan\(\);/let keep = h.state().slot_of(id::ENCHANTRESS).is_some();\n    let mut p = h.plan();/; s/p\.to_pile\(me\);/if !keep { p.to_pile(me); }/'" \
  "a_horse_an_enchantress_kept_in_play_goes_back_when_played_again"
expect enchantress_waits_in_the_action_phase_only "test result: FAILED" \
  "edit src/state.rs 's/self\.turn\.player == p && !self\.turn\.has\(Flag::ActionPlayed\)/self.turn.player == p \&\& self.turn.phase == crate::turn::Phase::Action \&\& !self.turn.has(Flag::ActionPlayed)/'" \
  "the_first_action_may_come_in_the_buy_phase_or_at_night"
expect a_lost_play_keeps_its_protection "test result: FAILED" \
  "edit src/frame.rs 's/d\.policy\.life == Life::ThisTurn/d.policy.life != Life::NextStart/'" \
  "a_lost_play_protects_no_longer_than_its_turn"
expect records_take_a_called_card_for_the_first_action "test result: FAILED" \
  "edit src/selfcheck.rs 's/!calls && player == p && before/player == p \&\& before/; s/let calls = called/let _ = called/'" \
  "only_the_first_action_of_a_charmed_turn_is_replaced"

# Unit m2-moved-b: the cards that use the card just gained.
expect a_gain_offered_to_the_deck_once_the_card_has_left "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_seal.rs 's/f\.lies$/true/m'" \
  "selfcheck::moved_b::"
expect the_yes_to_the_deck_moves_nothing "test result: FAILED" \
  "edit src/cards/menagerie/way_of_the_seal.rs 's/h\.plan\(\)\.take_moved\(TakeTo::DeckTop\);//'" \
  "selfcheck::moved_b::"
expect tracker_registers_nothing "test result: FAILED" \
  "edit src/cards/nocturne/tracker.rs 's/p\.each_time\(me\.owner\(\), When::Gain, Gained\);/p.add_coins(0);/'" \
  "selfcheck::moved_b::"
expect pouch_without_its_buy "test result: FAILED" \
  "edit src/cards/nocturne/pouch.rs 's/p\.add_buys\(1\);//'" \
  "selfcheck::moved_b::"
expect travelling_fair_with_one_buy "test result: FAILED" \
  "edit src/cards/adventures/travelling_fair.rs 's/add_buys\(2\)/add_buys(1)/'" \
  "selfcheck::moved_b::"
expect tiara_plays_its_treasure_three_times "test result: FAILED" \
  "edit src/cards/prosperity/tiara.rs 's/Some\(self\.me\), 2\)/Some(self.me), 3)/'" \
  "selfcheck::moved_b::"
expect ghost_town_draws_two "test result: FAILED" \
  "edit src/cards/nocturne/ghost_town.rs 's/draw\(f\.player, 1\)/draw(f.player, 2)/'" \
  "selfcheck::moved_b::"
expect night_watchman_looks_at_four "test result: FAILED" \
  "edit src/cards/nocturne/night_watchman.rs 's/look_top\(me\.owner\(\), 5\)/look_top(me.owner(), 4)/'" \
  "selfcheck::moved_b::"
expect beside_without_the_yes_to_the_deck "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/=> about\(by, Verb::TakeMoved\)/=> None/'" \
  "a_tracker_moves_a_lost_city_before_its_draw"
expect the_moved_record_lets_any_number_of_questions "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/\.filter\(\|&i\| self\.open\[i\]\.asked < self\.open\[i\]\.due\)//'" \
  "the_record_reports_a_question_too_many"
expect the_moved_record_gives_a_question_to_any_gain_of_the_name "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/ && g\.window == window;/;/'" \
  "the_record_reports_a_question_too_many"
expect the_moved_record_asks_the_first_gain_first "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/ && g\.window == window;/;/; s/\.rposition\(asked_about\)/.position(asked_about)/'" \
  "two_gains_of_one_name_are_asked_about_apart"
expect the_moved_record_misses_no_question "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/g\.asked < g\.due && g\.piled/false \&\& g.piled/'" \
  "the_record_reports_a_question_missing"
expect the_moved_record_drops_a_gain_a_watchtower_left "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/Some\(i\) if m == 0 =>/Some(i) =>/'" \
  "the_record_keeps_a_gain_a_watchtower"
expect a_shop_s_second_coin_not_counted "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/\(id::SHOP, 1\)/(id::SHOP, 0)/'" \
  "a_shop_s_second_coin_is_not_one_of_the_storeroom_s_it_played"
expect a_shop_gives_two_coins_the_second_time "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/\(id::SHOP, 1\)/(id::SHOP, 2)/'" \
  "a_shop_s_second_coin_is_not_one_of_the_storeroom_s_it_played"
expect a_coffers_before_desperation_s_coins_not_counted "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/\*coins = super::after_token\(before, c, \*coins\);/let _ = coins;/'" \
  "a_coffers_spent_in_the_window_of_desperations_curse_is_counted"
expect a_vault_s_coins_come_before_a_coffers "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/super::coins_due\(before, due \+ second/(due - 1 + second/'" \
  "a_coffers_spent_before_the_coins_of_a_vault_takes_the_coin_token"
expect a_border_village_s_pick_not_read_as_a_turn_starts "test result: FAILED" \
  "edit src/selfcheck.rs 's/\(Asker::Card\(id::BORDER_VILLAGE\), 0, Choice::Card\(card\)\)\n            \| \(Asker::Card\(id::ENLARGE/(Asker::Card(id::ENLARGE/'" \
  "a_card_a_border_village_brings_as_a_turn_starts_goes_where_its_text_puts_it"
expect a_trash_of_sewers_not_read_as_a_turn_starts "test result: FAILED" \
  "edit src/selfcheck.rs 's/id::DUCAT \| id::SEWERS\), 0, Choice::Card\(_\)/id::DUCAT), 0, Choice::Card(_)/'" \
  "a_turn_that_ends_as_its_start_window_closes_counts_the_last_trash"
expect the_moves_of_a_game_with_possession_not_kept "test result: FAILED" \
  "edit src/selfcheck.rs 's/\[id::FORUM, id::POSSESSION, id::PRIEST\]/[id::FORUM, id::PRIEST]/'" \
  "a_possessed_player_s_card_may_be_shuffled_in_the_step_that_returns_it"
expect a_war_that_found_no_card_takes_the_next_trash "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/o\.by == id::WAR\)\.for_each/o.by == id::WAR \&\& false).for_each/'" \
  "a_card_trashed_after_a_war_that_found_none_is_not_the_war_s"
expect a_smaller_hand_passes_for_a_way_of_the_mole "test result: FAILED" \
  "edit src/selfcheck.rs 's/due\.has\[2\]\.max\(n\.min\(has\[2\] \+ left\)\)/n.min(has[2] + left)/'" \
  "a_hand_smaller_than_the_cards_there_were_is_no_way_of_the_mole"
expect an_inn_left_where_it_was_passes_for_shuffled "test result: FAILED" \
  "edit src/selfcheck/moved.rs 's/deck\(s\) == deck\(before\) \+ 1/deck(s) >= deck(before)/'" \
  "an_inn_that_never_reached_the_deck_is_not_taken_for_a_shuffled_one"
expect a_squire_s_attack_goes_to_the_other_player "test result: FAILED" \
  "edit src/cards/dark_ages/squire.rs 's/gain\(self\.owner, card,/gain(self.owner.other(), card,/'" \
  "what_a_card_trashed_by_a_farmland_gains_is_judged"
expect a_hunting_grounds_gives_two_estates "test result: FAILED" \
  "edit src/cards/dark_ages/hunting_grounds.rs 's/\(id::ESTATE, 3\)/(id::ESTATE, 2)/'" \
  "what_a_card_trashed_by_a_farmland_gains_is_judged"
expect a_farmland_gains_a_gold_more "test result: FAILED" \
  "edit src/cards/hinterlands/farmland.rs 's/h\.plan\(\)\.gain\(self\.owner, card, GainTo::Discard\);/let gold = h.state().slot_of(id::GOLD);\n        let mut p = h.plan();\n        p.gain(self.owner, card, GainTo::Discard);\n        gold.map(|k| p.gain(self.owner, k, GainTo::Discard));/'" \
  "what_a_card_trashed_by_a_farmland_gains_is_judged"
expect a_haunted_castle_brings_a_possessor_a_gold "test result: FAILED" \
  "edit src/cards/empires/haunted_castle.rs 's/    if own \{/    if own || !own {/'" \
  "a_haunted_castle_of_a_possessor_brings_no_gold"
expect a_castle_brings_two_silvers "test result: FAILED" \
  "edit src/cards/empires/crumbling_castle.rs 's/p\.gain\(f\.player, silver, GainTo::Discard\);/p.gain(f.player, silver, GainTo::Discard);\n        p.gain(f.player, silver, GainTo::Discard);/'" \
  "a_castle_scrap_trashes_brings_one_silver"
expect a_hex_put_back_before_it_is_followed "test result: FAILED" \
  "edit src/turn.rs 's/(let Some\(hex\) = turned\.or_else\(\|\| next_hex\(s, chance\)\) else \{ return Some\(none\) \};)/s.fate.hexes_discard |= turned.map_or(0, |h| h.bit());\n            let Some(hex) = turned.or_else(|| next_hex(s, chance)) else { return Some(none) };\n            s.fate.hexes_discard |= hex.bit();/'" \
  "a_hex_that_asks_is_not_put_back_yet"
expect farmland_record_reads_the_costs_after_an_inventor_s_cut "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/then\.turn\.cheaper = cheaper;/let _ = (\&mut then, cheaper);/'" \
  "a_farmland_is_judged_before_the_cut_of_the_inventor_that_gained_it"
expect sewers_bound_hears_no_landscape "test result: FAILED" \
  "edit src/setup.rs 's/usize::from\(self\.rows\(table\)\.any/usize::from(rows().any/'" \
  "sewers_loop_counts_the_marks"
expect night_watchman_shows_its_discards "test result: FAILED" \
  "edit src/cards/nocturne/night_watchman.rs 's/discard_selected\(sel\)/discard_selected_shown(sel)/'" \
  "selfcheck::moved_b_scenes::"
expect any_card_may_discard_face_up "test result: FAILED" \
  "edit src/obscheck.rs 's/by\.is_some_and\(\|c\| DISCARDS_FACE_UP\.contains\(&c\)\)/true/'" \
  "a_discard_of_several_is_face_up"
expect a_boon_s_gain_counted_onto_the_discard_pile "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/m\.hand == 0 \{ to_hand \}/m.hand == 0 { 0 }/'" \
  "a_boon_gains_a_card_to_the_hand_as_the_turn_starts"

# Unit T: where a moved card goes.
expect watchtower_puts_on_the_deck_what_it_should_trash "test result: FAILED" \
  "edit src/cards/prosperity/watchtower.rs 's/Where::Trash => TakeTo::Trash,/Where::Trash => TakeTo::DeckTop,/'" \
  "cards::prosperity::watchtower::"
expect watchtower_offered_once_the_card_has_left "test result: FAILED" \
  "edit src/cards/prosperity/watchtower.rs 's/Some\(\|_, f\| f\.lies\);/Some(\|_, _\| true);/'" \
  "cards::prosperity::watchtower::"
expect den_of_sin_gained_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/nocturne/den_of_sin.rs 's/const GAINED_TO: GainTo = GainTo::Hand;/const GAINED_TO: GainTo = GainTo::Discard;/'" \
  "cards::nocturne::den_of_sin::"
expect tunnel_shown_for_no_gold "test result: FAILED" \
  "edit src/cards/hinterlands/tunnel.rs 's/p\.gain\(f\.player, gold, GainTo::Discard\);/let _ = gold;/'" \
  "cards::hinterlands::tunnel::"
expect a_window_keeps_sight_of_a_card_that_left "test result: FAILED" \
  "edit src/turn.rs 's/ \|\| lies\(s, card, by\)\.is_none\(\) \{/ {/; s/\n    set_by\(s, i, By::gone\);//'" \
  "cards::prosperity::watchtower::"
expect a_window_keeps_sight_of_a_card_that_was_played "test result: FAILED" \
  "edit src/turn.rs 's/(fn enter_play\(.*?)moving\(s, None, \|s\| (\{.*?\n    \})\)/\$1\$2/s'" \
  "a_card_played_from_where_it_was_gained"
expect replace_moves_an_older_copy "test result: FAILED" \
  "edit src/cards/intrigue/replace.rs 's/did\.lies\(\) \&\&/did.moved > 0 \&\&/'" \
  "cards::intrigue::replace::"
expect wandering_minstrel_still_looks_as_it_discards "test result: FAILED" \
  "edit src/cards/dark_ages/wandering_minstrel.rs 's/\n        p\.put_back\(owner\);//'" \
  "cards::dark_ages::wandering_minstrel::"
expect a_watchtower_due_and_not_offered_record "and is not asked for the Watchtower held" \
  "edit src/cards/prosperity/watchtower.rs 's/Some\(\|_, f\| f\.lies\);/Some(\|_, _\| false);/'" \
  "selfcheck_runs_clean_with_moved_cards"
expect a_watchtower_offered_for_a_card_gone_record "which has gone" \
  "edit src/cards/prosperity/watchtower.rs 's/Some\(\|_, f\| f\.lies\);/Some(\|_, _\| true);/'" \
  "a_watchtower_is_not_offered_for_a_card_shuffled_away"
expect a_market_square_that_brings_two_golds "test result: FAILED" \
  "edit src/cards/dark_ages/market_square.rs 's/h\.plan\(\)\.gain\(f\.player, gold, GainTo::Discard\);/let mut p = h.plan(); for _ in 0..2 { p.gain(f.player, gold, GainTo::Discard); }/'" \
  "selfcheck_runs_clean_with_moved_cards"
expect a_discard_s_waiting_card_left_unseen "test result: FAILED" \
  "edit src/turn.rs 's/\n            \| Step::DiscardFromDeck \{ \.\. \}//'" \
  "a_vassal_waits_over_the_window"
expect trigger_record_passes_a_second_gold "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/let more = brought > due/let more = false/'" \
  "the_trigger_record_reports_each_difference"
expect second_market_square_never_offered_record "holds another Market Square and is not offered it" \
  "edit src/turn.rs 's/Live::HandDiscard => s\.count/Live::HandDiscard => self.unused(s, k) \&\& s.count/' && edit src/card.rs 's/Live::Hand \| Live::InPlay\)/Live::Hand | Live::InPlay | Live::HandDiscard)/'" \
  "a_second_market_square_is_due"
expect second_market_square_not_offered_over_a_gain_window "holds another Market Square and is not offered it" \
  "edit src/turn.rs 's/Live::HandDiscard => s\.count/Live::HandDiscard => (self.unused(s, k) \|\| !s.stack.as_slice().iter().any(\|f\| matches!(f, Frame::Engine(EngineFrame::Window(w)) if w.when == When::Gain))) \&\& s.count/' && edit src/card.rs 's/Live::Hand \| Live::InPlay\)/Live::Hand | Live::InPlay | Live::HandDiscard)/'" \
  "a_second_market_square_is_due"
expect the_windows_of_a_moved_card_left_out_of_the_stack_bound "by setup" \
  "edit src/setup.rs 's/ \+ self\.moved_bound\(table\)//'" \
  "a_chain_of_market_squares"
expect waiting_tunnels_left_unmarked_in_the_random_check "the observations differ where the viewer reads no difference" \
  "edit src/turn.rs 's/by\.put\(Spot::Discard\)\.unseen\(\)/by.put(Spot::Discard)/g'" \
  "discard_worlds_leak_nothing"
expect waiting_tunnels_left_unmarked_for_the_other_player "and the observation tells nothing apart" \
  "edit src/turn.rs 's/by\.put\(Spot::Discard\)\.unseen\(\)/by.put(Spot::Discard)/g'" \
  "the_number_of_tunnels_waiting"
expect tunnels_waiting_to_be_shown_counted_by_the_observation_check "test result: FAILED" \
  "edit src/obscheck.rs 's/\.filter\(\|g\| !unseen\(g\)\)//'" \
  "the_number_of_tunnels_waiting"
expect an_answer_forgotten_in_one_world_alone "test result: FAILED" \
  "edit src/obscheck.rs 's/let \[read_a, read_b\] = \&answers_forgotten_together\(\[read_a, read_b\]\);//'" \
  "an_answer_forgotten_in_one_world_is_forgotten_in_both"
expect any_buy_phase_question_taken_for_a_purchase "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/\(d\.kind\.asker, d\.kind\.step\) == \(Asker::Turn\(Phase::Buy\), 0\)/d.kind.asker == Asker::Turn(Phase::Buy)/'" \
  "a_question_of_the_buy_phase_that_buys_nothing_keeps_the_soothsayer"
expect a_hunting_lodge_record_one_card_off "test result: FAILED" \
  "edit src/selfcheck/menagerie.rs 's/let left = has \+ /let left = has - 1 + /'" \
  "a_hunting_lodge_s_new_hand_draws_the_gold_of_its_tunnel"
expect a_raze_discard_before_its_take_unread "test result: FAILED" \
  "edit src/selfcheck/looks.rs 's/if early \|\| /if /'" \
  "a_raze_discards_nothing_before_its_take"
expect gains_dropped_as_the_turn_ends "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/let ended = s\.turn\.number != before\.turn\.number;/let ended = false;/'" \
  "the_record_reports_a_question_missing_when_the_turn_ends"
expect a_copy_the_clean_up_discards_taken_for_the_gained_one "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/let hidden = ended \&\& /let hidden = false \&\& ended \&\& /'" \
  "the_record_reports_a_question_missing_when_the_turn_ends"
expect a_gain_judged_only_at_a_phase_s_question "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/asking \&\& windows\(s, g\.by\) == 0/asking \&\& g.by != g.by/'" \
  "the_record_reports_a_question_missing_once_the_window_is_gone"
expect a_farmland_that_owes_nothing_once_costs_are_cut "test result: FAILED" \
  "edit src/cards/hinterlands/farmland.rs 's/s\.id\(card\) != id::FARMLAND$/s.id(card) != id::FARMLAND \&\& Some(s.cost_of(card)) == crate::ids::info(s.id(card)).cost/m'" \
  "a_farmland_under_a_highway_still_owes_its_gain"
expect a_hideout_curses_for_a_catacombs "test result: FAILED" \
  "edit src/cards/renaissance/hideout.rs 's/s\.types_of\(card\)\.has\(Types::VICTORY\)\.then/(s.types_of(card).has(Types::VICTORY) || s.id(card) == id::CATACOMBS).then/'" \
  "a_hideout_that_trashes_a_catacombs_gains_no_curse"
expect underling_gives_two_favors "test result: FAILED" \
  "edit src/cards/allies/underling.rs 's/p\.add_favors\(me\.owner\(\), 1\);/p.add_favors(me.owner(), 2);/'" \
  "cards::allies::underling::"
expect cave_dwellers_draws_two_cards "test result: FAILED" \
  "edit src/cards/allies/cave_dwellers.rs 's/p\.draw\(self\.owner, 1\);/p.draw(self.owner, 2);/'" \
  "cards::allies::cave_dwellers::"
expect cave_dwellers_offered_without_a_favor "test result: FAILED" \
  "edit src/cards/allies/cave_dwellers.rs 's/Some\(\|s, f\| s\.favors\(f\.player\) > 0\);/Some(|_, _| true);/'" \
  "cards::allies::cave_dwellers::"
expect circle_of_witches_offered_for_two_favors "test result: FAILED" \
  "edit src/cards/allies/circle_of_witches.rs 's/s\.favors\(f\.player\) >= FAVORS\.into\(\)/s.favors(f.player) + 1 >= FAVORS.into()/'" \
  "cards::allies::circle_of_witches::"
expect circle_of_witches_curses_its_own_player "test result: FAILED" \
  "edit src/cards/allies/circle_of_witches.rs 's/p\.gain\(f\.player\.other\(\), curse/p.gain(f.player, curse/'" \
  "cards::allies::circle_of_witches::"
expect trappers_lodge_offered_once_the_card_has_left "test result: FAILED" \
  "edit src/cards/allies/trappers_lodge.rs 's/f\.lies && s\.favors/s.favors/'" \
  "cards::allies::trappers_lodge::"
expect trappers_lodge_moves_the_card_for_nothing "test result: FAILED" \
  "edit src/cards/allies/trappers_lodge.rs 's/    p\.spend_favors\(f\.player, 1\);\n//'" \
  "cards::allies::trappers_lodge::"
expect coastal_haven_keeps_more_cards_than_favors "test result: FAILED" \
  "edit src/cards/allies/coastal_haven.rs 's/s\.favors\(p\)\.min\(s\.size\(Loc::Hand\(p\)\)\)/s.size(Loc::Hand(p))/'" \
  "cards::allies::coastal_haven::"
expect a_kept_card_discarded_in_clean_up "test result: FAILED" \
  "edit src/zones.rs 's/\(0\.\.n\)\.for_each\(\|_\| _ = hand\.remove\(card\)\);/_ = (card, n);/'" \
  "cards::allies::coastal_haven::"
expect the_window_of_an_ally_offers_the_tavern_mat "test result: FAILED" \
  "edit src/turn.rs 's/!self\.for_a_landscape\(\) && s\.count/s.count/'" \
  "cards::allies::circle_of_witches::"
expect a_replay_opens_no_window_for_the_ally "test result: FAILED" \
  "edit src/turn.rs 's/(Step::Replayed \{ player, card \} => \{\n\s+if )landscape_hears\(s, When::ActionResolved\)/\${1}false/'" \
  "cards::allies::circle_of_witches::"
expect a_second_ally_accepted "test result: FAILED" \
  "edit src/setup.rs 's/landscapes_of\(Types::ALLY\)\.nth\(1\)/landscapes_of(Types::ALLY).nth(2)/'" \
  "a_game_has_one_ally_exactly_when_it_has_a_liaison"
expect a_liaison_without_an_ally_accepted "test result: FAILED" \
  "edit src/setup.rs 's/\(Some\(card\), None\) => return Err\(SetupError::Ally \{ card, why: \"a Liaison[^\n]*/(Some(_), None) => {}/'" \
  "a_game_has_one_ally_exactly_when_it_has_a_liaison"
expect the_ally_s_windows_under_replays_left_out_of_the_bound "test result: FAILED" \
  "edit src/setup.rs 's/kept \+ usize::from\(replays\)/{ _ = replays; kept }/'" \
  "a_landscape_that_hears_each_play_adds_a_window_for_each_replay"
expect a_row_swaps_the_favors "test result: FAILED" \
  "edit src/encode.rs 's/int\(obs\.favors\(p\), /int(obs.favors(p.other()), /'" \
  "a_row_carries_the_favors_and_a_game_with_trappers_lodge_is_refused"
expect a_game_with_trappers_lodge_encoded "test result: FAILED" \
  "edit src/encode.rs 's/obs\.landscapes\(\)\.contains\(&id::TRAPPERS_LODGE\)/false/'" \
  "a_row_carries_the_favors_and_a_game_with_trappers_lodge_is_refused"
expect any_card_the_lodge_moves_lets_a_lost_city_wait "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/\n\s+&& cards\[\.\.\] == \[id::LOST_CITY\]//'" \
  "the_trigger_record_reports_each_difference"
expect a_lost_city_the_lodge_moved_need_not_draw "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/if listened \|\| lodged \{/if listened {/'" \
  "the_trigger_record_reports_each_difference"
expect an_inn_the_lodge_moved_may_lie_anywhere "test result: FAILED" \
  "edit src/selfcheck/favors.rs 's/moved_since \|\| lies/moved_since || c == id::INN || lies/'" \
  "the_favor_record_reports_an_effect_that_does_not_happen"
expect favor_record_passes_a_second_curse "test result: FAILED" \
  "edit src/selfcheck/favors.rs 's/ \|\| second\)/)/; s/let second = /let _second = /'" \
  "the_favor_record_reports_an_effect_that_does_not_happen"
expect favor_record_forgets_the_plays_of_a_liaison "test result: FAILED" \
  "edit src/selfcheck/favors.rs 's/self\.unanswered\[player\.index\(\)\] \+= of/self.unanswered[player.index()] = of/'" \
  "circle_of_witches_is_offered_for_each_play_of_a_replayed_liaison"
expect favor_record_takes_any_offer_of_the_ally "test result: FAILED" \
  "edit src/selfcheck/favors.rs 's/\(!due && self\.offers\(s\)\)/(!due \&\& false \&\& self.offers(s))/'" \
  "the_favor_record_reports_an_effect_that_does_not_happen"
expect a_boon_stays_open_under_cave_dwellers "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/self\.unended = self\.close\(\(s, s\), false\)\.err\(\);//'" \
  "cave_dwellers_after_a_boon_at_the_start_of_a_turn_has_its_own_discard"
expect favor_record_takes_any_call_from_the_mat "test result: FAILED" \
  "edit src/selfcheck/favors.rs 's/called\.filter\(\|_\| self\.uncalled/called.filter(|_| false \&\& self.uncalled/'" \
  "the_favor_record_reports_an_effect_that_does_not_happen"
expect the_possessor_forgets_the_card_they_kept "test result: FAILED" \
  "edit src/zones.rs 's/if l\.by\(p\.other\(\)\) \{\s+\/\/[^\n]*\s+o\.hand_seen = o\.hand;\s+\}//'" \
  "coastal_haven_the_possessor_still_knows_the_card_they_kept"
expect no_coastal_haven_at_the_end_of_an_outpost_turn "test result: FAILED" \
  "edit src/turn.rs 's/if landscape_hears\(s, When::HandCleanup\)/if s.turn.kind != TurnKind::Outpost \&\& landscape_hears(s, When::HandCleanup)/'" \
  "the_favor_record_reports_an_ally_that_is_not_offered"
expect trappers_lodge_in_the_gainer_s_own_turn_alone "test result: FAILED" \
  "edit src/cards/allies/trappers_lodge.rs 's/f\.lies \&\& s\.favors/f.lies \&\& s.turn_player() == f.player \&\& s.favors/'" \
  "the_favor_record_reports_an_ally_that_is_not_offered"
expect cave_dwellers_never_offered "test result: FAILED" \
  "edit src/cards/allies/cave_dwellers.rs 's/s\.favors\(f\.player\) > 0/s.favors(f.player) > 200/'" \
  "the_favor_record_reports_an_ally_that_is_not_offered"
expect the_last_sun_comes_one_early "test result: FAILED" \
  "edit src/turn.rs 's/if s\.landscapes\.sun == 0 \{/if s.landscapes.sun <= 1 {/'" \
  "the_last_sun_is_taken_by_an_omen_played_in_any_way"
expect a_poet_takes_no_sun "test result: FAILED" \
  "edit src/cards/rising_sun/poet.rs 's/p\.take_sun\(me\.owner\(\)\);//'" \
  "the_last_sun_is_taken_by_an_omen_played_in_any_way"
expect an_open_window_offers_the_new_prophecy "test result: FAILED" \
  "edit src/turn.rs 's/w\.used_landscapes \|= 1 << l;\n(\s+\}\n\s+\}\n\s+imp\.last_sun)/w.used_landscapes |= 0;\n\${1}/'" \
  "a_treasure_gained_before_the_last_sun_brings_nothing"
expect kind_emperor_waits_for_the_next_turn "test result: FAILED" \
  "edit src/cards/rising_sun/kind_emperor.rs 's/= Some\(gain\);/= None;/'" \
  "the_last_sun_is_taken_by_an_omen_played_in_any_way"
expect growth_brings_a_card_as_dear "test result: FAILED" \
  "edit src/cards/rising_sun/growth.rs 's/cost_of\(card\)\.lt\(/cost_of(card).le(/'" \
  "the_prophecies_beside_the_cards_that_meet_them"
expect growth_gives_to_the_turn_s_player "test result: FAILED" \
  "edit src/cards/rising_sun/growth.rs 's/h\.plan\(\)\.ask\(Cheaper \{ owner: f\.player, than \}\);/let owner = h.state().turn_player();\n        h.plan().ask(Cheaper { owner, than });/'" \
  "in_a_possessed_turn_the_possessor_gains_both"
expect great_leader_hears_a_treasure "test result: FAILED" \
  "edit src/cards/rising_sun/great_leader.rs 's/s\.types_of\(p\.card\(\)\)\.has\(Types::ACTION\)/[Types::ACTION, Types::TREASURE].iter().any(|&t| s.types_of(p.card()).has(t))/'" \
  "the_last_sun_is_taken_by_an_omen_played_in_any_way"
expect growth_s_bound_forgets_the_skulk "test result: FAILED" \
  "edit src/setup.rs 's/times\(with_gold\(id::SKULK, 0\), copies\(id::SKULK\)\)/times(with_gold(id::SKULK, 0), 0 * copies(id::SKULK))/'" \
  "the_bound_holds_the_chains_that_start_anew"
expect growth_s_bound_forgets_what_a_trash_gains "test result: FAILED" \
  "edit src/setup.rs 's/times\(gains, first\)\.chain/times(gains, 0 * first).chain/'" \
  "the_bound_holds_the_chains_that_start_anew"
expect growth_s_bound_forgets_the_chain "test result: FAILED" \
  "edit src/setup.rs 's/marks \* self\.links_from\(\|_, _\| true\) \+ r\.on_gain/0 * marks + r.on_gain/'" \
  "the_largest_bounds_found_with_growth"
expect growth_s_bound_forgets_the_supply "test result: FAILED" \
  "edit src/setup.rs 's/\.map\(by_chains\)\.sum::<usize>\(\)\.min\(by_supply\)/.map(by_chains).sum::<usize>().max(by_supply)/'" \
  "the_largest_bounds_found_with_growth"
expect growth_s_bound_counts_a_hex_too_few "test result: FAILED" \
  "edit src/setup.rs 's/const LEADING_HEXES: usize = 4;/const LEADING_HEXES: usize = 3;/'" \
  "the_hexes_that_lead_to_a_gain"
expect village_record_takes_a_gained_carriage_for_a_call "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/When::Gain \| When::Trash\) \|\| calls/When::Gain | When::Trash) || calls || c == Choice::Card(id::ROYAL_CARRIAGE)/'" \
  "a_royal_carriage_gained_as_the_turn_starts_is_not_called"
expect village_record_shuffles_the_cards_looked_at "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/let looked = super::favors::apart\(s, d\.subject\);/let looked = 0;/'" \
  "an_inn_gained_under_a_lookout_leaves_the_cards_looked_at"
expect prophecy_record_keeps_growth_due_with_nothing_left "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/\*surely &= supply_has\(/*surely \&= true || supply_has(/'" \
  "a_listener_that_takes_the_last_cheaper_card_leaves_growth_nothing"
expect prophecy_record_lets_growth_bring_nothing "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/\*surely &= supply_has\(/*surely \&= false \&\& supply_has(/'" \
  "a_listener_that_takes_the_last_cheaper_card_leaves_growth_nothing"
expect prophecy_record_gives_the_emperor_s_card_to_anyone "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/if a\.d\.subject != p \|\| /if a.d.subject != p \&\& false \&\& /'" \
  "the_record_reports_the_last_sun_s_card_given_to_the_other_player"
expect prophecy_record_gives_an_answer_a_later_treasure "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/given\.peek\(\) == Some\(&\(p, card\)\) &&/false \&\& given.peek() == Some(\&(p, card)) \&\&/'" \
  "a_treasure_gained_after_growth_s_answer_waits_for_its_own"
expect prophecy_record_takes_a_sun_for_a_way "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/self\.left \+= std::mem::take\(&mut self\.latest\);/_ = std::mem::take(\&mut self.latest);/'" \
  "the_last_sun_is_taken_by_an_omen_played_in_any_way"
expect prophecy_record_takes_one_sun_of_a_reckless_omen "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/1 \+ i64::from\(reckless_pile\(before\) == Some\(card\)\)/1 + 0 * i64::from(reckless_pile(before) == Some(card))/'" \
  "the_last_sun_is_taken_by_an_omen_played_in_any_way"
expect prophecy_record_lets_a_prophecy_act_early "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/let early = offered\(s\) \|\| answers\.iter\(\)\.any\(acts\);/let early = false \&\& (offered(s) || answers.iter().any(acts));/'" \
  "the_record_reports_a_prophecy_that_acts_early_not_at_all_or_twice"
expect the_bound_of_replays_asks_the_allies_alone "test result: FAILED" \
  "edit src/setup.rs 's/self\.landscape_hears\(When::ActionResolved\)/self.landscapes_of(Types::ALLY).any(|c| hears(c, When::ActionResolved))/'" \
  "a_landscape_that_hears_each_play_adds_a_window_for_each_replay"
expect prophecy_record_takes_a_sun_for_a_replaced_omen "test result: FAILED" \
  "edit src/selfcheck/prophecy.rs 's/ \|\| other == Some\(i\) \{/ || other == Some(usize::MAX) {/'" \
  "an_omen_under_enchantress_takes_no_sun"
expect soothsayer_record_counts_a_lost_city_s_draw "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/ && causes\[i\]\.is_none\(\) \{/ {/'" \
  "growth_brings_what_the_card_it_follows_gains_too"
expect soothsayer_record_excuses_each_draw_before_the_curse "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/ && causes\[i\]\.is_none\(\) \{/ \&\& curses[player.index()] > 0 {/'" \
  "the_names_record_reports_each_difference"
expect reaction_record_stops_at_a_card_growth_brings "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/by != Some\(id::GROWTH\)/by != Some(id::GROWTH) || true/'" \
  "growth_acts_between_the_silvers_of_a_beggar"
expect village_record_forgets_what_the_first_inn_discarded "test result: FAILED" \
  "edit src/selfcheck/villages.rs 's/there \+= count;/let _ = count;/'" \
  "a_second_inn_draws_what_the_first_discarded"
expect quest_record_counts_what_a_window_discards "test result: FAILED" \
  "edit src/selfcheck/looks.rs 's/cause\.is_some_and\(\|by\| by != b\.event\)/cause.is_some_and(|by| by != b.event \&\& false)/'" \
  "quest_discards_its_own_cards_alone"
expect a_castle_gains_before_its_mode_is_chosen "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/\(Verb::Gain, _\) => false/(Verb::Gain, _) => by == id::SPRAWLING_CASTLE/'" \
  "growth_s_duchy_is_not_the_sprawling_castle_s"
expect hunter_record_waits_across_the_turn_s_end "test result: FAILED" \
  "edit src/selfcheck/allies.rs 's/\n\s+&& s\.turn\.number == before\.turn\.number\n(\s+&& s\.decision\(\)\.is_some_and\(\|d\| matches!\(d\.kind\.asker, Asker::Turn\(_\)\) && d\.kind\.step > 0)/\n\${1}/'" \
  "a_hunter_that_reveals_nothing_is_done_when_the_turn_ends"
expect owed_record_lets_a_replaced_play_owe "test result: FAILED" \
  "edit src/selfcheck.rs 's/ && !lost && other != Some\(i\) \{/ \&\& !lost \&\& other != Some(usize::MAX) {/'" \
  "a_replaced_play_owes_nothing_and_takes_nothing_back"
expect event_record_waits_for_a_card_growth_took "test result: FAILED" \
  "edit src/selfcheck/events.rs 's/Some\(c\) != next && gone\(c\)/Some(c) != next \&\& gone(c) \&\& false/'" \
  "what_comes_beside_a_counted_card_is_in_no_count_of_that_card"
expect obscheck_credits_the_omen_s_reveal_to_the_last_asker "test result: FAILED" \
  "edit src/obscheck.rs 's/\{ of_omen\.or\(by\) \}/{ _ = of_omen; by }/'" \
  "the_reveal_after_the_last_sun_s_card_is_the_omen_s"
expect growth_s_bound_forgets_the_marks_of_a_landscape "test result: FAILED" \
  "edit src/setup.rs 's/self\.rows\(table\)\.any\(\|r\| acts_each_time\(r\.card\) && r\.on_gain > 0\);\n(\s+let marks = if each)/kinds.iter().filter_map(|\&c| find(table, c)).any(|r| acts_each_time(r.card) \&\& r.on_gain > 0);\n\${1}/'" \
  "growth_s_bound_reads_landscapes_and_cultists"
expect growth_s_bound_forgets_a_cultist_s_draw "test result: FAILED" \
  "edit src/setup.rs 's/\(id::CULTIST, 3\)\]/(id::CULTIST, 1)]/'" \
  "growth_s_bound_reads_landscapes_and_cultists" "every_card_that_hears_a_trash_says_what_it_gains"
expect moved_bound_forgets_the_squares_drawn_back "test result: FAILED" \
  "edit src/setup.rs 's/self\.squares\(sewers\)\.0/self.squares(false).0/'" \
  "market_squares_drawn_back_stay_within_the_stack_bound"
expect a_cultist_frees_its_levels_for_each_card_it_draws "test result: FAILED" \
  "edit src/setup.rs 's/ChainStart \{ free: 0, \.\.gains \}/gains/'" \
  "the_largest_bounds_found_with_growth"
expect hex_record_forgets_the_card_shown_on_the_deck "test result: FAILED" \
  "edit src/selfcheck.rs 's/placed\.pop\(\);\n\s+placed\.push\(top\);/_ = top;/'" \
  "a_poet_shows_the_deck_that_famine_shuffled_before"

# Debt and the rest of the turn.
expect litter_takes_no_debt "test result: FAILED" \
  "edit src/cards/rising_sun/litter.rs 's/p.take_debt\(1\)/p.take_debt(0)/'" \
  litter_draws_two
expect credit_takes_no_debt "test result: FAILED" \
  "edit src/cards/rising_sun/credit.rs 's/p.take_debt\(debt\)/p.take_debt(0)/'" \
  credit_gains_an_action
expect asceticism_pays_past_the_coins "test result: FAILED" \
  "edit src/cards/rising_sun/asceticism.rs 's/paid < s.turn_coins\(\) \&\& //'" \
  asceticism_pays_one_amount
expect change_takes_debt_without_a_gain "test result: FAILED" \
  "edit src/cards/rising_sun/change.rs 's/p.trash\(self.owner, card, Loc::Hand\(self.owner\)\);/p.trash(self.owner, card, Loc::Hand(self.owner));\n        p.take_debt(1);/'" \
  change_with_no_dearer
expect change_gains_a_card_no_dearer "test result: FAILED" \
  "edit src/cards/rising_sun/change.rs 's/coins > s.cost_of/coins >= s.cost_of/'" \
  change_takes_the_difference
expect snake_witch_curses_without_the_return "test result: FAILED" \
  "edit src/cards/rising_sun/snake_witch.rs 's/p.to_pile\(self.me\);\n//'" \
  snake_witch_returns_itself
expect practice_plays_once "test result: FAILED" \
  "edit src/cards/rising_sun/practice.rs 's/None, 2\)/None, 1)/'" \
  practice_plays_an_action
expect capital_city_pays_coins_for_one_discard "test result: FAILED" \
  "edit src/cards/allies/capital_city.rs 's/sel.len\(\) == 2/sel.len() >= 1/'" \
  capital_city_discards_two
expect galleria_hears_a_gain_before_it "test result: FAILED" \
  "edit src/cards/allies/galleria.rs 's/p.add_coins\(3\);/p.add_coins(3);\n    p.add_buys(1);/'" \
  galleria_hears_only_later
expect galleria_hears_no_three "test result: FAILED" \
  "edit src/cards/allies/galleria.rs 's/Cost::coins\(3\), //'" \
  galleria_gives_a_buy
expect groundskeeper_counts_actions "test result: FAILED" \
  "edit src/cards/empires/groundskeeper.rs 's/Types::VICTORY/Types::ACTION/'" \
  groundskeeper_counts
expect change_leaves_no_place_to_pay_debt_first "test result: FAILED" \
  "edit src/cards/rising_sun/change.rs 's/p.may_act\(Act::PayDebtFromCoffers\);//'" \
  change_under_throne_room_lets
expect snake_witch_returns_without_showing "test result: FAILED" \
  "edit src/cards/rising_sun/snake_witch.rs 's/p.reveal_hand\(owner\);//'" \
  snake_witch_shown_shows
expect capital_city_shows_its_discards "test result: FAILED" \
  "edit src/cards/allies/capital_city.rs 's/p.discard_selected\(sel\)/p.discard_selected_shown(sel)/'" \
  capital_city_s_discard_shows
expect selfcheck_lets_galleria_buys_differ "test result: FAILED" \
  "edit src/selfcheck/rest_of_turn.rs 's/i64::from\(s.turn.buys\) != want/false/'" \
  a_purchase_beside_galleria_with_a_wrong

# Coffers and Villagers.
expect candlestick_maker_gives_no_coffers "test result: FAILED" \
  "edit src/cards/guilds/candlestick_maker.rs 's/p\.add_coffers\(me\.owner\(\), 1\);//'" \
  "selfcheck::coffers::"
expect plaza_discards_any_card "test result: FAILED" \
  "edit src/cards/guilds/plaza.rs 's/a\.is_none_or\(\|c\| s\.types_of\(c\)\.has\(Types::TREASURE\)\)/a.is_none_or(|_| s.size(Loc::Hand(self.owner)) > 0)/'" \
  "selfcheck::coffers::"
expect butcher_returns_coffers_for_a_coin "test result: FAILED" \
  "edit src/cards/guilds/butcher.rs 's/p\.remove_coffers\(self\.owner, 1\);/p.remove_coffers(self.owner, 1);\n                p.add_coins(1);/'" \
  "selfcheck::coffers::"
expect lackeys_gives_one_villager "test result: FAILED" \
  "edit src/cards/renaissance/lackeys.rs 's/add_villagers\(f\.player, 2\)/add_villagers(f.player, 1)/'" \
  "selfcheck::coffers::"
expect spices_gained_gives_one_coffers "test result: FAILED" \
  "edit src/cards/renaissance/spices.rs 's/add_coffers\(f\.player, 2\)/add_coffers(f.player, 1)/'" \
  "selfcheck::coffers::"
expect silk_merchant_pays_the_turn_player "test result: FAILED" \
  "edit src/cards/renaissance/silk_merchant.rs 's/let mut p = h\.plan\(\);\n    p\.add_coffers\(f\.player/let turn = h.state().turn_player();\n    let mut p = h.plan();\n    p.add_coffers(turn/'" \
  "selfcheck::coffers::"
expect recruiter_gives_one_villager "test result: FAILED" \
  "edit src/cards/renaissance/recruiter.rs 's/add_villagers\(self\.owner, coins\)/add_villagers(self.owner, 1)/'" \
  "selfcheck::coffers::"
expect sculptor_gains_to_the_discard_pile "test result: FAILED" \
  "edit src/cards/renaissance/sculptor.rs 's/GainTo::Hand\)/GainTo::Discard)/'" \
  "selfcheck::coffers::"
expect villain_takes_a_card_of_one_coin "test result: FAILED" \
  "edit src/cards/renaissance/villain.rs 's/s\.cost_of\(card\)\.coins >= 2/s.cost_of(card).coins >= 1/'" \
  "selfcheck::coffers::"
expect villain_attacks_a_hand_of_four "test result: FAILED" \
  "edit src/cards/renaissance/villain.rs 's/h\.hand_size\(victim\) < 5/h.hand_size(victim) < 4/'" \
  "selfcheck::coffers::"
expect priest_counts_its_own_trash "test result: FAILED" \
  "edit src/cards/renaissance/priest.rs 's/(p\.ask\(TrashOne \{ owner: me\.owner\(\) \}\);)\n    (p\.then\(Listen \{ owner: me\.owner\(\) \}\);)/\$2\n    \$1/'" \
  "selfcheck::coffers::"
expect priest_pays_three_for_a_later_trash "test result: FAILED" \
  "edit src/cards/renaissance/priest.rs 's/h\.plan\(\)\.add_coins\(2\)/h.plan().add_coins(3)/'" \
  "selfcheck::villages::"

# Where the units joined on 2026-12-25 meet.
expect a_card_the_lodge_moved_still_waits_for_its_question "test result: FAILED" \
  "edit src/selfcheck/moved_b.rs 's/\(id::TRAPPERS_LODGE, 1\),/return,/'" \
  "two_gains_of_one_name_are_asked_about_apart"
expect a_card_the_lodge_takes_out_of_the_hand_is_missed "test result: FAILED" \
  "edit src/selfcheck/beside.rs 's/=> about\(id::TRAPPERS_LODGE, Verb::TakeMoved\)/=> None/'" \
  "trappers_lodge_takes_a_card_out_of_the_hand_of_a_way"
expect a_question_in_clean_up_ends_it_for_the_card_token "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/ \&\& !before\.stack\.as_slice\(\)\.iter\(\)\.any\(to_discard\)/ \&\& { _ = to_discard; true }/'" \
  "a_kept_hand_is_drawn_beside_with_the_minus_card_token"
expect a_way_is_not_told_of_gallerias_buy "test result: FAILED" \
  "edit src/selfcheck.rs 's/due\.has\[4\] \+= u16::from\(buys\);/_ = (due, buys);/'" \
  "galleria_hears_the_copy_of_a_way"
expect a_second_play_in_the_step_is_counted_to_the_one_replaced "test result: FAILED" \
  "edit src/selfcheck/lasting.rs 's/answered \&\& !again \&\& c ==/answered \&\& { _ = again; true } \&\& c ==/'" \
  "an_enchantress_takes_one_play_of_a_practice"
expect an_empty_buy_phase_ends_a_soothsayers_play "test result: FAILED" \
  "edit src/selfcheck/names.rs 's/ \&\& named\.is_some\(\) \{/ {/'" \
  "a_draw_for_a_curse_comes_after_trappers_lodge_is_declined"
expect scrap_forgets_a_priest "test result: FAILED" \
  "edit src/selfcheck.rs 's/priests_paid\(\&before, s, \&log\)/priests_paid(\&before, s, \&[])/'" \
  "priest_pays_for_the_trash_of_a_scrap"
expect a_replaced_play_told_to_the_token_record "test result: FAILED" \
  "edit src/selfcheck/tokens.rs 's/if other != Some\(i\) \{/if other != Some(i) \|\| true {/'" \
  "a_play_enchantress_replaced_leaves_the_other_player_s_card_token"
expect a_rice_broker_record_without_a_priest "test result: FAILED" \
  "edit src/selfcheck/tallies.rs 's/priests_paid\(before, s, log\)/priests_paid(before, s, \&[])/'" \
  "priest_pays_for_the_trash_of_a_rice_broker"
expect a_sir_vander_s_gold_left_out_of_what_a_hand_draws "test result: FAILED" \
  "edit src/selfcheck.rs 's/id::SIR_VANDER => Some\(Act::ToDiscard/id::SIR_VANDER if false => Some(Act::ToDiscard/'" \
  "a_sir_vander_trashed_as_a_turn_starts_leaves_a_gold_to_draw"

if [[ $list == yes ]]; then
  exit 0
fi

if [[ $sharded == yes ]]; then
  echo "check_mutations: shard $shard_k/$shard_n runs ${#names[@]} of $total mutations"
fi
# A run that checks nothing must not pass: a CI job on an empty shard would be green for no work.
if ((${#names[@]} == 0)); then
  echo "check_mutations: nothing to check (shard $shard_k/$shard_n of $total mutations holds none)" >&2
  exit 2
fi

cores=$(getconf _NPROCESSORS_ONLN)
threads=${CHECK_THREADS:-$((cores < 12 ? cores : 12))}
((threads > 12)) && threads=12
workers=${MUTATION_JOBS:-$((threads < 6 ? threads : 6))}
((workers > threads)) && workers=$threads
jobs=$((threads / workers))
echo "check_mutations: $workers workers x $jobs cargo jobs = $((workers * jobs)) threads (CHECK_THREADS $threads)"
for ((w = 0; w < workers; w++)); do
  (
    export CARGO_TARGET_DIR="$targets/$w" CARGO_BUILD_JOBS=$jobs
    # One path for all of the worker's builds, so that rustc's incremental state carries over.
    # Incremental builds are asked for because CI turns them off. Debug info and the link-time
    # optimisation between codegen units cost more time than the tests save; debug assertions and
    # overflow checks stay as the profiles set them.
    export CARGO_INCREMENTAL=1 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_LTO=off
    # The clean pass runs many tests at once: no more threads than the worker's share.
    export RUST_TEST_THREADS=$jobs
    tree="$work/.worker-$w/engine"
    mkdir -p "$tree"
    cp -R "$clean/engine/." "$tree/"
    ln -s "$data" "$work/.worker-$w/data"
    mine=()
    for ((i = w; i < ${#names[@]}; i += workers)); do
      mine+=("$i")
    done
    ((${#mine[@]})) || exit 0
    all_filters=""
    for i in "${mine[@]}"; do
      all_filters+=" ${filters[$i]}"
    done
    clean_pass "before the first mutation" "$all_filters" "${mine[@]}"
    for i in "${mine[@]}"; do
      check "$i"
    done
    start=$SECONDS
    rm -rf "$tree/src"
    cp -R "$clean/engine/src" "$tree/src"
    quickest=$(for i in "${mine[@]}"; do
      if [[ -n ${filters[$i]} && -e "$work/${names[$i]}.seconds" ]]; then
        echo "$(cat "$work/${names[$i]}.seconds") $i"
      fi
    done | sort -n | awk 'NR == 1 { print $2 }')
    clean_pass "after the last mutation" "${quickest:+${filters[$quickest]}}" "${mine[@]}"
    echo $((SECONDS - start)) >"$work/.worker-$w/verified"
  ) &
done
wait
mutations=${#names[@]}
# A worker that stopped early leaves verdicts that the second clean pass never confirmed.
for ((i = 0; i < mutations; i++)); do
  [[ -e "$work/.worker-$((i % workers))/verified" ]] ||
    echo "FAIL ${names[i]}: its worker stopped before the clean pass after the last mutation" >"$work/${names[i]}.result"
done
for name in "${names[@]}"; do
  if [[ -e "$work/$name.result" ]]; then
    cat "$work/$name.result"
  else
    echo "FAIL $name: no result"
  fi
  grep -q '^ok ' "$work/$name.result" 2>/dev/null || failures=$((failures + 1))
done
echo "mutations: $((mutations - failures)) of $mutations rejected for the stated reason ($workers workers)"
# The seconds each mutation took (whole seconds, as its worker saw them): a measure, not a verdict.
for ((i = 0; i < ${#names[@]}; i++)); do
  [[ -e "$work/${names[i]}.seconds" ]] && echo "seconds ${indexes[i]} ${names[i]}: $(cat "$work/${names[i]}.seconds")"
done
for ((w = 0; w < workers; w++)); do
  [[ -e "$work/.worker-$w/verified" ]] &&
    echo "seconds of the clean pass after the last mutation, worker $w: $(cat "$work/.worker-$w/verified")"
done

# Two effects written in one hook in an order the engine would run differently cannot be
# written: steps run in the order the hook wrote them, by construction. The unit test
# frame::tests::plan_runs_in_written_order checks the one place that turns a plan into stack order.
if [[ $unit_tests == no ]]; then
  echo "unit tests: skipped, the caller ran them"
  exit "$failures"
fi
tests_out=$(CARGO_BUILD_JOBS=$threads cargo test --quiet --locked --lib 2>&1 || true)
passed=$(grep -Eo '[0-9]+ passed' <<<"$tests_out" | head -1 | cut -d' ' -f1)
if grep -q 'test result: ok' <<<"$tests_out"; then
  echo "unit tests: ${passed:-0} passed"
else
  echo "FAIL unit tests"
  tail -20 <<<"$tests_out"
  failures=$((failures + 1))
fi

exit "$failures"
