#!/usr/bin/env bash
# Applies one card-author mistake at a time to a copy of the crate and requires the build to
# reject it with the expected error, then runs the crate's unit tests. Prints the number of
# mutations and the number of unit tests separately. Each copy sits next to a link to the
# repository's data/, which build.rs reads. The copies are checked by workers, each with its own
# target directory and CARGO_BUILD_JOBS jobs; workers x jobs stays at or under CHECK_THREADS
# (default min(12, cores), never above 12: the limit for checks on a shared machine). The
# workers are min(CHECK_THREADS, 6) (MUTATION_JOBS overrides, at most CHECK_THREADS); the results
# print in the order below. Exit status: the number of mutations that compiled, plus one if the
# unit tests failed. Two mutations with one name stop the script with status 64 before anything
# runs. With --no-unit-tests, a caller that has run the unit tests itself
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
if [[ $list == no ]]; then
  rm -rf "$work"
  mkdir -p "$work"
  trap 'rm -rf "$work"' EXIT
fi
targets="$crate/target/mutations"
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
  mkdir -p "$dir/engine"
  cp -R Cargo.toml Cargo.lock build.rs src "$dir/engine/"
  ln -s "$data" "$dir/data"
  (cd "$dir/engine" && eval "$edit")
  if diff -rq src "$dir/engine/src" >/dev/null; then
    echo "FAIL $name: the edit changed nothing" >"$dir.result"
  fi
}

check() {
  local name=${names[$1]} pattern=${patterns[$1]} filter=${filters[$1]}
  local dir="$work/$name" out start=$SECONDS
  [[ -e "$dir.result" ]] && return
  if [[ -n $filter ]]; then
    # shellcheck disable=SC2086 # the filters are separate words
    out=$(cd "$dir/engine" && cargo test --quiet --locked --lib -- $filter 2>&1 || true)
  else
    # --keep-going: every unit (the library, its test build, the other targets) is checked
    # whatever the number of jobs, so the output does not depend on which unit failed first.
    out=$(cd "$dir/engine" && cargo check --quiet --locked --keep-going --all-targets 2>&1 || true)
  fi
  if grep -qF -- "$pattern" <<<"$out"; then
    echo "ok   $name: rejected with $pattern" >"$dir.result"
  else
    { echo "FAIL $name: expected $pattern"; head -20 <<<"$out"; } >"$dir.result"
  fi
  echo $((SECONDS - start)) >"$dir.seconds"
}

# shellcheck disable=SC2329 # called through eval in expect
edit() {
  perl -0pi -e "$2" "$1"
}

expect one_window_for_the_cards_trashed_at_once "test result: FAILED" \
  "edit src/turn.rs 's/for _ in 0\.\.n \{\n(\s+)left -= 1;/for _ in 0..1 {\n\$1left -= u16::from(n);/'" \
  "every_card_moves_first_then_each_has_its_own_window selfcheck_runs_clean_with_tomb_and_pooka"
expect tomb_s_windows_missing_from_the_stack_bound "test result: FAILED" \
  "edit src/setup.rs 's/r\.trashes - 1 \+ fires/fires/'" \
  "tomb_and_pooka_bounds_and_the_kingdoms_setup_refuses"

# The cards with a trigger of their own, the Reactions that leave the hand, and the calls after an
# Action that left play (pool 44).
expect own_trigger_for_the_turn_player "test result: FAILED" \
  "edit src/turn.rs 's/let fired = w\.fired\(s, src, None\);\n(\s+)steps\.own_fired/let fired = Fired { player: s.turn.player, ..w.fired(s, src, None) };\n\$1steps.own_fired/'" \
  "gained_from_a_possessed_turn_it_draws both_ports_of_a_possessed_turn"
expect own_trigger_twice_for_one_move "test result: FAILED" \
  "edit src/turn.rs 's/m\.own &= j != top;/m.own \&= true;/'" \
  "gained_to_the_hand_it_acts_once each_rats_trashed_draws_one_card"
expect own_triggers_of_one_move_not_offered_together "test result: FAILED" \
  "edit src/turn.rs 's/more: left > 0 \}/more: false }/'" \
  "act_in_either_order with_a_hunting_grounds_trashed_beside_it_both_gain"
expect second_market_square_not_offered "test result: FAILED" \
  "edit src/turn.rs 's/Live::HandDiscard => s\.count/Live::HandDiscard => self.unused(k) \&\& s.count/' && edit src/card.rs 's/Live::Tavern \| Live::HandDiscard\)/Live::Tavern)/'" \
  "two_answer_one_trash two_answer_one_attack"
expect carriage_offered_after_a_card_that_left_play "test result: FAILED" \
  "edit src/cards/adventures/royal_carriage.rs 's/f\.play\.is_some_and\(PlayId::in_play\)/f.play.is_some()/'" \
  "it_is_called_after_an_action_that_left_play no_call_after_a_card_that_left_play"
expect trigger_record_blind_to_the_fires "test result: FAILED" \
  "edit src/selfcheck/triggers.rs 's/fired\.own_fired != self\.due/false/'" \
  "the_trigger_record_reports_each_difference"
expect event_of_a_window_not_read "test result: FAILED" \
  "edit src/obscheck.rs 's/if decision\.is_some\(\) => Some\(\(w\.when, w\.player\)\)/if decision.is_some() \&\& w.player == viewer => Some((w.when, w.player))/'" \
  "the_event_a_window_asks_about_is_read"
expect rats_trashes_a_rats "test result: FAILED" \
  "edit src/cards/dark_ages/rats.rs 's/s\.id\(card\) != id::RATS/s.id(card) != id::CURSE/'" \
  "rats_brings_a_rats_and_trashes_a_card_that_is_not_one"
expect sentry_decides_a_card_it_did_not_look_at "test result: FAILED" \
  "edit src/cards/dominion/sentry.rs 's/self\.i == 0 \|\| /self.i < 2 || /'" \
  "a_rats_trashed_from_the_deck_draws_a_card_looked_at"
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
    for ((i = w; i < ${#names[@]}; i += workers)); do
      check "$i"
    done
  ) &
done
wait
mutations=${#names[@]}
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
