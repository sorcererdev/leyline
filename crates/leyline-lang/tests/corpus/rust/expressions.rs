//! Method chains, `match` arms, struct literals and macro calls, written for the
//! formatter test.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io::{self, BufRead, Read, Write};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug)]
pub enum Shape {
    Circle {
        center: Point,
        radius: i64,
    },
    Rectangle {
        top_left: Point,
        bottom_right: Point,
    },
    Polygon(Vec<Point>),
}

pub fn areas(shapes: &[Shape]) -> Vec<i64> {
    shapes
        .iter()
        .map(|shape| area(shape))
        .filter(|area| *area > 0)
        .map(|area| area * 2)
        .collect()
}

pub fn area(shape: &Shape) -> i64 {
    match shape {
        Shape::Circle { radius, .. } => 3 * radius * radius,
        Shape::Rectangle {
            top_left,
            bottom_right,
        } => (bottom_right.x - top_left.x) * (bottom_right.y - top_left.y),
        Shape::Polygon(points) if points.len() < 3 => 0,
        Shape::Polygon(points) => {
            points
                .windows(2)
                .map(|w| w[0].x * w[1].y - w[1].x * w[0].y)
                .sum::<i64>()
                / 2
        }
    }
}

pub fn unit_square() -> Shape {
    Shape::Rectangle {
        top_left: Point { x: 0, y: 0 },
        bottom_right: Point { x: 1, y: 1 },
    }
}

pub fn origin() -> Point {
    Point { x: 0, y: 0 }
}

pub fn report(shapes: &[Shape]) -> String {
    let total: i64 = areas(shapes).iter().sum();
    let names: BTreeSet<&str> = shapes
        .iter()
        .map(|s| match s {
            Shape::Circle { .. } => "circle",
            Shape::Rectangle { .. } => "rectangle",
            Shape::Polygon(_) => "polygon",
        })
        .collect();
    format!(
        "{} shapes ({}), total area {}, largest {:?}",
        shapes.len(),
        names.into_iter().collect::<Vec<_>>().join(", "),
        total,
        areas(shapes).into_iter().max()
    )
}

pub fn read_lines(input: &mut dyn BufRead) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        out.push(line.trim().to_string());
    }
    Ok(out)
}

pub fn write_all(out: &mut dyn Write, rows: &BTreeMap<String, Vec<i64>>) -> io::Result<()> {
    for (name, values) in rows {
        writeln!(
            out,
            "{name}: {}",
            values
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        )?;
    }
    Ok(())
}

pub fn queue_of(items: &[i64]) -> VecDeque<i64> {
    let seen: HashSet<i64> = items.iter().copied().collect();
    let counts: HashMap<i64, usize> = items.iter().fold(HashMap::new(), |mut m, i| {
        *m.entry(*i).or_insert(0) += 1;
        m
    });
    assert!(
        seen.len() <= items.len(),
        "more distinct items ({}) than items ({})",
        seen.len(),
        items.len()
    );
    let mut q: VecDeque<i64> = seen.into_iter().filter(|i| counts[i] > 1).collect();
    q.make_contiguous().sort();
    q
}

pub fn slurp(mut input: impl Read) -> io::Result<String> {
    let mut s = String::new();
    input.read_to_string(&mut s)?;
    Ok(s)
}

macro_rules! square {
    ($x:expr) => {
        $x * $x
    };
}

pub fn squares() -> Vec<i64> {
    vec![
        square!(1),
        square!(2),
        square!(3),
        square!(4),
        square!(5),
        square!(6),
        square!(7),
        square!(8),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_square_has_area_one() {
        assert_eq!(
            area(&unit_square()),
            1,
            "the unit square of {:?} and {:?}",
            origin(),
            Point { x: 1, y: 1 }
        );
    }
}
