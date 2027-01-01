//! The page's script, run under `node` with stand-ins for the browser
//! (`tests/page_script.js`): it runs on every page, and what it shows and lights agrees
//! with the description it carries.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::{
    SHOP, def, empty_sources, input, item, module, numbered, one_file, placed, shop, sources, user,
    whole, with_sources,
};
use serde_json::Value;
use sorcerer_leyline_city::domain::layout::{Line, Lines};
use sorcerer_leyline_city::{Folder, Input, Reach, ReachLanguage, User, describe, page};

const HARNESS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page_script.js");

/// Whether `node` runs; when it does not, says why and the test returns, unless
/// `LEYLINE_REQUIRE_TOOLS` is set.
fn node_available() -> bool {
    let ok = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        assert!(
            std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
            "node is not on the PATH and LEYLINE_REQUIRE_TOOLS is set"
        );
        eprintln!("notice: node is not on the PATH; skipping the test of the page's script");
    }
    ok
}

/// The harness's report on `page`, given on standard input.
fn run(label: &str, page: &str) -> Value {
    harness(label, None, page)
}

/// The harness's report on `input`, given on standard input, with `step` as its argument
/// when there is one.
fn harness(label: &str, step: Option<&str>, input: &str) -> Value {
    let mut child = Command::new("node")
        .arg(HARNESS)
        .args(step)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{label}: the harness could not report: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{label}: the report is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {value}"))
        .iter()
        .map(|v| {
            v.as_str()
                .unwrap_or_else(|| panic!("not text: {v}"))
                .to_string()
        })
        .collect()
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list.dedup();
    list
}

const LEVELS: [&str; 4] = ["blocks", "buildings", "file names", "definition names"];

/// The counts `drawn()` must give at `level` when every thing is in view.
fn check_drawn(label: &str, what: &str, drawn: &Value, description: &Value) {
    let blocks = description["blocks"].as_array().unwrap().len() as u64;
    let buildings = description["buildings"].as_array().unwrap().len() as u64;
    assert_eq!(drawn["blocks"], blocks, "{label}: {what}: {drawn}");
    let expected = if drawn["level"] == "blocks" {
        0
    } else {
        buildings
    };
    assert_eq!(drawn["buildings"], expected, "{label}: {what}: {drawn}");
}

/// A revision of 40 hexadecimal characters by its first 12; any other name whole.
fn short(name: &str) -> &str {
    if name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
        &name[..12]
    } else {
        name
    }
}

/// The heading and the tab's title are the two names as they were given, shortened.
fn check_head(label: &str, boot: &Value, d: &Value) {
    let from = d["from_given"].as_str().unwrap();
    let to = d["to_given"].as_str().unwrap();
    let title = format!("{} .. {}", short(from), short(to));
    assert_eq!(boot["title"], title, "{label}");
    assert_eq!(boot["document_title"], title, "{label}");
}

/// The notes are the description's, one to an item, and their heading shows only over
/// at least one.
fn check_notes(label: &str, boot: &Value, d: &Value) {
    assert_eq!(boot["notes"], d["notes"], "{label}");
    let none = d["notes"].as_array().unwrap().is_empty();
    assert_eq!(boot["notes_title_hidden"], none, "{label}: {boot}");
}

/// The part of `path` after its last `/`.
fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

/// Every name drawn at the far view is a district's or a block's, whole or shortened: a
/// start of at least three characters followed by the page's ellipsis.
fn check_far_names(label: &str, levels: &Value, d: &Value) {
    let names: Vec<&str> = d["districts"]
        .as_array()
        .unwrap()
        .iter()
        .chain(d["blocks"].as_array().unwrap())
        .map(|t| last_part(t["path"].as_str().unwrap()))
        .collect();
    let fits = |text: &str| {
        names.iter().any(|name| {
            if text == *name {
                return true;
            }
            text.strip_suffix('\u{2026}').is_some_and(|start| {
                start.chars().count() >= 3 && name.starts_with(start) && start != *name
            })
        })
    };
    for entry in levels.as_array().unwrap() {
        if entry["drawn"]["level"] != "blocks" {
            continue;
        }
        for text in strings(&entry["texts"]) {
            assert!(fits(&text), "{label}: drawn at the far view: {text:?}");
        }
    }
}

/// After each click on the map, a move to the same point names what the click chose, and
/// nothing when it chose nothing; leaving the canvas hides the name.
fn check_hover(label: &str, list: &[Value], d: &Value) {
    let block_path = |address: &str| {
        d["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["address"] == address)
            .map(|b| b["path"].as_str().unwrap().to_string())
    };
    for click in list {
        let hover = &click["hover"];
        match click["map_click"].as_str() {
            Some(address) => {
                assert_eq!(hover["hidden"], false, "{label}: {click}");
                let expected = block_path(address).unwrap_or_else(|| address.to_string());
                assert_eq!(hover["text"], expected, "{label}: {click}");
            }
            None => assert_eq!(hover["hidden"], true, "{label}: {click}"),
        }
        assert_eq!(click["hover_hidden_after_leave"], true, "{label}: {click}");
    }
}

/// The label shows over a thing and goes after a drag, a wheel, the fit button and a
/// move over empty ground; a touch shows none.
fn check_hover_goes(label: &str, record: &Value, d: &Value) {
    let names: Vec<&str> = d["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["path"].as_str().unwrap())
        .chain(
            d["buildings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["address"].as_str().unwrap()),
        )
        .collect();
    if d["blocks"].as_array().unwrap().is_empty() {
        assert!(record["over"].is_null(), "{label}: {record}");
        return;
    }
    for shown in ["over", "before_wheel", "before_fit", "before_nothing"] {
        let hover = &record[shown];
        assert_eq!(hover["hidden"], false, "{label}: {shown}: {record}");
        let text = hover["text"].as_str().unwrap();
        assert!(names.contains(&text), "{label}: {shown}: {record}");
    }
    for hidden in [
        "after_drag",
        "after_wheel",
        "after_fit",
        "over_nothing",
        "touch",
    ] {
        assert_eq!(
            record[hidden]["hidden"], true,
            "{label}: {hidden}: {record}"
        );
    }
}

/// The label of call 7: what the panel says of a thing that has no code.
const NO_CODE: &str = "Code is on this page only for definitions that changed.";

/// The index in `changes` of the item a present thing at `address` is drawn for, as the
/// page finds it: the first item at its address, but for a removal drawn as an outline.
fn item_of(address: &str, d: &Value) -> Option<usize> {
    let outline = d["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .chain(d["buildings"].as_array().unwrap())
        .any(|t| t["drawn"] == "removed" && t["address"] == address);
    d["changes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c["address"] == address && !(c["change"] == "removed" && outline))
}

/// The rows the panel shows of `entry`: each line outside a fold as its number (`b`,
/// else `a`), its sign and its text, and one row for each fold, closed when `open` is
/// false. With each, the class it is shown with.
fn rows_of(entry: &Value, open: bool) -> (Vec<Value>, Vec<String>) {
    let lines = entry["lines"].as_array().unwrap();
    let folds: Vec<(usize, usize)> = entry["folds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f[0].as_u64().unwrap() as usize,
                f[1].as_u64().unwrap() as usize,
            )
        })
        .collect();
    let (mut rows, mut classes) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < lines.len() {
        if let Some(&(_, after)) = folds.iter().find(|(first, _)| !open && *first == i) {
            rows.push(serde_json::json!([
                "fold",
                format!("{} lines not shown", after - i)
            ]));
            classes.push("fold".to_string());
            i = after;
            continue;
        }
        let line = &lines[i];
        let no = line["b"]
            .as_u64()
            .or(line["a"].as_u64())
            .unwrap()
            .to_string();
        let (sign, class) = match line["mark"].as_str() {
            Some("added") => ("+", "row added"),
            Some("removed") => ("-", "row removed"),
            _ => ("", "row"),
        };
        rows.push(serde_json::json!([no, sign, line["text"]]));
        classes.push(class.to_string());
        i += 1;
    }
    (rows, classes)
}

/// How many digits the largest number of `entry` shown has (`b`, else `a`), as the page
/// sets it on the code's box.
fn digits_of(entry: &Value) -> String {
    let most = entry["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["b"].as_u64().or(line["a"].as_u64()).unwrap())
        .max()
        .unwrap_or(0);
    most.to_string().len().to_string()
}

/// Each present thing with an item shows the code of its item, its folds closed; one
/// without shows the label of call 7; a description with no code shows neither. A fold
/// clicked opens every fold of its definition, and they are closed when it is chosen again.
fn check_code(label: &str, report: &Value, d: &Value) {
    let code = d.get("code").and_then(Value::as_array);
    for s in report["select"]["selects"].as_array().unwrap() {
        let address = s["address"].as_str().unwrap();
        let entry = code.and_then(|code| item_of(address, d).map(|i| &code[i]));
        match (code, entry) {
            (Some(_), Some(entry)) => {
                let (rows, classes) = rows_of(entry, false);
                assert_eq!(s["code"], Value::from(rows), "{label}: {address}");
                assert_eq!(
                    s["code_classes"],
                    Value::from(classes),
                    "{label}: {address}"
                );
                assert!(s["no_code"].is_null(), "{label}: {s}");
                // Code of four rows or more may shrink to its floor; shorter code never does.
                let long = s["code"].as_array().unwrap().len() >= 4;
                assert_eq!(s["code_long"], long, "{label}: {s}");
                assert_eq!(s["code_digits"], digits_of(entry), "{label}: {s}");
            }
            (Some(_), None) => {
                assert!(s["code"].is_null(), "{label}: {s}");
                assert_eq!(s["no_code"], NO_CODE, "{label}: {s}");
            }
            (None, _) => {
                assert!(s["code"].is_null(), "{label}: {s}");
                assert!(s["no_code"].is_null(), "{label}: {s}");
            }
        }
    }
    let unfold = &report["unfold"];
    if unfold.is_null() {
        return;
    }
    let address = unfold["address"].as_str().unwrap();
    let entry = &code.unwrap()[item_of(address, d).unwrap()];
    assert_eq!(
        unfold["before"],
        Value::from(rows_of(entry, false).0),
        "{label}"
    );
    assert_eq!(
        unfold["after"],
        Value::from(rows_of(entry, true).0),
        "{label}"
    );
    assert_eq!(unfold["again"], unfold["before"], "{label}: chosen again");
    assert_eq!(
        unfold["focus_on_code"], true,
        "{label}: focus after the fold"
    );
}

/// Call 7: the title of the users of a cause.
const USERS_TITLE: &str = "used directly by";

/// Each present cause shows its direct users drawn as a list, in the description's order,
/// the count of those not drawn, and `reaches N` only when N is over 0; a thing that is
/// no cause, or a page without a reach, shows none of it. A user chosen from the list
/// shows the way back, back shows the cause again, and another choice forgets the way.
fn check_users(label: &str, report: &Value, d: &Value) {
    let causes = d["reach"]["causes"].as_array().cloned().unwrap_or_default();
    for s in report["select"]["selects"].as_array().unwrap() {
        let address = s["address"].as_str().unwrap();
        let cause = causes.iter().find(|c| c["cause"] == address);
        let direct = cause.map(|c| strings(&c["direct"])).unwrap_or_default();
        let elsewhere = cause.map_or(0, |c| c["direct_elsewhere"].as_u64().unwrap());
        let reaches = cause.map_or(0, |c| c["definitions"].as_array().unwrap().len());
        let list = match direct.is_empty() {
            true => Value::Null,
            false => Value::from(direct.clone()),
        };
        assert_eq!(s["users"], list, "{label}: {s}");
        let title = match direct.is_empty() && elsewhere == 0 {
            true => Value::Null,
            false => Value::from(USERS_TITLE),
        };
        assert_eq!(s["users_title"], title, "{label}: {s}");
        let count = match elsewhere {
            0 => Value::Null,
            1 => Value::from("1 more is not drawn"),
            n => Value::from(format!("{n} more are not drawn")),
        };
        assert_eq!(s["users_elsewhere"], count, "{label}: {s}");
        let lines: Vec<String> = strings(&s["selection"])
            .into_iter()
            .filter(|line| line.starts_with("reaches "))
            .collect();
        let expected: Vec<String> = match reaches {
            0 => Vec::new(),
            n => vec![format!("reaches {n}")],
        };
        assert_eq!(lines, expected, "{label}: {s}");
    }
    let users = &report["users"];
    let first = causes
        .iter()
        .find(|c| !c["direct"].as_array().unwrap().is_empty());
    let Some(first) = first else {
        assert!(users.is_null(), "{label}: {users}");
        return;
    };
    assert_eq!(users["list"], first["direct"], "{label}: {users}");
    let way_back = format!("back to {}", first["cause"].as_str().unwrap());
    assert_eq!(
        users["to_user"]["selected"], first["direct"][0],
        "{label}: {users}"
    );
    assert_eq!(users["to_user"]["back"], way_back, "{label}: {users}");
    assert_eq!(users["to_user"]["ids"][0], "back", "{label}: {users}");
    // The focus goes where the choice leads: to the way back, then to the first user.
    assert_eq!(users["to_user"]["focus"], "#back", "{label}: {users}");
    let first_user = format!("button.user {}", first["direct"][0].as_str().unwrap());
    assert_eq!(users["back"]["focus"], first_user, "{label}: {users}");
    assert_eq!(
        users["back"]["selected"], first["cause"],
        "{label}: {users}"
    );
    for after in ["back", "after_list", "after_map"] {
        assert!(users[after]["back"].is_null(), "{label}: {after}: {users}");
    }
}

/// The panel's width at the start, its least, and the least the map keeps, in pixels.
const PANEL_START: i64 = 360;
const PANEL_LEAST: i64 = 280;
const MAP_LEAST: i64 = 240;

/// What the page says of a panel `width` pixels wide in a window whose bound is `most`.
fn panel_state(width: i64, most: i64) -> Value {
    serde_json::json!({
        "width": width,
        "style": format!("{width}px"),
        "now": width.to_string(),
        "min": PANEL_LEAST.to_string(),
        "max": most.to_string(),
    })
}

/// The handle on the panel's edge: a drag sets the width to the window's width less the
/// pointer's x, within the bounds, and hides the label at the pointer; the drag ends on
/// pointer up or cancel; the keys move it 16 pixels and leave the map's view where it was;
/// a double click puts back 360; a narrower window holds it within the bounds.
fn check_panel(label: &str, panel: &Value) {
    let window = panel["window"].as_i64().unwrap();
    let most = (window - MAP_LEAST).max(PANEL_LEAST);
    assert_eq!(
        panel["start"],
        panel_state(PANEL_START, most),
        "{label}: {panel}"
    );
    if !panel["hover_before"].is_null() {
        assert_eq!(panel["hover_before"], true, "{label}: {panel}");
    }
    assert_eq!(panel["down"]["hover_hidden"], true, "{label}: {panel}");
    assert_eq!(panel["down"]["resizing"], true, "{label}: {panel}");
    let mut widths = Vec::new();
    for drag in panel["drags"].as_array().unwrap() {
        let x = drag["x"].as_i64().unwrap();
        let width = (window - x).clamp(PANEL_LEAST, most);
        assert_eq!(drag["state"], panel_state(width, most), "{label}: {drag}");
        widths.push(width);
    }
    // Wider, narrower, and stopped at each bound.
    assert_eq!(widths, [500, 300, PANEL_LEAST, most], "{label}: {panel}");
    for (after, width) in [("after_up", most), ("after_cancel", 400)] {
        assert_eq!(
            panel[after]["state"],
            panel_state(width, most),
            "{label}: {after}: {panel}"
        );
        assert_eq!(panel[after]["resizing"], false, "{label}: {after}");
    }
    assert_eq!(
        panel["double_click"],
        panel_state(PANEL_START, most),
        "{label}"
    );
    let keys: Vec<Value> = [16, 0, -16]
        .iter()
        .zip(["ArrowLeft", "ArrowRight", "ArrowRight"])
        .map(|(step, key)| {
            serde_json::json!({
                "key": key,
                "default_prevented": true,
                "state": panel_state(PANEL_START + step, most),
            })
        })
        .collect();
    assert_eq!(panel["keys"], Value::from(keys), "{label}");
    // The thing chosen before the first drag is chosen still.
    assert_eq!(
        panel["view_before"]["selected"], panel["chosen"],
        "{label}: {panel}"
    );
    assert_eq!(
        panel["view_after"], panel["view_before"],
        "{label}: {panel}"
    );
    assert_eq!(
        panel["key_at_least"]["state"],
        panel_state(PANEL_LEAST, most),
        "{label}"
    );
    // 560 leaves the map 240 of the 360; 400 is too narrow for both; then back to 360.
    let windows = serde_json::json!([
        {"window": 560, "state": panel_state(320, 320)},
        {"window": 400, "state": panel_state(PANEL_LEAST, PANEL_LEAST)},
        {"window": window, "state": panel_state(PANEL_START, most)},
    ]);
    assert_eq!(panel["windows"], windows, "{label}");
}

/// Runs the page of `input` and checks what it showed against its description.
fn check(label: &str, input: &Input) {
    let description = describe(input);
    let text = page(&description);
    let d = serde_json::to_value(&description).unwrap();
    let report = run(label, &text);

    check_ran(label, &report);
    check_boot(label, &report, &d);
    check_panel_text(label, &report["boot"], &d);
    check_counts(label, &report, &d);
    check_levels(label, &report, &d);

    let causes = reach_causes(&d);
    let present = present_addresses(&d);
    check_selects(label, &report, &causes, &present);
    check_code(label, &report, &d);
    check_users(label, &report, &d);
    check_select_none(label, &report["select_none"], &d, &causes);
    check_list(label, &report, &d);
    check_escape(label, &report["escape"], &present);
    check_colours(label, &report);
    check_console(label, &report);
}

/// 1. It ran to the end.
fn check_ran(label: &str, report: &Value) {
    if report["ok"] != true {
        let error = &report["error"];
        panic!(
            "{label}: the script failed in {}: {}\n{}",
            error["step"],
            error["message"].as_str().unwrap_or("?"),
            error["stack"].as_str().unwrap_or("?")
        );
    }
}

/// 2. The hook and the canvas.
fn check_boot(label: &str, report: &Value, d: &Value) {
    let boot = &report["boot"];
    assert_eq!(boot["hook"], true, "{label}");
    assert_eq!(boot["version"], d["version"], "{label}");
    let ms = boot["first_draw_ms"].as_f64();
    assert!(ms.is_some_and(|ms| ms >= 0.0), "{label}: {boot}");
    assert!(
        boot["first_frame_calls"].as_u64().is_some_and(|n| n > 0),
        "{label}: {boot}"
    );
    assert_eq!(
        boot["canvas"],
        serde_json::json!({"width": 2400, "height": 1600}),
        "{label}"
    );
    assert_eq!(
        report["resize"]["canvas"],
        serde_json::json!({"width": 1800, "height": 1200}),
        "{label}"
    );
}

/// 3. The panel.
fn check_panel_text(label: &str, boot: &Value, d: &Value) {
    assert_eq!(boot["sentences"], d["sentences"], "{label}");
    let changes = d["changes"].as_array().unwrap();
    assert_eq!(
        boot["changes_title"],
        format!("changes: {}", changes.len()),
        "{label}"
    );
    let entries = boot["entries"].as_array().unwrap();
    assert_eq!(entries.len(), changes.len(), "{label}: {}", boot["entries"]);
    for (i, (entry, change)) in entries.iter().zip(changes).enumerate() {
        assert_eq!(entry["entry"], i.to_string(), "{label}");
        assert_eq!(entry["address"], change["address"], "{label}: entry {i}");
    }
    check_head(label, boot, d);
    check_notes(label, boot, d);
}

/// 4. The counts at fit.
fn check_counts(label: &str, report: &Value, d: &Value) {
    check_drawn(label, "at fit", &report["boot"]["at_fit"], d);
    check_drawn(label, "after fit", &report["levels"]["after_fit"], d);
}

/// 5. The levels: down to blocks, then up through every level, never back.
fn check_levels(label: &str, report: &Value, d: &Value) {
    let clicks = report["levels"]["levels"].as_array().unwrap();
    let rank = |v: &Value| {
        let name = v["drawn"]["level"].as_str().unwrap();
        LEVELS
            .iter()
            .position(|l| *l == name)
            .unwrap_or_else(|| panic!("{label}: no such level {name}"))
    };
    let first_in = clicks
        .iter()
        .position(|c| c["click"] == "zoom-in")
        .unwrap_or_else(|| panic!("{label}: never zoomed in"));
    assert!(first_in > 0, "{label}: never zoomed out");
    let out: Vec<usize> = clicks[..first_in].iter().map(rank).collect();
    assert!(
        out.windows(2).all(|w| w[0] >= w[1]),
        "{label}: zooming out came back: {out:?}"
    );
    // From where zooming out stopped, through every click in.
    let up: Vec<usize> = clicks[first_in - 1..].iter().map(rank).collect();
    assert!(
        clicks[first_in..].iter().all(|c| c["click"] == "zoom-in"),
        "{label}"
    );
    assert!(
        up.windows(2).all(|w| w[0] <= w[1]),
        "{label}: a level came back: {up:?}"
    );
    let mut seen = up.clone();
    seen.dedup();
    assert_eq!(seen, [0, 1, 2, 3], "{label}: the levels seen: {up:?}");
    check_far_names(label, &report["levels"]["levels"], d);
}

/// The causes of the reach and the definitions each one reaches; none without a reach.
type Causes = Vec<(String, Vec<String>)>;

/// The causes the description lists, in its order.
fn reach_causes(d: &Value) -> Causes {
    let reach = &d["reach"];
    if reach.is_null() {
        Vec::new()
    } else {
        reach["causes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["cause"].as_str().unwrap().to_string(),
                    strings(&c["definitions"]),
                )
            })
            .collect()
    }
}

/// The addresses of the things drawn present: blocks, then buildings.
fn present_addresses(d: &Value) -> Vec<String> {
    d["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .chain(d["buildings"].as_array().unwrap())
        .filter(|t| t["drawn"] == "present")
        .map(|t| t["address"].as_str().unwrap().to_string())
        .collect()
}

/// 6. Selecting each present thing.
fn check_selects(label: &str, report: &Value, causes: &Causes, present: &[String]) {
    let selects = report["select"]["selects"].as_array().unwrap();
    assert_eq!(
        selects.len(),
        present.len(),
        "{label}: {}",
        report["select"]
    );
    for (s, address) in selects.iter().zip(present) {
        assert_eq!(s["address"], *address, "{label}");
        assert_eq!(s["found"], true, "{label}: {s}");
        assert_eq!(s["selected"], *address, "{label}: {s}");
        let expected: Vec<String> = causes
            .iter()
            .filter(|(cause, _)| cause == address)
            .flat_map(|(_, found)| found.clone())
            .collect();
        assert_eq!(strings(&s["lit"]), sorted(expected), "{label}: {s}");
        let selection = strings(&s["selection"]);
        assert_eq!(
            selection.first(),
            Some(address),
            "{label}: the selection {selection:?}"
        );
    }
}

/// 7. Selecting nothing, and what nothing is.
fn check_select_none(label: &str, none: &Value, d: &Value, causes: &Causes) {
    let reach = &d["reach"];
    assert!(none["selected"].is_null(), "{label}: {none}");
    assert_eq!(none["selection_hidden"], true, "{label}: {none}");
    let all_lit = if reach.is_null() {
        Vec::new()
    } else {
        let mut all: Vec<String> = causes.iter().flat_map(|(_, f)| f.clone()).collect();
        all.extend(strings(&reach["unattributed"]));
        sorted(all)
    };
    assert_eq!(strings(&none["lit"]), all_lit, "{label}: {none}");
    assert_eq!(none["made_up"]["found"], false, "{label}: {none}");
    assert!(none["made_up"]["selected"].is_null(), "{label}: {none}");
}

/// 8. The list, and a click on the map.
fn check_list(label: &str, report: &Value, d: &Value) {
    let changes = d["changes"].as_array().unwrap();
    let things: Vec<&str> = d["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .chain(d["buildings"].as_array().unwrap())
        .map(|t| t["address"].as_str().unwrap())
        .collect();
    let list = report["list"]["list_clicks"].as_array().unwrap();
    assert_eq!(list.len(), changes.len(), "{label}");
    for (i, (click, change)) in list.iter().zip(changes).enumerate() {
        assert_eq!(click["entry"], i.to_string(), "{label}");
        assert_eq!(click["selected"], change["address"], "{label}: {click}");
        assert_eq!(
            click["current"],
            serde_json::json!([i.to_string()]),
            "{label}: {click}"
        );
        let on_map = &click["map_click"];
        assert!(
            on_map.is_null() || on_map.as_str().is_some_and(|a| things.contains(&a)),
            "{label}: {click}"
        );
    }
    check_hover(label, list, d);
    check_hover_goes(label, &report["drag_and_wheel"], d);
    check_panel(label, &report["panel"]);
}

/// 9. Escape clears what was selected.
fn check_escape(label: &str, escape: &Value, present: &[String]) {
    match present.first() {
        Some(first) => assert_eq!(escape["before"], *first, "{label}: {escape}"),
        None => assert!(escape["before"].is_null(), "{label}: {escape}"),
    }
    assert!(escape["selected"].is_null(), "{label}: {escape}");
}

/// 10. Every colour asked for is declared.
fn check_colours(label: &str, report: &Value) {
    assert_eq!(
        report["undeclared"],
        serde_json::json!([]),
        "{label}: colours the style sheet never declares"
    );
}

/// 11. The page logs nothing.
fn check_console(label: &str, report: &Value) {
    assert_eq!(
        report["console"],
        serde_json::json!([]),
        "{label}: the page wrote to the console"
    );
}

#[test]
fn the_script_runs_on_every_fixture() {
    if !node_available() {
        return;
    }
    for (label, data) in common::fixtures() {
        check(label, &data);
    }
}

fn language(name: &str, status: &str, reason: Option<&str>, not_covered: &[&str]) -> ReachLanguage {
    ReachLanguage {
        language: name.to_string(),
        status: status.to_string(),
        reason: reason.map(str::to_string),
        names: None,
        unresolved: None,
        not_covered: not_covered.iter().map(|s| s.to_string()).collect(),
    }
}

fn owned(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Users of a cause, none of them direct.
fn users(list: &[&str]) -> Vec<User> {
    list.iter()
        .map(|s| User {
            address: s.to_string(),
            direct: false,
            through: None,
        })
        .collect()
}

/// `src/a.py` with `f0` to `f3`, `src/c.py` with `f0` and `f1`, and `other/b.hs` with
/// `g`, the same at both ends; `f0` of `src/a.py` and `g` are edited.
fn three_files() -> Input {
    let mut defs = vec![module("src/a.py", 1)];
    for i in 0..4 {
        defs.push(def(&format!("src/a.py:f{i}"), Some("src/a.py"), 10));
    }
    defs.push(module("src/c.py", 1));
    defs.push(def("src/c.py:f0", Some("src/c.py"), 10));
    defs.push(def("src/c.py:f1", Some("src/c.py"), 10));
    let mut other = vec![
        module("other/b.hs", 1),
        def("other/b.hs:g", Some("other/b.hs"), 10),
    ];
    for d in &mut other {
        d.language = "hs".to_string();
    }
    defs.extend(other);
    let mut data = input(
        defs.clone(),
        defs,
        vec![
            item("src/a.py:f0", "body_changed", None),
            item("other/b.hs:g", "body_changed", None),
        ],
    );
    data.files = 3;
    data
}

#[test]
fn the_script_runs_with_a_reach() {
    if !node_available() {
        return;
    }
    let mut data = three_files();
    let mut ok = language("py", "ok", None, &[]);
    ok.names = Some(40);
    ok.unresolved = Some(3);
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: vec![(
            "src/a.py:f0".to_string(),
            users(&["src/c.py:f0", "src/c.py:f1"]),
        )],
        unattributed: owned(&["src/a.py:f3"]),
        cannot_speak_for: Vec::new(),
        languages: vec![ok, language("hs", "none", Some(REASON), &[])],
        inputs_changed: Vec::new(),
    });
    let description = describe(&data);
    let reach = description.reach.as_ref().unwrap();
    assert_eq!(reach.not_known, ["other/b.hs"], "the fixture is as meant");
    assert_eq!(reach.total, 3, "the fixture is as meant");
    check("a reach between two revisions", &data);

    // The reason reaches the page as text, character for character.
    let report = run("a reason of markup", &page(&description));
    assert_eq!(report["ok"], true, "{}", report["error"]);
    let notes = strings(&report["boot"]["notes"]);
    assert!(
        notes.iter().any(|n| n.contains(REASON)),
        "no note holds the reason: {notes:?}"
    );
}

/// A reason that looks like markup and holds an ampersand and quotes.
const REASON: &str = "<b>no & \"half\"</b>";

#[test]
fn the_heading_shortens_a_full_id() {
    if !node_available() {
        return;
    }
    let defs = vec![module("a.py", 1)];
    let mut data = input(defs.clone(), defs, Vec::new());
    data.from_given = "a".repeat(40);
    data.to_given = "HEAD~1".to_string();
    let report = run("a full id given", &page(&describe(&data)));
    assert_eq!(report["ok"], true, "{}", report["error"]);
    let title = format!("{} .. HEAD~1", "a".repeat(12));
    assert_eq!(report["boot"]["title"], title);
    assert_eq!(report["boot"]["document_title"], title);
}

#[test]
fn the_script_runs_at_the_working_folder() {
    if !node_available() {
        return;
    }
    let mut data = three_files();
    data.b.push(module("src/h.py", 1));
    data.b.push(def("src/h.py:k", Some("src/h.py"), 10));
    data.a.push(module("src/h.py", 1));
    data.a.push(def("src/h.py:k", Some("src/h.py"), 10));
    data.files = 4;
    data.folder = Some(Folder {
        base: "0123456789abcdef0123456789abcdef01234567".to_string(),
        held: owned(&["src/h.py"]),
        broken: Vec::new(),
    });
    data.reach = Some(Reach {
        basis: "uses_at_head".to_string(),
        causes: vec![("src/a.py:f0".to_string(), users(&["src/a.py:f1"]))],
        unattributed: Vec::new(),
        cannot_speak_for: owned(&["src/a.py:f2"]),
        languages: vec![language("py", "head", Some("the working folder"), &[])],
        inputs_changed: owned(&["src/a.py"]),
    });
    let description = describe(&data);
    assert!(description.base.is_some(), "the fixture is as meant");
    assert_eq!(
        description.reach.as_ref().unwrap().cannot_speak_for,
        ["src/a.py:f2"],
        "the fixture is as meant"
    );
    check("a reach at the working folder", &data);
}

#[test]
fn the_script_reads_a_description_that_tries_to_close_its_element() {
    if !node_available() {
        return;
    }
    let defs = vec![
        module("a.py", 1),
        def("a.py:f</script><script>", Some("a.py"), 10),
        def("a.py:g<!--", Some("a.py"), 10),
    ];
    let items = vec![
        item("a.py:f</script><script>", "body_changed", None),
        item("a.py:g<!--", "added", None),
    ];
    check(
        "an address that tries to close the element",
        &input(defs.clone(), defs, items),
    );
}

/// One file at `path` of 400 definitions, one of them changed.
fn one_large_file(path: &str) -> Input {
    let mut defs = vec![module(path, 1)];
    for i in 0..400 {
        defs.push(def(&format!("{path}:f{i}"), Some(path), 10));
    }
    let mut data = input(
        defs.clone(),
        defs,
        vec![item(&format!("{path}:f0"), "body_changed", None)],
    );
    data.files = 1;
    data
}

/// Some entry of the levels at `blocks` drew every one of `names`, and the page passes `check`.
fn named_at_the_far_view(label: &str, data: &Input, names: &[&str]) {
    let report = run(label, &page(&describe(data)));
    let levels = report["levels"]["levels"].as_array().unwrap();
    assert!(
        levels.iter().any(|entry| {
            let texts = strings(&entry["texts"]);
            entry["drawn"]["level"] == "blocks"
                && names.iter().all(|n| texts.iter().any(|t| t == n))
        }),
        "{label}: not all of {names:?} at the far view: {}",
        report["levels"]
    );
    check(label, data);
}

#[test]
fn a_large_block_is_named_at_the_far_view() {
    if !node_available() {
        return;
    }
    // In a folder: the folder's name takes the block's first place, so it goes a line lower.
    named_at_the_far_view(
        "a large block in a folder",
        &one_large_file("src/big.py"),
        &["src", "big.py"],
    );
    // At the top level: no folder's name, so the first place.
    named_at_the_far_view(
        "a large block at the top",
        &one_large_file("big.py"),
        &["big.py"],
    );
}

#[test]
fn a_block_under_15_pixels_tall_is_not_named_at_the_far_view() {
    if !node_available() {
        return;
    }
    // A large file sets the far view's scale; beside it `q`, a small block whose name of
    // one character fits its width there, but which is less than 15 pixels tall.
    let mut data = one_large_file("big.py");
    data.a.push(module("q", 1));
    data.b.push(module("q", 1));
    for i in 0..4 {
        data.a.push(def(&format!("q:k{i}"), Some("q"), 10));
        data.b.push(def(&format!("q:k{i}"), Some("q"), 10));
    }
    data.files = 2;
    let description = serde_json::to_value(describe(&data)).unwrap();
    let small = description["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["path"] == "q")
        .expect("the block is drawn");
    assert_eq!(small["at"][2], 5, "the fixture is as meant: {small}");
    assert_eq!(small["at"][3], 5, "the fixture is as meant: {small}");
    let report = run("a short block", &page(&describe(&data)));
    let far: Vec<String> = report["levels"]["levels"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["drawn"]["level"] == "blocks")
        .flat_map(|entry| strings(&entry["texts"]))
        .collect();
    assert!(
        far.iter().any(|t| t == "big.py"),
        "the far view names the large block: {far:?}"
    );
    assert!(
        !far.iter().any(|t| t == "q"),
        "the short block is named: {far:?}"
    );
    check("a short block", &data);
}

#[test]
fn no_notes_no_heading() {
    if !node_available() {
        return;
    }
    let mut data = three_files();
    for d in &mut data.a {
        d.language = "py".to_string();
    }
    for d in &mut data.b {
        d.language = "py".to_string();
    }
    let mut ok = language("py", "ok", None, &[]);
    ok.names = Some(40);
    ok.unresolved = Some(0);
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: Vec::new(),
        unattributed: Vec::new(),
        cannot_speak_for: Vec::new(),
        languages: vec![ok],
        inputs_changed: Vec::new(),
    });
    // The files' bytes, so that the code is not left out.
    data.sources = Some(empty_sources(&["src/a.py", "other/b.hs"]));
    let description = describe(&data);
    assert!(description.notes.is_empty(), "the fixture is as meant");
    let report = run("no notes", &page(&description));
    assert_eq!(report["boot"]["notes"], serde_json::json!([]));
    assert_eq!(report["boot"]["notes_title_hidden"], true);
    check("no notes", &data);
}

/// The first fixture's page with its first `"use strict";` replaced by `with`.
fn planted(with: &str) -> String {
    let (_, data) = common::fixtures().into_iter().next().unwrap();
    let text = page(&describe(&data));
    let changed = text.replacen("\"use strict\";", with, 1);
    assert_ne!(changed, text, "the replacement changed the page");
    changed
}

#[test]
fn a_throw_in_the_first_run_is_reported() {
    if !node_available() {
        return;
    }
    let text = planted("\"use strict\"; throw new Error(\"planted in the first run\");");
    let report = run("planted in the first run", &text);
    assert_eq!(report["ok"], false, "{report}");
    assert_eq!(report["error"]["step"], "boot", "{report}");
    assert!(
        report["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("planted in the first run")),
        "{report}"
    );
}

#[test]
fn a_throw_in_a_timer_is_reported() {
    if !node_available() {
        return;
    }
    let text = planted(
        "\"use strict\"; setTimeout(function () { throw new Error(\"planted in a timer\"); }, 0);",
    );
    let report = run("planted in a timer", &text);
    assert_eq!(report["ok"], false, "{report}");
    assert_eq!(report["error"]["step"], "boot", "{report}");
    assert!(
        report["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("planted in a timer")),
        "{report}"
    );
}

/// The report on the page of `data`, which ran to the end.
fn report_on(label: &str, data: &Input) -> Value {
    let report = run(label, &page(&describe(data)));
    assert_eq!(report["ok"], true, "{label}: {}", report["error"]);
    report
}

/// What the select step saw of the thing at `address`.
fn selected<'a>(report: &'a Value, address: &str) -> &'a Value {
    report["select"]["selects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["address"] == address)
        .unwrap_or_else(|| panic!("{address} was not selected: {}", report["select"]))
}

#[test]
fn a_changed_building_shows_its_code() {
    if !node_available() {
        return;
    }
    let shop_7 = SHOP.replace("return 1", "return 7");
    let data = input(
        shop("shop.py", SHOP, "class Shop:", "return 1"),
        shop("shop.py", &shop_7, "class Shop:", "return 7"),
        vec![item("shop.py:Shop.open", "body_changed", None)],
    );
    let data = with_sources(data, sources(&[("shop.py", SHOP)], &[("shop.py", &shop_7)]));
    let report = report_on("a changed body", &data);
    let open = selected(&report, "shop.py:Shop.open");
    assert_eq!(
        open["code"],
        serde_json::json!([
            ["4", "", "    def open(self):"],
            ["5", "-", "        return 1"],
            ["5", "+", "        return 7"]
        ]),
        "{open}"
    );
    assert_eq!(
        open["code_classes"],
        serde_json::json!(["row", "row removed", "row added"]),
        "{open}"
    );
    let close = selected(&report, "shop.py:Shop.close");
    assert!(close["code"].is_null(), "{close}");
    assert_eq!(close["no_code"], NO_CODE, "{close}");
    check("a changed body", &data);
}

#[test]
fn a_fold_opens_to_every_line() {
    if !node_available() {
        return;
    }
    let data = one_file(&numbered(200, &[]));
    let report = report_on("a long definition", &data);
    let unfold = &report["unfold"];
    assert_eq!(unfold["address"], "a.txt", "{unfold}");
    let before = unfold["before"].as_array().unwrap();
    assert_eq!(before.len(), 51, "{unfold}");
    let folds: Vec<&Value> = before.iter().filter(|r| r[0] == "fold").collect();
    assert_eq!(folds, [&serde_json::json!(["fold", "150 lines not shown"])]);
    let after = unfold["after"].as_array().unwrap();
    assert_eq!(after.len(), 200, "{unfold}");
    assert!(after.iter().all(|r| r[0] != "fold"), "{unfold}");
    assert_eq!(after[199], serde_json::json!(["200", "", "line 199"]));
    check("a long definition", &data);

    // Two folds, around one changed line: one click opens both.
    let a = numbered(100, &[]);
    let b = numbered(100, &[50]);
    let data = input(
        vec![whole("c.txt", &a)],
        vec![whole("c.txt", &b)],
        vec![item("c.txt", "body_changed", None)],
    );
    let data = with_sources(data, sources(&[("c.txt", &a)], &[("c.txt", &b)]));
    let report = report_on("two folds", &data);
    let unfold = &report["unfold"];
    let count = |rows: &Value| {
        rows.as_array()
            .unwrap()
            .iter()
            .filter(|r| r[0] == "fold")
            .count()
    };
    assert_eq!(count(&unfold["before"]), 2, "{unfold}");
    assert_eq!(count(&unfold["after"]), 0, "{unfold}");
    assert_eq!(unfold["after"].as_array().unwrap().len(), 101, "{unfold}");
    check("two folds", &data);
}

#[test]
fn code_is_shown_as_text() {
    if !node_available() {
        return;
    }
    let line = "x = '<b>&\"</script>'";
    assert!(line.contains("<b>&\"") && line.contains("</script>"));
    let data = one_file(&format!("{line}\n"));
    let report = report_on("code of markup", &data);
    let code = &selected(&report, "a.txt")["code"];
    assert_eq!(code, &serde_json::json!([["1", "", line]]), "{code}");
    check("code of markup", &data);
}

#[test]
fn no_code_no_label() {
    if !node_available() {
        return;
    }
    let mut all = common::fixtures();
    let mut left_out = one_file(&numbered(200, &[]));
    left_out.sources = None;
    all.push(("code left out", left_out));
    let mut chosen = 0;
    for (label, data) in all {
        assert!(
            describe(&data).code.is_none(),
            "{label}: the fixture is as meant"
        );
        let report = report_on(label, &data);
        let selects = report["select"]["selects"].as_array().unwrap();
        chosen += selects.len();
        for s in selects {
            assert!(s["code"].is_null(), "{label}: {s}");
            assert!(s["no_code"].is_null(), "{label}: {s}");
        }
        assert!(report["unfold"].is_null(), "{label}");
    }
    assert!(chosen > 0, "no thing was chosen");
}

/// `src/a.py` with `f0` to `f3`, `src/c.py` with `f0` and `f1`, and `other/b.py` with `g`
/// and `h`, drawn within `src`; `f0` and `f1` of `src/a.py` are edited. `f0` is used
/// directly by `f1` and `f0` of `src/c.py`, in that order, and by `g` and `h`, which are
/// not drawn, and through others by `f2` of `src/a.py`; `f1` is used directly by `g` and
/// `h` alone.
fn direct_users() -> Input {
    let mut defs = vec![module("src/a.py", 1)];
    for i in 0..4 {
        defs.push(def(&format!("src/a.py:f{i}"), Some("src/a.py"), 10));
    }
    defs.push(module("src/c.py", 1));
    defs.push(def("src/c.py:f0", Some("src/c.py"), 10));
    defs.push(def("src/c.py:f1", Some("src/c.py"), 10));
    defs.push(module("other/b.py", 1));
    defs.push(def("other/b.py:g", Some("other/b.py"), 10));
    defs.push(def("other/b.py:h", Some("other/b.py"), 10));
    let mut data = input(
        defs.clone(),
        defs,
        vec![
            item("src/a.py:f0", "body_changed", None),
            item("src/a.py:f1", "body_changed", None),
        ],
    );
    data.files = 3;
    data.within = Some("src".to_string());
    let mut ok = language("py", "ok", None, &[]);
    ok.names = Some(40);
    ok.unresolved = Some(0);
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: vec![
            (
                "src/a.py:f0".to_string(),
                vec![
                    user("src/c.py:f1", true),
                    user("src/a.py:f2", false),
                    user("src/c.py:f0", true),
                    user("other/b.py:g", true),
                    user("other/b.py:h", true),
                ],
            ),
            (
                "src/a.py:f1".to_string(),
                vec![user("other/b.py:g", true), user("other/b.py:h", true)],
            ),
        ],
        unattributed: Vec::new(),
        cannot_speak_for: Vec::new(),
        languages: vec![ok],
        inputs_changed: Vec::new(),
    });
    // The file's bytes, so that the code of the two edited definitions is shown.
    data.sources = Some(sources(&[("src/a.py", "")], &[("src/a.py", "")]));
    let reach = serde_json::to_value(describe(&data).reach).unwrap();
    assert_eq!(
        reach["causes"],
        serde_json::json!([
            {
                "cause": "src/a.py:f0",
                "definitions": ["src/c.py:f1", "src/a.py:f2", "src/c.py:f0"],
                "direct": ["src/c.py:f1", "src/c.py:f0"],
                "direct_elsewhere": 2,
                "through": [null, null, null]
            },
            {
                "cause": "src/a.py:f1",
                "definitions": [],
                "direct": [],
                "direct_elsewhere": 2,
                "through": []
            }
        ]),
        "the fixture is as meant"
    );
    data
}

/// Where `id` is among the ids of the children of the selection.
fn place(ids: &Value, id: &str) -> usize {
    ids.as_array()
        .unwrap()
        .iter()
        .position(|i| i == id)
        .unwrap_or_else(|| panic!("no {id} in the selection: {ids}"))
}

#[test]
fn a_cause_lists_its_direct_users() {
    if !node_available() {
        return;
    }
    let data = direct_users();
    let report = report_on("direct users", &data);
    let cause = selected(&report, "src/a.py:f0");
    let list = serde_json::json!(["src/c.py:f1", "src/c.py:f0"]);
    assert_eq!(cause["users_title"], "used directly by", "{cause}");
    assert_eq!(cause["users"], list, "{cause}");
    assert_eq!(cause["users_elsewhere"], "2 more are not drawn", "{cause}");
    assert!(
        !strings(&cause["users"]).contains(&"src/a.py:f2".to_string()),
        "{cause}"
    );
    let users = &report["users"];
    assert_eq!(users["list"], list, "{users}");
    // The users come after the lines of the selection, and the code stays last.
    let ids = &users["ids"];
    let title = place(ids, "users-title");
    assert!(title > 0, "{ids}");
    assert_eq!(place(ids, "users"), title + 1, "{ids}");
    assert_eq!(place(ids, "users-elsewhere"), title + 2, "{ids}");
    assert_eq!(place(ids, "code"), title + 3, "{ids}");
    assert_eq!(ids.as_array().unwrap().len(), title + 4, "{ids}");
    check("direct users", &data);
}

#[test]
fn to_a_user_and_back() {
    if !node_available() {
        return;
    }
    let data = direct_users();
    let report = report_on("to a user and back", &data);
    let users = &report["users"];
    let to_user = &users["to_user"];
    assert_eq!(to_user["selected"], "src/c.py:f1", "{users}");
    assert_eq!(to_user["middle"], "src/c.py:f1", "{users}");
    assert_eq!(to_user["back"], "back to src/a.py:f0", "{users}");
    assert_eq!(to_user["ids"][0], "back", "{users}");
    assert_eq!(to_user["focus"], "#back", "{users}");
    let back = &users["back"];
    assert_eq!(back["focus"], "button.user src/c.py:f1", "{users}");
    assert_eq!(back["selected"], "src/a.py:f0", "{users}");
    assert_eq!(back["middle"], "src/a.py:f0", "{users}");
    assert!(back["back"].is_null(), "{users}");
    assert_ne!(back["ids"][0], "back", "{users}");
    check("to a user and back", &data);
}

#[test]
fn another_choice_forgets_the_way_back() {
    if !node_available() {
        return;
    }
    let data = direct_users();
    let report = report_on("another choice", &data);
    let users = &report["users"];
    assert_eq!(users["to_user"]["back"], "back to src/a.py:f0", "{users}");
    // The first entry of the list, then the user again, at the middle of the map.
    assert_eq!(users["after_list"]["selected"], "src/a.py:f0", "{users}");
    assert!(users["after_list"]["back"].is_null(), "{users}");
    assert_eq!(users["after_map"]["selected"], "src/c.py:f1", "{users}");
    assert!(users["after_map"]["back"].is_null(), "{users}");
    check("another choice", &data);
}

#[test]
fn a_cause_with_users_only_elsewhere() {
    if !node_available() {
        return;
    }
    let data = direct_users();
    let report = report_on("users only elsewhere", &data);
    let cause = selected(&report, "src/a.py:f1");
    assert!(cause["users"].is_null(), "{cause}");
    assert_eq!(cause["users_title"], "used directly by", "{cause}");
    assert_eq!(cause["users_elsewhere"], "2 more are not drawn", "{cause}");
    let selection = strings(&cause["selection"]);
    assert!(
        !selection.iter().any(|line| line.starts_with("reaches")),
        "{selection:?}"
    );
    // A thing that is no cause shows none of it.
    let plain = selected(&report, "src/c.py:f0");
    assert!(plain["users_title"].is_null(), "{plain}");
    assert!(plain["users_elsewhere"].is_null(), "{plain}");
    check("users only elsewhere", &data);
}

#[test]
fn an_outline_shows_the_code_of_its_item() {
    if !node_available() {
        return;
    }
    let a = "def f():\n    return 1\n\ndef h():\n    return 3\n";
    let b = "def k():\n    return 1\n";
    let data = input(
        vec![
            whole("x.py", a),
            placed("x.py:f", Some("x.py"), a, "def f():", "return 1"),
            placed("x.py:h", Some("x.py"), a, "def h():", "return 3"),
        ],
        vec![
            whole("x.py", b),
            placed("x.py:k", Some("x.py"), b, "def k():", "return 1"),
        ],
        vec![
            item("x.py:k", "moved", Some("x.py:f")),
            item("x.py:h", "removed", None),
        ],
    );
    let mut data = with_sources(data, sources(&[("x.py", a)], &[("x.py", b)]));
    data.carried = common::pairs(&[("x.py:f", "x.py:k")]);
    let d = serde_json::to_value(describe(&data)).unwrap();
    let report = report_on("outlines", &data);
    let outlines = report["outlines"].as_array().unwrap();
    // The outline where `f` was, now `k`, and the outline of `h`, removed.
    for (address, drawn, item) in [("x.py:f", "was", 0), ("x.py:h", "removed", 1)] {
        let outline = outlines
            .iter()
            .find(|o| o["address"] == address)
            .unwrap_or_else(|| panic!("no outline at {address}: {outlines:?}"));
        assert_eq!(
            outline["drawn"], drawn,
            "the fixture is as meant: {outline}"
        );
        assert_eq!(outline["found"], true, "{outline}");
        assert_eq!(outline["selected"], address, "{outline}");
        let rows = Value::from(rows_of(&d["code"][item], false).0);
        assert!(!rows.as_array().unwrap().is_empty(), "{rows}");
        assert_eq!(outline["code"], rows, "{outline}");
    }
    check("outlines", &data);
}

#[test]
fn one_user_not_drawn_is_singular() {
    if !node_available() {
        return;
    }
    let mut data = direct_users();
    // `f1` is used directly by `g` alone, which is not drawn.
    let reach = data.reach.as_mut().unwrap();
    reach.causes[1].1 = vec![user("other/b.py:g", true)];
    let report = report_on("one user not drawn", &data);
    let one = selected(&report, "src/a.py:f1");
    assert_eq!(one["users_elsewhere"], "1 more is not drawn", "{one}");
    let two = selected(&report, "src/a.py:f0");
    assert_eq!(two["users_elsewhere"], "2 more are not drawn", "{two}");
    check("one user not drawn", &data);
}

#[test]
fn the_numbers_take_the_width_of_the_largest() {
    if !node_available() {
        return;
    }
    // `f` at line 100 at `A` and at line 9999 at `B`: its rows show 9999, 101 and 10000.
    let body = |n: u32| format!("def f():\n    return {n}\n");
    let a = format!("{}{}", "\n".repeat(99), body(1));
    let b = format!("{}{}", "\n".repeat(9_998), body(7));
    let data = input(
        vec![
            whole("x.py", &a),
            placed("x.py:f", Some("x.py"), &a, "def f():", "return 1"),
        ],
        vec![
            whole("x.py", &b),
            placed("x.py:f", Some("x.py"), &b, "def f():", "return 7"),
        ],
        vec![item("x.py:f", "body_changed", None)],
    );
    let data = with_sources(data, sources(&[("x.py", &a)], &[("x.py", &b)]));
    let report = report_on("numbers of three and five digits", &data);
    let f = selected(&report, "x.py:f");
    assert_eq!(
        f["code"],
        serde_json::json!([
            ["9999", "", "def f():"],
            ["101", "-", "    return 1"],
            ["10000", "+", "    return 7"]
        ]),
        "{f}"
    );
    assert_eq!(f["code_digits"], "5", "{f}");
    check("numbers of three and five digits", &data);
}

// -------------------------------------------------------------------------------------
// A second description given to the page in place of the one it holds.

/// The harness's report on `page` booted and then put through the step `step`, which
/// gives it the descriptions `give`; `args` is what else the step reads. It ran to the end.
fn run_give(label: &str, step: &str, page: &str, give: &[Value], args: Value) -> Value {
    let input = serde_json::json!({"page": page, "give": give, "args": args});
    let report = harness(label, Some(step), &input.to_string());
    check_ran(label, &report);
    report
}

/// A description as the page `leyline city` writes for it and as JSON.
struct Given {
    page: String,
    value: Value,
}

fn given(description: &sorcerer_leyline_city::Description) -> Given {
    Given {
        page: page(description),
        value: serde_json::to_value(description).unwrap(),
    }
}

/// `d` with the shape of its text in `source`, as an index would give it a shape of its
/// own text: two texts give two shapes.
fn own_shape(mut d: sorcerer_leyline_city::Def, source: &str) -> sorcerer_leyline_city::Def {
    let text = &source[d.start_byte as usize..d.end_byte as usize];
    d.shape = format!(
        "{:064x}",
        text.bytes()
            .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
    );
    d
}

/// The file `x.py` whose functions are `(name, value)`: each `def name():` returning its
/// value. Its text and its definitions, the module first.
fn x_file(functions: &[(&str, u32)]) -> (String, Vec<sorcerer_leyline_city::Def>) {
    let text: String = functions
        .iter()
        .map(|(name, n)| format!("def {name}():\n    return {n}\n\n"))
        .collect();
    let mut defs = vec![own_shape(whole("x.py", &text), &text)];
    for (name, n) in functions {
        let first = format!("def {name}():");
        let last = format!("return {n}\n");
        let address = format!("x.py:{name}");
        defs.push(own_shape(
            placed(&address, Some("x.py"), &text, &first, &last),
            &text,
        ));
    }
    (text, defs)
}

/// `A`: `f`, `g` and `h`.
fn at_a() -> (String, Vec<sorcerer_leyline_city::Def>) {
    x_file(&[("f", 1), ("g", 2), ("h", 3)])
}

/// The first description: `f` changed.
fn first_description() -> Given {
    let (a, a_defs) = at_a();
    let (b, b_defs) = x_file(&[("f", 10), ("g", 2), ("h", 3)]);
    let data = input(a_defs, b_defs, vec![item("x.py:f", "body_changed", None)]);
    given(&describe(&with_sources(
        data,
        sources(&[("x.py", &a)], &[("x.py", &b)]),
    )))
}

/// The second: `f` changed again, `g` removed, `k` added.
fn second_description() -> Given {
    let (a, a_defs) = at_a();
    let (b, b_defs) = x_file(&[("f", 20), ("h", 3), ("k", 4)]);
    let data = input(
        a_defs,
        b_defs,
        vec![
            item("x.py:f", "body_changed", None),
            item("x.py:g", "removed", None),
            item("x.py:k", "added", None),
        ],
    );
    given(&describe(&with_sources(
        data,
        sources(&[("x.py", &a)], &[("x.py", &b)]),
    )))
}

/// What the panel of a page given `d` shows agrees with what the page made with `d`
/// showed when it was opened (`boot`).
fn check_given_panel(label: &str, panel: &Value, d: &Given) {
    let boot = run(label, &d.page)["boot"].clone();
    for key in [
        "title",
        "document_title",
        "sentences",
        "revisions",
        "legend",
        "notes",
        "notes_title_hidden",
        "changes_title",
        "entries",
    ] {
        assert_eq!(panel[key], boot[key], "{label}: {key}");
    }
    assert_eq!(
        panel["entries"].as_array().unwrap().len(),
        d.value["changes"].as_array().unwrap().len(),
        "{label}"
    );
}

/// The kind and the shape of each thing drawn present, by its address. A block has no
/// kind.
fn present_kinds(d: &Value) -> std::collections::BTreeMap<String, (Value, Value)> {
    d["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .chain(d["buildings"].as_array().unwrap())
        .filter(|t| t["drawn"] == "present")
        .map(|t| {
            let kind = t.get("kind").cloned().unwrap_or(Value::Null);
            (
                t["address"].as_str().unwrap().to_string(),
                (kind, t["shape"].clone()),
            )
        })
        .collect()
}

/// What arrived from `before` to `after`: the addresses drawn present only after, only
/// before, and in both with another kind or shape; each sorted.
fn arrived(before: &Value, after: &Value) -> Value {
    let (b, a) = (present_kinds(before), present_kinds(after));
    let added: Vec<&String> = a.keys().filter(|k| !b.contains_key(*k)).collect();
    let gone: Vec<&String> = b.keys().filter(|k| !a.contains_key(*k)).collect();
    let changed: Vec<&String> = a
        .iter()
        .filter(|(k, v)| b.get(*k).is_some_and(|w| w != *v))
        .map(|(k, _)| k)
        .collect();
    serde_json::json!({"added": added, "gone": gone, "changed": changed})
}

const NOTHING_ARRIVED: &str = r#"{"added": [], "gone": [], "changed": []}"#;

#[test]
fn give_keeps_the_place() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "give keeps the place";
    let report = run_give(
        label,
        "give_keeps_the_place",
        &d1.page,
        std::slice::from_ref(&d2.value),
        serde_json::json!({"choose": "x.py:f"}),
    );
    let record = &report["give_keeps_the_place"];
    let (before, after) = (&record["before"], &record["after"]);
    assert_eq!(before["view"]["fitted"], false, "{label}: {record}");
    assert_eq!(before["selected"], "x.py:f", "{label}: {record}");
    assert!(before["panel"].as_i64().unwrap() > 360, "{label}: {record}");
    assert_eq!(after["view"], before["view"], "{label}");
    assert_eq!(after["selected"], "x.py:f", "{label}");
    assert_eq!(after["panel"], before["panel"], "{label}");
    assert_eq!(after["scroll"], before["scroll"], "{label}");
    let entry = &d2.value["code"][item_of("x.py:f", &d2.value).unwrap()];
    let (rows, classes) = rows_of(entry, false);
    assert_eq!(record["code"], Value::from(rows), "{label}");
    assert_eq!(record["code_classes"], Value::from(classes), "{label}");
    assert_ne!(record["code"], Value::Null, "{label}");
    assert_eq!(
        strings(&record["panel"]["selection"])
            .first()
            .map(String::as_str),
        Some("x.py:f"),
        "{label}"
    );
    // The entry of the list that speaks of it is marked, and only that one.
    let at = item_of("x.py:f", &d2.value).unwrap().to_string();
    assert_eq!(
        record["panel"]["current"],
        serde_json::json!([at]),
        "{label}"
    );
    check_given_panel(label, &record["panel"], &d2);
}

#[test]
fn a_removed_choice_keeps_its_outline() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "a removed choice keeps its outline";
    let report = run_give(
        label,
        "give_keeps_the_place",
        &d1.page,
        std::slice::from_ref(&d2.value),
        serde_json::json!({"choose": "x.py:g"}),
    );
    let record = &report["give_keeps_the_place"];
    assert_eq!(record["after"]["selected"], "x.py:g", "{label}: {record}");
    let removal = d2.value["changes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c["address"] == "x.py:g" && c["change"] == "removed")
        .unwrap();
    let (rows, _) = rows_of(&d2.value["code"][removal], false);
    assert_eq!(record["code"], Value::from(rows), "{label}");
}

#[test]
fn give_says_what_arrived() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let expected = arrived(&d1.value, &d2.value);
    // The fixture adds a definition, removes one and edits one.
    for list in ["added", "gone", "changed"] {
        assert!(
            strings(&expected[list]).iter().any(|a| a.contains(':')),
            "the fixture is as meant: {expected}"
        );
    }
    let label = "give says what arrived";
    let report = run_give(
        label,
        "give_says_what_arrived",
        &d1.page,
        std::slice::from_ref(&d2.value),
        Value::Null,
    );
    let record = &report["give_says_what_arrived"];
    let nothing: Value = serde_json::from_str(NOTHING_ARRIVED).unwrap();
    assert_eq!(record["before"], nothing, "{label}");
    assert_eq!(record["after"], expected, "{label}");
    check_given_panel(label, &record["panel"], &d2);
}

#[test]
fn give_clears_a_choice_that_is_gone() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "give clears a choice that is gone";
    // `k` is in the second description only: chosen there, then the first is given.
    let report = run_give(
        label,
        "give_clears_a_choice_that_is_gone",
        &d2.page,
        std::slice::from_ref(&d1.value),
        serde_json::json!({"choose": "x.py:k"}),
    );
    let record = &report["give_clears_a_choice_that_is_gone"];
    assert_eq!(record["before"], "x.py:k", "{label}: {record}");
    let after = &record["after"];
    assert!(after["selected"].is_null(), "{label}: {record}");
    assert_eq!(after["selection_hidden"], false, "{label}: {record}");
    assert_eq!(
        after["selection"],
        serde_json::json!(["x.py:k", "no longer on the map"]),
        "{label}"
    );
    assert_eq!(record["label"], "no longer on the map", "{label}");
    assert_eq!(after["current"], serde_json::json!([]), "{label}");
    check_given_panel(label, after, &d1);
    let escaped = &record["after_escape"];
    assert_eq!(escaped["selection_hidden"], true, "{label}: {record}");
    assert_eq!(escaped["selection"], serde_json::json!([]), "{label}");
}

#[test]
fn give_twice_adds_nothing_twice() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "give twice adds nothing twice";
    let report = run_give(
        label,
        "give_twice_adds_nothing_twice",
        &d1.page,
        &[d2.value.clone(), d2.value.clone()],
        Value::Null,
    );
    let record = &report["give_twice_adds_nothing_twice"];
    let after = &record["after"];
    assert_eq!(
        after["entries"].as_array().unwrap().len(),
        d2.value["changes"].as_array().unwrap().len(),
        "{label}: {after}"
    );
    assert_eq!(
        after["notes"].as_array().unwrap().len(),
        d2.value["notes"].as_array().unwrap().len(),
        "{label}: {after}"
    );
    check_given_panel(label, after, &d2);
    assert_eq!(
        record["listeners_after"], record["listeners_before"],
        "{label}"
    );
    // One wheel step of 120 pixels, as the page counts it.
    let step = (-120.0f64 * 0.0015).exp();
    let wheel = &record["wheel"];
    let ratio = wheel["after"].as_f64().unwrap() / wheel["before"].as_f64().unwrap();
    assert!((ratio - step).abs() < 1e-9, "{label}: {wheel}, not {step}");
}

#[test]
fn give_of_the_same_changes_nothing() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let label = "give of the same changes nothing";
    let report = run_give(
        label,
        "give_of_the_same_changes_nothing",
        &d1.page,
        std::slice::from_ref(&d1.value),
        Value::Null,
    );
    let record = &report["give_of_the_same_changes_nothing"];
    let nothing: Value = serde_json::from_str(NOTHING_ARRIVED).unwrap();
    assert_eq!(record["fitted"]["fitted"], true, "{label}: {record}");
    assert_eq!(record["fitted_after"]["view"], record["fitted"], "{label}");
    assert_eq!(record["fitted_after"]["arrived"], nothing, "{label}");
    assert_eq!(record["zoomed"]["fitted"], false, "{label}: {record}");
    assert_eq!(record["zoomed_after"]["view"], record["zoomed"], "{label}");
    assert_eq!(record["zoomed_after"]["arrived"], nothing, "{label}");
}

/// The page made with no description draws nothing and takes `d` as the page made with
/// it shows it.
fn check_no_description_takes(label: &str, d: &Given) {
    let report = run_give(
        label,
        "a_page_with_no_description_takes_one",
        &sorcerer_leyline_city::live_page(),
        std::slice::from_ref(&d.value),
        Value::Null,
    );
    assert!(report["boot"]["version"].is_null(), "{label}");
    let record = &report["a_page_with_no_description_takes_one"];
    let before = &record["before"];
    assert_eq!(before["drawn"]["blocks"], 0, "{label}: {before}");
    assert_eq!(before["drawn"]["buildings"], 0, "{label}: {before}");
    for key in ["sentences", "revisions", "notes", "entries", "selection"] {
        assert_eq!(before[key], serde_json::json!([]), "{label}: {key}");
    }
    for key in ["title", "changes_title"] {
        assert_eq!(before[key], "", "{label}: {key}");
    }
    assert_eq!(before["selection_hidden"], true, "{label}");
    let nothing: Value = serde_json::from_str(NOTHING_ARRIVED).unwrap();
    assert_eq!(record["arrived_before"], nothing, "{label}");
    let after = &record["after"];
    check_given_panel(label, after, d);
    let boot = run(label, &d.page)["boot"].clone();
    assert_eq!(after["drawn"], boot["at_fit"], "{label}");
    assert_eq!(after["view"]["fitted"], true, "{label}");
    let added: Vec<String> = present_kinds(&d.value).into_keys().collect();
    assert_eq!(
        record["arrived"],
        serde_json::json!({"added": added, "gone": [], "changed": []}),
        "{label}"
    );
}

#[test]
fn a_page_with_no_description_takes_one() {
    if !node_available() {
        return;
    }
    check_no_description_takes("no description, then the first", &first_description());
    for (name, data) in common::fixtures() {
        check_no_description_takes(name, &given(&describe(&data)));
    }
}

/// The view that fits a map of `size` in the harness's map of 1200 by 800 pixels, as
/// the page fits it: a margin of 16 pixels, the vertical axis at 0.8.
fn fitted_view(size: &Value) -> (f64, f64, f64) {
    let w = size[0].as_f64().unwrap().max(1.0);
    let h = size[1].as_f64().unwrap().max(1.0);
    let k = ((1200.0 - 32.0) / w)
        .min((800.0 - 32.0) / (h * 0.8))
        .clamp(0.01, 96.0);
    (k, (1200.0 - w * k) / 2.0, (800.0 - h * k * 0.8) / 2.0)
}

fn close(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-6)
}

#[test]
fn a_never_moved_page_stays_fitted() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let big = given(&describe(&one_large_file("big.py")));
    assert_ne!(
        big.value["size"], d1.value["size"],
        "the fixture is as meant"
    );
    let label = "a never moved page stays fitted";
    let report = run_give(
        label,
        "a_never_moved_page_stays_fitted",
        &d1.page,
        std::slice::from_ref(&big.value),
        Value::Null,
    );
    let record = &report["a_never_moved_page_stays_fitted"];
    assert_eq!(record["before"]["fitted"], true, "{label}: {record}");
    let view = &record["after"]["view"];
    assert_eq!(view["fitted"], true, "{label}: {view}");
    let (k, ox, oy) = fitted_view(&big.value["size"]);
    assert!(close(&view["k"], k), "{label}: {view}, not {k}");
    assert!(close(&view["ox"], ox), "{label}: {view}, not {ox}");
    assert!(close(&view["oy"], oy), "{label}: {view}, not {oy}");
    // The whole map is in view.
    let (w, h) = (
        big.value["size"][0].as_f64().unwrap(),
        big.value["size"][1].as_f64().unwrap(),
    );
    assert!(ox >= 0.0 && oy >= 0.0, "{label}: {view}");
    assert!(
        ox + w * k <= 1200.0 && oy + h * k * 0.8 <= 800.0,
        "{label}: {view}"
    );
    check_drawn(label, "after give", &record["after"]["drawn"], &big.value);
    check_given_panel(label, &record["after"], &big);
}

#[test]
fn give_of_no_description_keeps_what_is_drawn() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let mut other_version = second_description().value;
    other_version["version"] = Value::from(2);
    let label = "give of no description keeps what is drawn";
    let report = run_give(
        label,
        "give_of_no_description_keeps_what_is_drawn",
        &d1.page,
        &[
            other_version,
            Value::Null,
            Value::from("a description"),
            serde_json::json!([]),
            Value::from(1),
            serde_json::json!({}),
        ],
        serde_json::json!({"choose": "x.py:f"}),
    );
    let record = &report["give_of_no_description_keeps_what_is_drawn"];
    assert_eq!(record["before"]["selected"], "x.py:f", "{label}: {record}");
    for after in record["after"].as_array().unwrap() {
        assert_eq!(*after, record["before"], "{label}");
    }
}

#[test]
fn give_while_held_breaks_neither() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "give while the map is dragged and the handle held";
    let report = run_give(
        label,
        "give_while_held",
        &d1.page,
        &[d2.value, d1.value.clone()],
        Value::Null,
    );
    let record = &report["give_while_held"];
    // The drag goes on from where it began, over the second description.
    let (_, ox, oy) = fitted_view(&d1.value["size"]);
    let dragged = &record["dragged"];
    assert!(close(&dragged["ox"], ox + 80.0), "{label}: {dragged}");
    assert!(close(&dragged["oy"], oy + 20.0), "{label}: {dragged}");
    assert_eq!(dragged["fitted"], false, "{label}: {dragged}");
    assert_eq!(record["after_drag"], *dragged, "{label}");
    // The handle, held through a give, takes the width of the last move.
    assert_eq!(record["panel"], 440, "{label}: {record}");
    check_given_panel(label, &record["after"], &d1);
}

#[test]
fn give_keeps_the_way_back() {
    if !node_available() {
        return;
    }
    let d = given(&describe(&direct_users()));
    let label = "give keeps the way back";
    let report = run_give(
        label,
        "give_keeps_the_way_back",
        &d.page,
        std::slice::from_ref(&d.value),
        serde_json::json!({"cause": "src/a.py:f0"}),
    );
    let record = &report["give_keeps_the_way_back"];
    let expected = serde_json::json!({"selected": "src/c.py:f1", "back": "back to src/a.py:f0"});
    assert_eq!(record["before"], expected, "{label}: {record}");
    assert_eq!(
        record["after"]["selected"], "src/c.py:f1",
        "{label}: {record}"
    );
    assert_eq!(
        record["after"]["back"], "back to src/a.py:f0",
        "{label}: {record}"
    );
    assert_eq!(record["after"]["ids"][0], "back", "{label}: {record}");
}

/// `view` is the view that fits a map of `size`, and says it is fitted.
fn check_fitted(label: &str, view: &Value, size: &Value) {
    assert_eq!(view["fitted"], true, "{label}: {view}");
    let (k, ox, oy) = fitted_view(size);
    assert!(close(&view["k"], k), "{label}: {view}, not {k}");
    assert!(close(&view["ox"], ox), "{label}: {view}, not {ox}");
    assert!(close(&view["oy"], oy), "{label}: {view}, not {oy}");
}

#[test]
fn an_empty_page_moved_is_fitted_to_its_first() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let label = "an empty page moved is fitted to its first";
    let report = run_give(
        label,
        "an_empty_page_moved_is_fitted_to_its_first",
        &sorcerer_leyline_city::live_page(),
        std::slice::from_ref(&d1.value),
        Value::Null,
    );
    let record = &report["an_empty_page_moved_is_fitted_to_its_first"];
    assert_eq!(record["wheeled"]["fitted"], false, "{label}: {record}");
    assert_eq!(record["moved"]["fitted"], false, "{label}: {record}");
    check_fitted(label, &record["after"]["view"], &d1.value["size"]);
    check_given_panel(label, &record["after"], &d1);
}

#[test]
fn give_brings_back_a_choice() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "give brings back a choice";
    // `k` is in the second description only.
    let report = run_give(
        label,
        "give_brings_back_a_choice",
        &d2.page,
        &[d1.value.clone(), d2.value.clone()],
        serde_json::json!({"choose": "x.py:k"}),
    );
    let record = &report["give_brings_back_a_choice"];
    let shown = serde_json::json!(["x.py:k", "no longer on the map"]);
    for state in ["gone", "again"] {
        assert!(
            record[state]["selected"].is_null(),
            "{label}: {state}: {record}"
        );
        assert_eq!(record[state]["selection"], shown, "{label}: {state}");
        check_given_panel(label, &record[state], &d1);
    }
    let back = &record["back"];
    assert_eq!(back["selected"], "x.py:k", "{label}: {record}");
    assert!(record["label"].is_null(), "{label}: {record}");
    let entry = &d2.value["code"][item_of("x.py:k", &d2.value).unwrap()];
    assert_eq!(
        record["code"],
        Value::from(rows_of(entry, false).0),
        "{label}"
    );
    assert_ne!(record["code"], Value::Null, "{label}");
    check_given_panel(label, back, &d2);
}

#[test]
fn another_choice_forgets_the_gone() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "another choice forgets the address gone";
    let report = run_give(
        label,
        "another_choice_forgets_the_gone",
        &d2.page,
        &[d1.value.clone(), d2.value.clone()],
        serde_json::json!({"choose": "x.py:k", "other": "x.py:h"}),
    );
    let record = &report["another_choice_forgets_the_gone"];
    assert_eq!(record["after"]["selected"], "x.py:h", "{label}: {record}");
    assert!(record["label"].is_null(), "{label}: {record}");
}

#[test]
fn the_fit_button_keeps_the_page_fitted() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let big = given(&describe(&one_large_file("big.py")));
    let label = "the fit button keeps the page fitted";
    let report = run_give(
        label,
        "the_fit_button_keeps_the_page_fitted",
        &d1.page,
        std::slice::from_ref(&big.value),
        Value::Null,
    );
    let record = &report["the_fit_button_keeps_the_page_fitted"];
    assert_eq!(record["zoomed"]["fitted"], false, "{label}: {record}");
    check_fitted(label, &record["after"]["view"], &big.value["size"]);
}

#[test]
fn give_while_a_drag_is_held_still() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let big = given(&describe(&one_large_file("big.py")));
    let label = "give while a drag is held still";
    let report = run_give(
        label,
        "give_while_a_drag_is_held_still",
        &d1.page,
        std::slice::from_ref(&big.value),
        Value::Null,
    );
    let record = &report["give_while_a_drag_is_held_still"];
    // Under its threshold the drag has not moved the page: the give fits the new map,
    // and the drag goes on from that fit.
    check_fitted(label, &record["before"], &d1.value["size"]);
    check_fitted(label, &record["given"], &big.value["size"]);
    let (_, ox, oy) = fitted_view(&big.value["size"]);
    let moved = &record["moved"];
    assert!(close(&moved["ox"], ox + 40.0), "{label}: {moved}");
    assert!(close(&moved["oy"], oy), "{label}: {moved}");
    assert_eq!(moved["fitted"], false, "{label}: {moved}");
    assert!(record["selected"].is_null(), "{label}: {record}");
}

#[test]
fn give_while_the_handle_is_held_still() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "give while the handle is held still";
    let report = run_give(
        label,
        "give_while_the_handle_is_held_still",
        &d1.page,
        std::slice::from_ref(&d2.value),
        Value::Null,
    );
    let record = &report["give_while_the_handle_is_held_still"];
    assert_eq!(record["before"], 360, "{label}: {record}");
    assert_eq!(record["given"], 360, "{label}: {record}");
    assert_eq!(record["moved"], 400, "{label}: {record}");
}

// -------------------------------------------------------------------------------------
// The live page: it follows the stream, fetches each new answer and says its state.

/// The query of the address the command prints, as the page is given it.
const SEARCH: &str = "?t=0123456789abcdef0123456789abcdef";

const FIRST: &str = "working out the first answer";
const FOLLOWING: &str = "following the folder";
const WORKING: &str = "a newer answer is being worked out";
const FAILED: &str = "the last answer could not be made: ";
const STOPPED: &str = "no longer following: the command has stopped";
const REACH_IN: &str = "what the edits reach is shown";
const REACH_WORKING: &str = "what the edits reach is being worked out";
const REACH_FAILED: &str = "what the edits reach could not be had: ";

/// The report of the live page put through `step`, its fetches answered with `give`.
fn run_live(label: &str, step: &str, give: &[Value], mut args: Value) -> Value {
    if args.is_null() {
        args = serde_json::json!({});
    }
    args["search"] = SEARCH.into();
    let report = run_give(label, step, &sorcerer_leyline_city::live_page(), give, args);
    check_console(label, &report);
    report
}

/// The labels the live element shows: the state's, then the reach's.
fn labels(state: &str, reach: &str) -> Value {
    serde_json::json!([state, reach])
}

/// The live page draws what the page made from `d` draws, and shows its panel.
fn check_live_drew(label: &str, state: &Value, d: &Given) {
    let panel = &state["panel"];
    check_given_panel(label, panel, d);
    let boot = run(label, &d.page)["boot"].clone();
    assert_eq!(panel["drawn"], boot["at_fit"], "{label}");
}

/// The live page drew nothing.
fn check_live_empty(label: &str, state: &Value) {
    let drawn = &state["panel"]["drawn"];
    assert_eq!(drawn["blocks"], 0, "{label}: {drawn}");
    assert_eq!(drawn["buildings"], 0, "{label}: {drawn}");
}

/// The page opened one stream, of `events` with its own query, and never closed it; and
/// every fetch it made was of `answer` with its own query, given nothing else.
fn check_requests(label: &str, state: &Value, urls: &Value) {
    let events = format!("events{SEARCH}");
    assert_eq!(
        state["streams"],
        serde_json::json!([{"url": events, "closed": false}]),
        "{label}"
    );
    let answer = format!("answer{SEARCH}");
    for f in urls.as_array().unwrap() {
        assert_eq!(f["url"], answer.as_str(), "{label}: {urls}");
        assert_eq!(f["options"], false, "{label}: {urls}");
    }
}

/// The live element: `#head`'s first element child, before the header's own title and
/// sentences, with no class and no style, holding two lines that are `div`s.
fn check_live_element(label: &str, live: &Value) {
    assert_eq!(live["tag"], "div", "{label}: {live}");
    assert_eq!(live["id"], "live", "{label}: {live}");
    assert_eq!(live["role"], "status", "{label}: {live}");
    assert_eq!(live["class"], "", "{label}: {live}");
    assert_eq!(live["style"], 0, "{label}: {live}");
    assert_eq!(
        live["head"],
        serde_json::json!(["live", "title", "sentences"]),
        "{label}: {live}"
    );
    let children = live["children"].as_array().unwrap();
    assert_eq!(children.len(), 2, "{label}: {live}");
    for child in children {
        assert_eq!(child["tag"], "div", "{label}: {live}");
        assert_eq!(child["elements"], 0, "{label}: {live}");
        assert_eq!(child["class"], "", "{label}: {live}");
        assert_eq!(child["style"], 0, "{label}: {live}");
    }
}

#[test]
fn live_first() {
    if !node_available() {
        return;
    }
    let label = "live: first";
    let report = run_live(label, "live_first", &[], Value::Null);
    let record = &report["live_first"];
    for when in ["before", "after"] {
        let live = &record[when];
        check_live_element(&format!("{label}: {when}"), live);
        let children = live["children"].as_array().unwrap();
        assert_eq!(children[0]["text"], FIRST, "{label}: {when}");
        assert_eq!(children[1]["text"], "", "{label}: {when}");
    }
    let state = &record["state"];
    assert_eq!(state["fetches"], 0, "{label}: {state}");
    check_live_empty(label, state);
    check_requests(label, state, &record["urls"]);
}

#[test]
fn live_takes_an_answer() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let label = "live: takes an answer";
    let report = run_live(
        label,
        "live_takes_an_answer",
        std::slice::from_ref(&d1.value),
        Value::Null,
    );
    let record = &report["live_takes_an_answer"];
    let answer = format!("answer{SEARCH}");
    assert_eq!(
        record["asked"],
        serde_json::json!([{"url": answer, "options": false, "answered": false}]),
        "{label}"
    );
    // Until the answer is drawn, the page does not say it is following.
    assert_eq!(record["waiting"], labels(FIRST, ""), "{label}");
    let after = &record["after"];
    assert_eq!(after["labels"], labels(FOLLOWING, ""), "{label}");
    check_live_drew(label, after, &d1);
    // After a give, the live element is still the header's first.
    check_live_element(label, &after["live"]);
    // The same number again: nothing is fetched.
    let again = &record["again"];
    assert_eq!(again["fetches"], 1, "{label}: {again}");
    check_requests(label, again, &record["urls"]);
}

#[test]
fn live_fetches_once_at_a_time() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "live: fetches once at a time";
    let report = run_live(
        label,
        "live_fetches_once_at_a_time",
        &[d1.value.clone(), d2.value.clone()],
        Value::Null,
    );
    let record = &report["live_fetches_once_at_a_time"];
    let during = &record["during"];
    assert_eq!(during["fetches"], 1, "{label}: {during}");
    assert_eq!(during["labels"], labels(FIRST, ""), "{label}");
    check_live_empty(label, during);
    let between = &record["between"];
    assert_eq!(between["fetches"], 2, "{label}: {between}");
    check_live_drew(label, between, &d1);
    assert_eq!(record["still_one"], 2, "{label}: {record}");
    let after = &record["after"];
    assert_eq!(after["fetches"], 2, "{label}: {after}");
    check_live_drew(label, after, &d2);
    check_requests(label, after, &record["urls"]);
}

#[test]
fn live_a_failed_fetch_keeps_the_page() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "live: a failed fetch keeps the page";
    let report = run_live(
        label,
        "live_a_failed_fetch_keeps_the_page",
        &[d1.value.clone(), d2.value.clone()],
        Value::Null,
    );
    let record = &report["live_a_failed_fetch_keeps_the_page"];
    // Each failure keeps what is drawn, and the next message naming 2 asks again; while 2
    // is not drawn, the page says a newer answer is being worked out.
    for (n, when) in ["first", "rejected", "missing", "unparsed", "no_description"]
        .into_iter()
        .enumerate()
    {
        let state = &record[when];
        let said = if n == 0 { FOLLOWING } else { WORKING };
        assert_eq!(state["fetches"], n + 1, "{label}: {when}: {state}");
        assert_eq!(state["labels"], labels(said, ""), "{label}: {when}");
        check_live_drew(&format!("{label}: {when}"), state, &d1);
    }
    // Answered with no number in its header: the message's number is held.
    for when in ["no_header", "held"] {
        let state = &record[when];
        assert_eq!(state["fetches"], 6, "{label}: {when}: {state}");
        check_live_drew(&format!("{label}: {when}"), state, &d2);
    }
    // 4 asked while 3 was fetched, and 3 failed: 4 is fetched after it.
    let waiting = &record["failed_while_waiting"];
    assert_eq!(waiting["fetches"], 8, "{label}: {waiting}");
    check_live_drew(label, waiting, &d2);
    // A header that is not a number: the message's number, 4, is held.
    let last = &record["not_a_number"];
    assert_eq!(last["fetches"], 8, "{label}: {last}");
    check_live_drew(label, last, &d1);
    check_requests(label, last, &record["urls"]);
}

/// A message of the stream: the state's keys, in their order.
fn message(state: &str, number: Option<u64>, reach: Option<&str>, reason: Option<&str>) -> String {
    message_with(state, number, reach, reason, None)
}

fn message_with(
    state: &str,
    number: Option<u64>,
    reach: Option<&str>,
    reason: Option<&str>,
    error: Option<&str>,
) -> String {
    serde_json::json!({
        "state": state,
        "number": number,
        "made": number,
        "reach": reach,
        "reason": reason,
        "error": error,
    })
    .to_string()
}

#[test]
fn live_says_working_failed_and_reach() {
    if !node_available() {
        return;
    }
    let label = "live: says working, failed and reach";
    let failed_error = format!("{FAILED}{REASON}");
    let reach_failed = format!("{REACH_FAILED}{REASON}");
    let cases: Vec<(String, Value)> = vec![
        // The first answer could not be made: said as it is, and nothing is fetched.
        (
            message_with("failed", None, None, None, Some(REASON)),
            labels(&failed_error, ""),
        ),
        (message("first", None, None, None), labels(FIRST, "")),
        (
            message("following", Some(1), None, None),
            labels(FOLLOWING, ""),
        ),
        (message("working", Some(1), None, None), labels(WORKING, "")),
        // No answer yet: working is the first answer being worked out.
        (message("working", None, None, None), labels(FIRST, "")),
        (
            message_with("failed", Some(1), None, None, Some(REASON)),
            labels(&failed_error, ""),
        ),
        (
            message("following", Some(1), Some("in"), None),
            labels(FOLLOWING, REACH_IN),
        ),
        (
            message("following", Some(1), Some("working"), None),
            labels(FOLLOWING, REACH_WORKING),
        ),
        (
            message("following", Some(1), Some("failed"), Some(REASON)),
            labels(FOLLOWING, &reach_failed),
        ),
        (
            message("following", Some(1), None, None),
            labels(FOLLOWING, ""),
        ),
        // What is not a message of the stream is let be.
        ("not json".to_string(), labels(FOLLOWING, "")),
        ("[1, 2]".to_string(), labels(FOLLOWING, "")),
        ("null".to_string(), labels(FOLLOWING, "")),
        (
            message("asleep", Some(1), Some("in"), None),
            labels(FOLLOWING, ""),
        ),
        (
            message("constructor", Some(1), None, None),
            labels(FOLLOWING, ""),
        ),
    ];
    let messages: Vec<&String> = cases.iter().map(|(m, _)| m).collect();
    // Answer 1 is drawn first: the messages naming it speak of the answer held.
    let report = run_live(
        label,
        "live_says_working_failed_and_reach",
        std::slice::from_ref(&first_description().value),
        serde_json::json!({"messages": messages}),
    );
    let record = &report["live_says_working_failed_and_reach"];
    assert_eq!(record["state"]["fetches"], 1, "{label}: {record}");
    let after = record["after"].as_array().unwrap();
    assert_eq!(after.len(), cases.len(), "{label}");
    for ((m, expected), live) in cases.iter().zip(after) {
        let children = live["children"].as_array().unwrap();
        let shown: Vec<&Value> = children.iter().map(|c| &c["text"]).collect();
        assert_eq!(
            Value::from_iter(shown.into_iter().cloned()),
            *expected,
            "{label}: {m}"
        );
        // Markup in an error or a reason is text: no element is made of it.
        for child in children {
            assert_eq!(child["elements"], 0, "{label}: {m}: {live}");
        }
    }
}

#[test]
fn live_says_stopped() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let label = "live: says stopped";
    let report = run_live(
        label,
        "live_says_stopped",
        std::slice::from_ref(&d1.value),
        Value::Null,
    );
    let record = &report["live_says_stopped"];
    // Nothing held yet: the first answer is being worked out.
    assert_eq!(record["following"], labels(FIRST, ""), "{label}");
    assert_eq!(record["stopped"], labels(STOPPED, ""), "{label}");
    // The answer fetched before the stream failed is drawn; the label stands.
    let answered = &record["answered"];
    assert_eq!(answered["labels"], labels(STOPPED, ""), "{label}");
    check_live_drew(label, answered, &d1);
    assert_eq!(record["again"], labels(STOPPED, ""), "{label}");
    // The stream comes back by itself: its message's label replaces the stopped one.
    let back = &record["back"];
    assert_eq!(back["labels"], labels(FOLLOWING, ""), "{label}");
    assert_eq!(back["fetches"], 1, "{label}: {back}");
    let working = &record["working"];
    assert_eq!(working["labels"], labels(WORKING, REACH_WORKING), "{label}");
    assert_eq!(working["fetches"], 1, "{label}: {working}");
    // Back after another failure, naming an answer not held: it is fetched, and the page
    // is said current only once it is drawn.
    let unheld = &record["unheld"];
    assert_eq!(unheld["fetches"], 2, "{label}: {unheld}");
    assert_eq!(unheld["labels"], labels(WORKING, ""), "{label}");
    let drawn = &record["drawn"];
    assert_eq!(drawn["labels"], labels(FOLLOWING, REACH_IN), "{label}");
    check_requests(label, drawn, &Value::Array(Vec::new()));
}

#[test]
fn live_is_not_current_until_drawn() {
    if !node_available() {
        return;
    }
    let (d1, d2) = (first_description(), second_description());
    let label = "live: not current until drawn";
    let report = run_live(
        label,
        "live_is_not_current_until_drawn",
        &[d1.value.clone(), d2.value.clone()],
        Value::Null,
    );
    let r = &report["live_is_not_current_until_drawn"];
    let expected = [
        ("first_asked", labels(FIRST, "")),
        ("first_failed", labels(FIRST, "")),
        ("first_failed_later", labels(FIRST, "")),
        ("first_drawn", labels(FOLLOWING, "")),
        ("held_reach_working", labels(FOLLOWING, REACH_WORKING)),
        ("second_asked", labels(WORKING, REACH_WORKING)),
        ("second_drawn", labels(FOLLOWING, REACH_IN)),
        // The reach's line speaks of answer 2, held, until another is drawn.
        ("third_asked", labels(WORKING, REACH_IN)),
        ("third_failed", labels(WORKING, REACH_IN)),
        ("third_failed_later", labels(WORKING, REACH_IN)),
        ("fourth_asked", labels(WORKING, REACH_IN)),
    ];
    for (when, said) in expected {
        assert_eq!(r[when], said, "{label}: {when}: {r}");
    }
    let last = &r["fourth_drawn"];
    assert_eq!(last["labels"], labels(FOLLOWING, ""), "{label}: {last}");
    assert_eq!(last["fetches"], 5, "{label}: {last}");
    check_live_drew(label, last, &d1);
}

#[test]
fn live_holds_the_header_s_number() {
    if !node_available() {
        return;
    }
    let d1 = first_description();
    let label = "live: holds the header's number";
    let report = run_live(
        label,
        "live_holds_the_header_s_number",
        std::slice::from_ref(&d1.value),
        Value::Null,
    );
    let state = &report["live_holds_the_header_s_number"];
    // Asked for 2, given 3: a message naming 3 fetches nothing, and 3 is current.
    assert_eq!(state["fetches"], 1, "{label}: {state}");
    assert_eq!(state["labels"], labels(FOLLOWING, ""), "{label}: {state}");
    check_live_drew(label, state, &d1);
}

#[test]
fn live_writes_only_what_changes() {
    if !node_available() {
        return;
    }
    let label = "live: writes only what changes";
    let messages = [
        message("following", Some(1), Some("in"), None),
        message("working", Some(1), None, None),
    ];
    let report = run_live(
        label,
        "live_writes_only_what_changes",
        std::slice::from_ref(&first_description().value),
        serde_json::json!({"messages": messages}),
    );
    let after = &report["live_writes_only_what_changes"];
    // Each message sent twice: a line is written once when its text changes, else never.
    assert_eq!(
        *after,
        serde_json::json!([
            {"labels": [FOLLOWING, REACH_IN], "writes": [0, 1]},
            {"labels": [WORKING, ""], "writes": [1, 1]},
        ]),
        "{label}"
    );
}

#[test]
fn live_code_is_text() {
    if !node_available() {
        return;
    }
    let line = "x = '<b>&\"</script>\u{2028}'";
    let data = one_file(&format!("{line}\n"));
    let d = serde_json::to_value(describe(&data)).unwrap();
    let label = "live: code is text";
    let report = run_live(
        label,
        "live_code_is_text",
        std::slice::from_ref(&d),
        serde_json::json!({"choose": "a.txt"}),
    );
    let record = &report["live_code_is_text"];
    assert_eq!(record["selected"], "a.txt", "{label}: {record}");
    assert_eq!(
        record["code"],
        serde_json::json!([["1", "", line]]),
        "{label}"
    );
}

// -------------------------------------------------------------------------------------
// The lines the page is given: it draws the rows of the description's `lines` and the
// steps of `through`, and adds no two numbers.

/// A line from `from` to `to` with counts `[call, inherits, other, import, implied]`.
fn line(from: &str, to: &str, counts: [u32; 5]) -> Line {
    let [call, inherits, other, import, implied] = counts;
    Line {
        from: from.to_string(),
        to: to.to_string(),
        call,
        inherits,
        other,
        import,
        implied,
    }
}

fn given_lines(between: Vec<Line>, unfollowed: &[(&str, u32)]) -> Lines {
    Lines {
        between,
        unfollowed: unfollowed
            .iter()
            .map(|(address, n)| (address.to_string(), *n))
            .collect(),
        not_certain: Vec::new(),
        not_yet: Vec::new(),
    }
}

/// The definitions of the tree "Kinds", with `a` and `b` as the paths of its two files.
/// Drawn, they are numbered: the blocks `a` 0 and `b` 1, then `Base` 2, `Base.__init__`
/// 3, `f` 4, `Sub` 5, `Sub.run` 6 and `make` 7.
fn kinds_defs(a: &str, b: &str) -> Vec<sorcerer_leyline_city::Def> {
    let at = |path: &str, name: &str| format!("{path}:{name}");
    vec![
        module(a, 1),
        def(&at(a, "Base"), Some(a), 10),
        def(&at(a, "Base.__init__"), Some(&at(a, "Base")), 10),
        def(&at(a, "f"), Some(a), 10),
        module(b, 1),
        def(&at(b, "Sub"), Some(b), 10),
        def(&at(b, "Sub.run"), Some(&at(b, "Sub")), 10),
        def(&at(b, "make"), Some(b), 10),
    ]
}

/// The lines of the tree "Kinds": `b` imports `a`, `Base` and `f`; `Sub` inherits `Base`
/// and implies `Base.__init__`; `Sub.run` calls `f` and names it otherwise; `make` calls
/// `Base` and implies `Base.__init__`, and has `unfollowed` names not followed.
fn kinds_lines(a: &str, b: &str, unfollowed: u32) -> Lines {
    let at = |path: &str, name: &str| format!("{path}:{name}");
    let (base, init, f) = (at(a, "Base"), at(a, "Base.__init__"), at(a, "f"));
    let (sub, run, make) = (at(b, "Sub"), at(b, "Sub.run"), at(b, "make"));
    given_lines(
        vec![
            line(b, a, [0, 0, 0, 1, 0]),
            line(b, &base, [0, 0, 0, 1, 0]),
            line(b, &f, [0, 0, 0, 1, 0]),
            line(&sub, &base, [0, 1, 0, 0, 0]),
            line(&sub, &init, [0, 0, 0, 0, 1]),
            line(&run, &f, [1, 0, 1, 0, 0]),
            line(&make, &base, [1, 0, 0, 0, 0]),
            line(&make, &init, [0, 0, 0, 0, 1]),
        ],
        &[(&make, unfollowed)],
    )
}

/// The tree "Kinds" with `lines`.
fn kinds_with(lines: Option<Lines>) -> sorcerer_leyline_city::Description {
    let defs = kinds_defs("a.py", "b.py");
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = lines;
    describe(&data)
}

fn kinds() -> sorcerer_leyline_city::Description {
    kinds_with(Some(kinds_lines("a.py", "b.py", 1)))
}

/// The harness's record of each action of `actions` on the page of `first`, which is
/// given `give` by the actions that give. It ran to the end and wrote nothing to the
/// console.
fn lines_shown(
    label: &str,
    first: &sorcerer_leyline_city::Description,
    give: &[Value],
    actions: Value,
) -> Vec<Value> {
    let report = run_give(
        label,
        "lines_shown",
        &page(first),
        give,
        serde_json::json!({ "actions": actions }),
    );
    check_console(label, &report);
    report["lines_shown"].as_array().unwrap().clone()
}

/// Whether the texts of the selection in `record` include `line`.
fn says(record: &Value, line: &str) -> bool {
    strings(&record["selection"]).iter().any(|s| s == line)
}

#[test]
fn from_far_the_page_draws_the_rows_of_areas() {
    if !node_available() {
        return;
    }
    // "Areas": the districts "", "app" and "pkg", the blocks app/b.py and pkg/a.py. One
    // row of areas, from the district app (kind 0, number 1) to the district pkg (kind 0,
    // number 2): uses 4, call 2, inherits 1, other 1, import 3.
    let defs = kinds_defs("pkg/a.py", "app/b.py");
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = Some(kinds_lines("pkg/a.py", "app/b.py", 1));
    let label = "from far: areas";
    let records = lines_shown(
        label,
        &describe(&data),
        &[],
        serde_json::json!([
            ["far"],
            ["kind", "import"],
            ["kind", "inherits"],
            ["kind", "uses"],
            ["near"]
        ]),
    );
    assert_eq!(records[0]["level"], "blocks", "{label}");
    assert_eq!(records[0]["kind_hidden"], false, "{label}");
    assert_eq!(
        records[0]["lines"],
        serde_json::json!([["app", "pkg", 4]]),
        "{label}"
    );
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([["app", "pkg", 3]]),
        "{label}"
    );
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([["app", "pkg", 1]]),
        "{label}"
    );
    assert_eq!(
        records[3]["lines"],
        serde_json::json!([["app", "pkg", 4]]),
        "{label}"
    );
    // Nearer, with nothing chosen, no line of use.
    assert_ne!(records[4]["level"], "blocks", "{label}");
    assert_eq!(records[4]["lines"], serde_json::json!([]), "{label}");

    // "Beside": main.py beside the folder pkg. One row, from the block main.py (kind 1,
    // number 0) to the district pkg (kind 0, number 1), uses 1.
    let defs = vec![
        module("main.py", 1),
        def("main.py:run", Some("main.py"), 10),
        module("pkg/a.py", 1),
        def("pkg/a.py:f", Some("pkg/a.py"), 10),
    ];
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = Some(given_lines(
        vec![line("main.py:run", "pkg/a.py:f", [1, 0, 0, 0, 0])],
        &[],
    ));
    let label = "from far: beside";
    let records = lines_shown(label, &describe(&data), &[], serde_json::json!([["far"]]));
    assert_eq!(
        records[0]["lines"],
        serde_json::json!([["main.py", "pkg", 1]]),
        "{label}"
    );
}

#[test]
fn a_chosen_file_draws_its_rows_of_files() {
    if !node_available() {
        return;
    }
    // "Kinds" has one row of files, from b.py (1) to a.py (0): uses 4, import 3.
    let label = "a chosen file";
    let records = lines_shown(
        label,
        &kinds(),
        &[],
        serde_json::json!([
            ["far"],
            ["select", "b.py"],
            ["kind", "import"],
            ["kind", "uses"],
            ["select", "a.py"],
            ["select", "b.py:make"]
        ]),
    );
    assert_eq!(records[1]["level"], "blocks", "{label}");
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([["b.py", "a.py", 4]]),
        "{label}"
    );
    assert!(
        says(&records[1], "lines of uses: 0 in, 1 out"),
        "{label}: {}",
        records[1]
    );
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([["b.py", "a.py", 3]]),
        "{label}"
    );
    assert!(
        says(&records[2], "lines of import: 0 in, 1 out"),
        "{label}: {}",
        records[2]
    );
    assert_eq!(
        records[4]["lines"],
        serde_json::json!([["b.py", "a.py", 4]]),
        "{label}"
    );
    assert!(
        says(&records[4], "lines of uses: 1 in, 0 out"),
        "{label}: {}",
        records[4]
    );
    // A building chosen from far draws no line: it is not drawn there.
    assert_eq!(records[5]["lines"], serde_json::json!([]), "{label}");
}

#[test]
fn a_chosen_building_draws_every_row_into_it_and_out_of_it() {
    if !node_available() {
        return;
    }
    let label = "a chosen building";
    let records = lines_shown(
        label,
        &kinds(),
        &[],
        serde_json::json!([
            ["near"],
            ["select", "a.py:Base"],
            ["select", "a.py:Base.__init__"],
            ["select", "b.py:Sub.run"],
            ["select", null]
        ]),
    );
    assert_ne!(records[1]["level"], "blocks", "{label}");
    // Into Base (2): [1, 2] has only an import, so no uses; [5, 2] and [7, 2] use it once.
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([["b.py:Sub", "a.py:Base", 1], ["b.py:make", "a.py:Base", 1]]),
        "{label}"
    );
    assert!(
        says(&records[1], "lines of uses: 2 in, 0 out"),
        "{label}: {}",
        records[1]
    );
    // Into Base.__init__ (3): two rows with only an implied use, drawn with that count;
    // they are no line of uses.
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([
            ["b.py:Sub", "a.py:Base.__init__", 1],
            ["b.py:make", "a.py:Base.__init__", 1]
        ]),
        "{label}"
    );
    assert!(
        says(&records[2], "lines of uses: 0 in, 0 out"),
        "{label}: {}",
        records[2]
    );
    // Out of Sub.run (6): [6, 4], uses 2.
    assert_eq!(
        records[3]["lines"],
        serde_json::json!([["b.py:Sub.run", "a.py:f", 2]]),
        "{label}"
    );
    assert_eq!(records[4]["lines"], serde_json::json!([]), "{label}");
}

#[test]
fn the_control_shows_one_kind() {
    if !node_available() {
        return;
    }
    let label = "the control";
    let records = lines_shown(
        label,
        &kinds(),
        &[],
        serde_json::json!([
            ["near"],
            ["select", "b.py"],
            ["kind", "import"],
            ["kind", "call"],
            ["select", "b.py:Sub.run"],
            ["kind", "other"],
            ["kind", "inherits"],
            ["select", "b.py:Sub"],
            ["kind", "nothing"]
        ]),
    );
    // Out of b.py (1) only imports: nothing of uses, the three rows of import.
    assert_eq!(records[1]["lines"], serde_json::json!([]), "{label}");
    assert_eq!(records[2]["answer"], true, "{label}");
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([
            ["b.py", "a.py", 1],
            ["b.py", "a.py:Base", 1],
            ["b.py", "a.py:f", 1]
        ]),
        "{label}"
    );
    assert_eq!(records[3]["lines"], serde_json::json!([]), "{label}");
    assert_eq!(
        records[4]["lines"],
        serde_json::json!([["b.py:Sub.run", "a.py:f", 1]]),
        "{label}"
    );
    assert_eq!(
        records[5]["lines"],
        serde_json::json!([["b.py:Sub.run", "a.py:f", 1]]),
        "{label}"
    );
    assert_eq!(records[6]["lines"], serde_json::json!([]), "{label}");
    // Out of Sub (5): the row that inherits, and the row with only an implied use.
    let sub = serde_json::json!([
        ["b.py:Sub", "a.py:Base", 1],
        ["b.py:Sub", "a.py:Base.__init__", 1]
    ]);
    assert_eq!(records[7]["lines"], sub, "{label}");
    // A value that is none of the five is let be.
    assert_eq!(records[8]["answer"], false, "{label}");
    assert_eq!(records[8]["lines"], sub, "{label}");
}

/// The tree "Chains" in `c.py`: `m1`, `m2` and `q` call `c`, `top` calls `m1` and `m2`,
/// `p` calls `q` and `q` calls `p`; `c` changed. `before` gives, for `m1`, `m2`, `p`,
/// `q` and `top`, the definition each was reached through.
fn chains(before: [&str; 5]) -> sorcerer_leyline_city::Description {
    let at = |name: &str| format!("c.py:{name}");
    let mut defs = vec![module("c.py", 1)];
    for name in ["c", "m1", "m2", "top", "p", "q"] {
        defs.push(def(&at(name), Some("c.py"), 10));
    }
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("c.py:c", "body_changed", None)],
    );
    let users = ["m1", "m2", "p", "q", "top"]
        .iter()
        .zip(before)
        .map(|(name, before)| User {
            address: at(name),
            direct: before == "c",
            through: Some(at(before)),
        })
        .collect();
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: vec![(at("c"), users)],
        ..Reach::default()
    });
    let call = [1, 0, 0, 0, 0];
    data.lines = Some(given_lines(
        vec![
            line(&at("m1"), &at("c"), call),
            line(&at("m2"), &at("c"), call),
            line(&at("p"), &at("q"), call),
            line(&at("q"), &at("c"), call),
            line(&at("q"), &at("p"), call),
            line(&at("top"), &at("m1"), call),
            line(&at("top"), &at("m2"), call),
        ],
        &[],
    ));
    describe(&data)
}

#[test]
fn a_chosen_reached_definition_draws_its_chain_to_the_cause() {
    if !node_available() {
        return;
    }
    let d = chains(["c", "c", "q", "c", "m1"]);
    let cause = &serde_json::to_value(&d).unwrap()["reach"]["causes"][0];
    assert_eq!(
        cause["through"],
        serde_json::json!(["c.py:c", "c.py:c", "c.py:q", "c.py:c", "c.py:m1"]),
        "the fixture is as meant"
    );
    let label = "a chain to the cause";
    let records = lines_shown(
        label,
        &d,
        &[],
        serde_json::json!([
            ["near"],
            ["select", "c.py:top"],
            ["select", "c.py:q"],
            ["select", "c.py:p"],
            ["far"]
        ]),
    );
    // The rows of top, then its chain: top through m1, m1 through the cause c. A step has
    // no count.
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([
            ["c.py:top", "c.py:m1", 1],
            ["c.py:top", "c.py:m2", 1],
            ["c.py:top", "c.py:m1", null],
            ["c.py:m1", "c.py:c", null]
        ]),
        "{label}"
    );
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([
            ["c.py:p", "c.py:q", 1],
            ["c.py:q", "c.py:c", 1],
            ["c.py:q", "c.py:p", 1],
            ["c.py:q", "c.py:c", null]
        ]),
        "{label}"
    );
    assert_eq!(
        records[3]["lines"],
        serde_json::json!([
            ["c.py:p", "c.py:q", 1],
            ["c.py:q", "c.py:p", 1],
            ["c.py:p", "c.py:q", null],
            ["c.py:q", "c.py:c", null]
        ]),
        "{label}"
    );
    for record in &records[1..4] {
        assert!(
            !says(record, "the chain leaves what is drawn"),
            "{label}: {record}"
        );
    }
    // From far no building is drawn, nor any step between two.
    assert_eq!(records[4]["lines"], serde_json::json!([]), "{label}");
}

#[test]
fn a_chain_that_rings_stops() {
    if !node_available() {
        return;
    }
    // A wrong description: p reached through q, and q through p.
    let label = "a chain that rings";
    let records = lines_shown(
        label,
        &chains(["c", "c", "q", "p", "m1"]),
        &[],
        serde_json::json!([["near"], ["select", "c.py:p"], ["select", "c.py:q"]]),
    );
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([
            ["c.py:p", "c.py:q", 1],
            ["c.py:q", "c.py:p", 1],
            ["c.py:p", "c.py:q", null]
        ]),
        "{label}"
    );
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([
            ["c.py:p", "c.py:q", 1],
            ["c.py:q", "c.py:c", 1],
            ["c.py:q", "c.py:p", 1],
            ["c.py:q", "c.py:p", null]
        ]),
        "{label}"
    );
}

#[test]
fn a_chain_that_leaves_what_is_drawn_stops_and_says_so() {
    if !node_available() {
        return;
    }
    // Under src only: h was reached through other/b.py:k, which is not drawn.
    let defs = vec![
        module("src/a.py", 1),
        def("src/a.py:f", Some("src/a.py"), 10),
        def("src/a.py:g", Some("src/a.py"), 10),
        def("src/a.py:h", Some("src/a.py"), 10),
        def("src/a.py:i", Some("src/a.py"), 10),
        module("other/b.py", 1),
        def("other/b.py:k", Some("other/b.py"), 10),
    ];
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("src/a.py:f", "body_changed", None)],
    );
    data.within = Some("src".to_string());
    let reached = |address: &str, direct: bool, before: &str| User {
        address: address.to_string(),
        direct,
        through: Some(before.to_string()),
    };
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: vec![(
            "src/a.py:f".to_string(),
            vec![
                reached("src/a.py:g", true, "src/a.py:f"),
                reached("other/b.py:k", true, "src/a.py:f"),
                reached("src/a.py:h", false, "other/b.py:k"),
                reached("src/a.py:i", false, "src/a.py:h"),
            ],
        )],
        ..Reach::default()
    });
    let call = [1, 0, 0, 0, 0];
    data.lines = Some(given_lines(
        vec![
            line("other/b.py:k", "src/a.py:f", call),
            line("src/a.py:g", "src/a.py:f", call),
            line("src/a.py:h", "other/b.py:k", call),
            line("src/a.py:i", "src/a.py:h", call),
        ],
        &[],
    ));
    let d = describe(&data);
    let cause = &serde_json::to_value(&d).unwrap()["reach"]["causes"][0];
    assert_eq!(
        cause["through"],
        serde_json::json!(["src/a.py:f", null, "src/a.py:h"]),
        "the fixture is as meant"
    );
    let label = "a chain that leaves";
    let records = lines_shown(
        label,
        &d,
        &[],
        serde_json::json!([
            ["near"],
            ["select", "src/a.py:i"],
            ["select", "src/a.py:h"],
            ["select", "src/a.py:g"]
        ]),
    );
    let leaves = "the chain leaves what is drawn";
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([
            ["src/a.py:i", "src/a.py:h", 1],
            ["src/a.py:i", "src/a.py:h", null]
        ]),
        "{label}"
    );
    assert!(says(&records[1], leaves), "{label}: {}", records[1]);
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([["src/a.py:i", "src/a.py:h", 1]]),
        "{label}"
    );
    assert!(says(&records[2], leaves), "{label}: {}", records[2]);
    // g's chain reaches the cause.
    assert_eq!(
        records[3]["lines"],
        serde_json::json!([
            ["src/a.py:g", "src/a.py:f", 1],
            ["src/a.py:g", "src/a.py:f", null]
        ]),
        "{label}"
    );
    assert!(!says(&records[3], leaves), "{label}: {}", records[3]);
}

#[test]
fn the_panel_says_what_could_not_be_followed() {
    if !node_available() {
        return;
    }
    let label = "what could not be followed";
    let records = lines_shown(
        label,
        &kinds_with(Some(kinds_lines("a.py", "b.py", 3))),
        &[],
        serde_json::json!([["near"], ["select", "b.py:make"], ["select", "a.py:f"]]),
    );
    let line = "3 names here could not be followed.";
    assert!(says(&records[1], line), "{label}: {}", records[1]);
    assert!(
        says(&records[1], "lines of uses: 0 in, 1 out"),
        "{label}: {}",
        records[1]
    );
    assert!(!says(&records[2], line), "{label}: {}", records[2]);
}

#[test]
fn one_name_not_followed_is_singular() {
    if !node_available() {
        return;
    }
    let label = "one name not followed";
    let records = lines_shown(
        label,
        &kinds(),
        &[],
        serde_json::json!([["near"], ["select", "b.py:make"]]),
    );
    let one = "1 name here could not be followed.";
    assert!(says(&records[1], one), "{label}: {}", records[1]);
    assert!(
        !says(&records[1], "1 names here could not be followed."),
        "{label}: {}",
        records[1]
    );
}

#[test]
fn the_panel_counts_rows_and_adds_no_two() {
    if !node_available() {
        return;
    }
    // "Kinds" with make calling f twice: into f (4) come [1, 4] (an import), [6, 4] (uses
    // 2: a call and another use) and [7, 4] (uses 2: two calls).
    let mut lines = kinds_lines("a.py", "b.py", 1);
    lines
        .between
        .push(line("b.py:make", "a.py:f", [2, 0, 0, 0, 0]));
    let label = "the panel counts rows";
    let records = lines_shown(
        label,
        &kinds_with(Some(lines)),
        &[],
        serde_json::json!([
            ["near"],
            ["select", "a.py:f"],
            ["kind", "call"],
            ["kind", "import"]
        ]),
    );
    assert_eq!(
        records[1]["lines"],
        serde_json::json!([["b.py:Sub.run", "a.py:f", 2], ["b.py:make", "a.py:f", 2]]),
        "{label}"
    );
    // Two rows, whatever their counts add to.
    assert!(
        says(&records[1], "lines of uses: 2 in, 0 out"),
        "{label}: {}",
        records[1]
    );
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([["b.py:Sub.run", "a.py:f", 1], ["b.py:make", "a.py:f", 2]]),
        "{label}"
    );
    assert!(
        says(&records[2], "lines of call: 2 in, 0 out"),
        "{label}: {}",
        records[2]
    );
    assert_eq!(
        records[3]["lines"],
        serde_json::json!([["b.py", "a.py:f", 1]]),
        "{label}"
    );
    assert!(
        says(&records[3], "lines of import: 1 in, 0 out"),
        "{label}: {}",
        records[3]
    );
}

/// "Kinds" with `make` added and `Sub.run` changed: `make` has no lines; `Sub.run`'s are
/// not certain; the lines of a.py's things out could not be had, so they are not known.
/// At the working folder when `folder`.
fn kinds_not_known(folder: bool) -> sorcerer_leyline_city::Description {
    let b = kinds_defs("a.py", "b.py");
    let a: Vec<sorcerer_leyline_city::Def> = b
        .iter()
        .filter(|d| d.address != "b.py:make")
        .cloned()
        .collect();
    let mut data = input(
        a,
        b,
        vec![
            item("b.py:make", "added", None),
            item("b.py:Sub.run", "body_changed", None),
        ],
    );
    if folder {
        data.folder = Some(Folder {
            base: "0123456789abcdef0123456789abcdef01234567".to_string(),
            held: Vec::new(),
            broken: Vec::new(),
        });
    }
    let mut lines = kinds_lines("a.py", "b.py", 0);
    lines.between.retain(|l| l.from != "b.py:make");
    lines.unfollowed.clear();
    lines.not_certain = owned(&["b.py:Sub.run"]);
    lines.not_yet = owned(&[
        "a.py",
        "a.py:Base",
        "a.py:Base.__init__",
        "a.py:f",
        "b.py:make",
    ]);
    data.lines = Some(lines);
    describe(&data)
}

#[test]
fn the_panel_says_whose_uses_are_not_known() {
    if !node_available() {
        return;
    }
    let folder = kinds_not_known(true);
    assert!(folder.base.is_some(), "the fixture is as meant");
    let actions = serde_json::json!([
        ["near"],
        ["select", "b.py:make"],
        ["select", "a.py:f"],
        ["select", "b.py:Sub.run"]
    ]);
    let (added, unknown) = (
        "It has no lines until it is committed.",
        "What it uses is not known.",
    );
    let changed = "Its lines are those of the last commit and may have changed.";
    let label = "not known at the working folder";
    let records = lines_shown(label, &folder, &[], actions.clone());
    assert!(says(&records[1], added), "{label}: {}", records[1]);
    assert!(!says(&records[1], unknown), "{label}: {}", records[1]);
    // What its uses are is not known: how many lines go out of it is not said.
    for record in &records[1..3] {
        for text in strings(&record["selection"]) {
            assert!(!text.contains(" out"), "{label}: {record}");
        }
    }
    assert!(
        says(&records[1], "lines of uses: 0 in"),
        "{label}: {}",
        records[1]
    );
    assert!(says(&records[2], unknown), "{label}: {}", records[2]);
    assert!(
        says(&records[2], "lines of uses: 1 in"),
        "{label}: {}",
        records[2]
    );
    assert!(says(&records[3], changed), "{label}: {}", records[3]);
    assert!(!says(&records[3], unknown), "{label}: {}", records[3]);
    assert!(
        says(&records[3], "lines of uses: 0 in, 1 out"),
        "{label}: {}",
        records[3]
    );

    // Between two commits, an added definition in `not_yet` is one whose uses are not
    // known: nothing will commit it.
    let label = "not known between two commits";
    let records = lines_shown(label, &kinds_not_known(false), &[], actions);
    assert!(says(&records[1], unknown), "{label}: {}", records[1]);
    assert!(!says(&records[1], added), "{label}: {}", records[1]);
}

/// "Kinds" and a third file, `c.hs` with `g` and `h`, of a language with no dependency
/// half: the reach marks its block not known, and nothing of it is in `not_yet`. The
/// lines are those of "Kinds" and `more`.
fn kinds_and_a_file_not_known(more: Vec<Line>) -> sorcerer_leyline_city::Description {
    let mut defs = kinds_defs("a.py", "b.py");
    let mut other = vec![
        module("c.hs", 1),
        def("c.hs:g", Some("c.hs"), 10),
        def("c.hs:h", Some("c.hs"), 10),
    ];
    for d in &mut other {
        d.language = "hs".to_string();
    }
    defs.extend(other);
    let mut data = input(defs.clone(), defs, vec![]);
    data.files = 3;
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: Vec::new(),
        unattributed: Vec::new(),
        cannot_speak_for: Vec::new(),
        languages: vec![
            language("py", "ok", None, &[]),
            language("hs", "none", Some("no half"), &[]),
        ],
        inputs_changed: Vec::new(),
    });
    let mut lines = kinds_lines("a.py", "b.py", 0);
    lines.unfollowed.clear();
    lines.between.extend(more);
    data.lines = Some(lines);
    let description = describe(&data);
    let reach = description.reach.as_ref().unwrap();
    assert_eq!(reach.not_known, ["c.hs"], "the fixture is as meant");
    assert!(
        description.lines.as_ref().unwrap().not_yet.is_empty(),
        "the fixture is as meant"
    );
    description
}

#[test]
fn a_building_of_a_file_not_known_with_no_row_uses_what_is_not_known() {
    if !node_available() {
        return;
    }
    let label = "a building of a file not known";
    let records = lines_shown(
        label,
        &kinds_and_a_file_not_known(Vec::new()),
        &[],
        serde_json::json!([["near"], ["select", "c.hs:g"]]),
    );
    // No row starts in c.hs: what g uses is not known, and no count of lines out is said.
    assert!(
        says(&records[1], "What it uses is not known."),
        "{label}: {}",
        records[1]
    );
    assert!(
        says(&records[1], "lines of uses: 0 in"),
        "{label}: {}",
        records[1]
    );
    for text in strings(&records[1]["selection"]) {
        assert!(!text.contains(" out"), "{label}: {}", records[1]);
    }
}

#[test]
fn a_block_not_known_with_no_row_uses_what_is_not_known() {
    if !node_available() {
        return;
    }
    let label = "a block not known";
    let records = lines_shown(
        label,
        &kinds_and_a_file_not_known(Vec::new()),
        &[],
        serde_json::json!([["near"], ["select", "c.hs"], ["far"]]),
    );
    for record in &records[1..3] {
        assert!(
            says(record, "What it uses is not known."),
            "{label}: {record}"
        );
        assert!(says(record, "lines of uses: 0 in"), "{label}: {record}");
        for text in strings(&record["selection"]) {
            assert!(!text.contains(" out"), "{label}: {record}");
        }
    }
}

#[test]
fn a_file_not_known_that_starts_a_row_is_counted() {
    if !node_available() {
        return;
    }
    // g calls f: a row starts in c.hs, so its things are counted as any other.
    let label = "a file not known that starts a row";
    let records = lines_shown(
        label,
        &kinds_and_a_file_not_known(vec![line("c.hs:g", "a.py:f", [1, 0, 0, 0, 0])]),
        &[],
        serde_json::json!([
            ["near"],
            ["select", "c.hs:h"],
            ["select", "c.hs:g"],
            ["select", "c.hs"]
        ]),
    );
    let unknown = "What it uses is not known.";
    // h has no row, g one out to f, and the block none at this level.
    let counts = [
        "lines of uses: 0 in, 0 out",
        "lines of uses: 0 in, 1 out",
        "lines of uses: 0 in, 0 out",
    ];
    for (record, count) in records[1..4].iter().zip(counts) {
        assert!(says(record, count), "{label}: {record}");
        assert!(!says(record, unknown), "{label}: {record}");
    }
}

#[test]
fn a_description_without_lines_draws_as_before() {
    if !node_available() {
        return;
    }
    let d = kinds_with(None);
    let mut older = serde_json::to_value(&d).unwrap();
    assert!(older["lines"].is_null(), "the fixture is as meant");
    older.as_object_mut().unwrap().remove("lines");
    let label = "without lines";
    let records = lines_shown(
        label,
        &d,
        std::slice::from_ref(&older),
        serde_json::json!([
            ["far"],
            ["select", "b.py"],
            ["near"],
            ["select", "a.py:Base"],
            ["kind", "import"],
            ["give", 0],
            ["select", "b.py"],
            ["far"]
        ]),
    );
    for record in &records {
        assert_eq!(record["lines"], serde_json::json!([]), "{label}: {record}");
        assert_eq!(record["kind_hidden"], true, "{label}: {record}");
        for text in strings(&record["selection"]) {
            assert!(!text.starts_with("lines of"), "{label}: {record}");
        }
    }
    // The panel of a.py:Base is the same with `"lines": null` and with no key.
    assert_eq!(records[5]["selection"], records[4]["selection"], "{label}");
    assert_eq!(
        records[4]["selection"],
        serde_json::json!(["a.py:Base", "function"]),
        "{label}"
    );
}

#[test]
fn a_new_answer_replaces_the_lines() {
    if !node_available() {
        return;
    }
    let second = kinds_with(Some(given_lines(
        vec![
            line("b.py", "a.py", [0, 0, 0, 1, 0]),
            line("b.py", "a.py:f", [0, 0, 0, 2, 0]),
        ],
        &[],
    )));
    let label = "a new answer";
    let records = lines_shown(
        label,
        &kinds(),
        &[
            serde_json::to_value(&second).unwrap(),
            serde_json::to_value(kinds_with(None)).unwrap(),
        ],
        serde_json::json!([
            ["near"],
            ["select", "b.py"],
            ["kind", "import"],
            ["give", 0],
            ["give", 1]
        ]),
    );
    assert_eq!(
        records[2]["lines"],
        serde_json::json!([
            ["b.py", "a.py", 1],
            ["b.py", "a.py:Base", 1],
            ["b.py", "a.py:f", 1]
        ]),
        "{label}"
    );
    // The choice and the kind are kept; the rows are the second's.
    assert_eq!(
        records[3]["lines"],
        serde_json::json!([["b.py", "a.py", 1], ["b.py", "a.py:f", 2]]),
        "{label}"
    );
    assert_eq!(records[3]["selection"][0], "b.py", "{label}");
    assert_eq!(records[4]["lines"], serde_json::json!([]), "{label}");
    assert_eq!(records[4]["kind_hidden"], true, "{label}");
}
