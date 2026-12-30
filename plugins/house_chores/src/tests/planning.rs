use crate::planner::{Ask, Job, Slot, Who, next_turn, plan};
use crate::time::{plus, read_day};
use chrono::NaiveDate;
use std::collections::HashSet;

const A: i64 = 1;
const B: i64 = 2;

fn today() -> NaiveDate {
    read_day("2026-12-30").unwrap()
}

fn people() -> Vec<Who> {
    vec![Who { id: A, points: [4, 4, 4, 4, 4, 6, 0] }, Who { id: B, points: [2, 2, 2, 2, 2, 4, 4] }]
}

fn job(id: i64, period: i64, effort: i64, ago: i64) -> Job {
    Job { id, effort, period: Some(period), last: Some(plus(today(), -ago)), able: vec![A, B], ..Job::default() }
}

fn jobs() -> Vec<Job> {
    vec![
        job(1, 1, 1, 1),
        job(2, 2, 1, 2),
        job(3, 7, 3, 9),
        Job { able: vec![B], ..job(4, 7, 2, 7) },
        Job { turn: Some(A), ..job(5, 1, 1, 1) },
        Job { weekdays: Some(vec![5]), ..job(6, 7, 2, 3) },
        Job { period: None, last: None, due: Some(plus(today(), 2)), ..job(7, 1, 2, 0) },
        Job { able: vec![A], must: true, ..job(8, 7, 3, 4) },
    ]
}

struct Case {
    people: Vec<Who>,
    jobs: Vec<Job>,
    fixed: Vec<Slot>,
    skips: HashSet<(i64, NaiveDate)>,
}

impl Case {
    fn new(people: Vec<Who>, jobs: Vec<Job>) -> Self {
        Case { people, jobs, fixed: vec![], skips: HashSet::new() }
    }

    fn slots(&self, from: i64, only: Option<i64>) -> Vec<Slot> {
        plan(&Ask { today: today(), from: plus(today(), from), only, people: &self.people, jobs: &self.jobs, fixed: &self.fixed, done: &[], skips: &self.skips })
    }

    /// "3A 4B" for each day.
    fn week(&self) -> Vec<String> {
        let all: Vec<Slot> = self.fixed.iter().copied().chain(self.slots(0, None)).collect();
        let name = |s: &Slot| format!("{}{}", s.task, if s.member == A { "A" } else { "B" });
        (0..7).map(|n| all.iter().filter(|s| s.day == plus(today(), n)).map(name).collect::<Vec<_>>().join(" ")).collect()
    }
}

#[test]
fn plans_the_week_of_the_spec() {
    assert_eq!(Case::new(people(), jobs()).week(), ["3A 4B 1A", "5A 2B 1B", "7A 1B 5B", "8A 1B 2A 5A 6B", "1B 5B", "1A 2A 5A", "1A 5B"]);
}

#[test]
fn a_must_goes_in_even_on_days_off() {
    let free = jobs().into_iter().map(|j| Job { able: vec![A], turn: j.turn.map(|_| A), ..j }).collect();
    assert_eq!(Case::new(vec![Who { id: A, points: [0; 7] }], free).week(), ["", "", "", "8A", "", "", ""]);
}

#[test]
fn a_heavy_task_finds_an_empty_day() {
    let two = Case::new(vec![Who { id: A, points: [2; 7] }], vec![Job { able: vec![A], ..job(1, 7, 3, 9) }, Job { able: vec![A], ..job(2, 1, 1, 1) }]);
    assert_eq!(two.week(), ["1A", "2A", "2A", "2A", "2A", "2A", "2A"]);
}

#[test]
fn a_pin_stays_and_the_rest_makes_room() {
    let mut c = Case::new(people(), jobs());
    c.fixed.push(Slot { task: 3, member: B, day: today() });
    let week = c.week();
    assert_eq!(week[0], "3B 1A 2A 5A");
    assert!(week[1].contains("4B"), "{week:?}");
}

#[test]
fn nothing_to_plan_is_not_an_error() {
    assert!(Case::new(people(), vec![]).week().iter().all(String::is_empty));
    assert!(Case::new(vec![], jobs()).week().iter().all(String::is_empty));
}

#[test]
fn leaves_out_what_rests_waits_or_was_taken_off() {
    let base = || Job { able: vec![A], ..job(1, 1, 1, 1) };
    let week = |j: Job| Case::new(people(), vec![j]).week().iter().filter(|d| !d.is_empty()).count();
    // Off on Sunday.
    assert_eq!(week(base()), 6);
    assert_eq!(week(Job { waiting: true, ..base() }), 0);
    assert_eq!(week(Job { months: Some(vec![12]), ..base() }), 2);
    let mut c = Case::new(people(), vec![base()]);
    c.skips.insert((1, today()));
    assert_eq!(c.week()[..2], ["", "1A"]);
}

#[test]
fn a_pin_on_a_later_day_takes_care_of_this_time() {
    let mut c = Case::new(people(), vec![job(3, 7, 3, 9), job(1, 1, 1, 1)]);
    c.fixed.push(Slot { task: 3, member: A, day: plus(today(), 2) });
    c.fixed.push(Slot { task: 1, member: A, day: plus(today(), 2) });
    let week = c.week();
    assert!(!week[0].contains('3') && !week[1].contains('3') && !week[3].contains('3'), "{week:?}");
    assert!(week[0].contains('1') && week[1].contains('1'), "{week:?}");
}

#[test]
fn before_the_first_free_day_only_the_named_task_is_added() {
    let c = Case::new(people(), jobs());
    assert!(c.slots(1, None).iter().all(|s| s.day > today()));
    let today: Vec<i64> = c.slots(1, Some(3)).iter().filter(|s| s.day == today()).map(|s| s.task).collect();
    assert_eq!(today, [3]);
}

#[test]
fn turns_go_round_in_the_order_people_were_made() {
    let able = [1, 3, 4];
    assert_eq!([next_turn(&able, 1, 1), next_turn(&able, 4, 4), next_turn(&able, 3, 1)], [Some(3), Some(1), Some(4)]);
    // Somebody who is not among them did it: the one after the turn.
    assert_eq!((next_turn(&able, 9, 1), next_turn(&[2], 2, 2), next_turn(&[], 1, 1)), (Some(3), Some(2), None));
}
