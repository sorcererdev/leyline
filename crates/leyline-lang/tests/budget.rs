use std::time::{Duration, Instant};

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Budget, OverBudget, Ready, analyze, analyze_within};

fn lang(name: &str) -> &'static Ready {
    testing::ready(name)
}

/// `prefix`, then `unit` repeated until the whole is at least `bytes` long, then `suffix`.
fn repeated(prefix: &str, unit: &str, bytes: usize, suffix: &str) -> Vec<u8> {
    let mut s = String::from(prefix);
    while s.len() < bytes {
        s.push_str(unit);
    }
    s.push_str(suffix);
    s.into_bytes()
}

/// Runs `analyze_within` and returns its result and how long it took.
fn timed(lang: &Ready, source: &[u8], budget: Budget) -> (Result<(), OverBudget>, Duration) {
    let start = Instant::now();
    let result = analyze_within(lang, source, budget).map(|_| ());
    (result, start.elapsed())
}

#[test]
fn an_unlimited_budget_matches_analyze() {
    let mut src = String::new();
    for i in 0..10 {
        src.push_str(&format!(
            "def f{i}(a, b):\n    x = a + b\n    return x * {i}\n\n"
        ));
    }
    assert_eq!(src.lines().count(), 40);
    let py = lang("python");
    assert_eq!(
        analyze_within(py, src.as_bytes(), Budget::unlimited()),
        Ok(analyze(py, src.as_bytes()))
    );
}

#[test]
fn an_exhausted_budget_stops_at_once() {
    let src = repeated(
        "",
        "def f(a, b):\n    return [a, b, {a: b}]\n\n",
        200_000,
        "",
    );
    let (result, took) = timed(lang("python"), &src, Budget::seconds(0.0));
    assert_eq!(result, Err(OverBudget));
    assert!(took < Duration::from_secs(2), "took {took:?}");
}

#[test]
fn a_hostile_python_file_is_stopped() {
    let src = repeated("x = ", "(", 300_000, "");
    let (result, took) = timed(lang("python"), &src, Budget::seconds(1.0));
    assert_eq!(result, Err(OverBudget));
    assert!(took < Duration::from_secs(10), "took {took:?}");
    println!("stopped after {took:?}");
}

#[test]
fn a_hostile_haskell_file_is_stopped() {
    let src = repeated("f = ", "do ", 300_000, "x");
    let (result, took) = timed(lang("haskell"), &src, Budget::seconds(1.0));
    assert_eq!(result, Err(OverBudget));
    assert!(took < Duration::from_secs(10), "took {took:?}");
    println!("stopped after {took:?}");
}

#[test]
fn a_restarted_budget_has_the_same_duration_from_now() {
    assert!(!Budget::unlimited().restarted().exceeded());
    assert!(Budget::seconds(0.0).restarted().exceeded());
    assert!(!Budget::seconds(f64::INFINITY).restarted().exceeded());
    // A budget whose deadline has passed is fresh again once restarted.
    let budget = Budget::seconds(0.05);
    while !budget.exceeded() {
        std::hint::spin_loop();
    }
    let restarted = budget.restarted();
    assert!(!restarted.exceeded());
    assert!(budget.exceeded());
}
