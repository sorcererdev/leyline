// Stand-in for `scip print --json` (the scip CLI binary was not downloaded).
// Reads an index.scip and prints the fields scip_compare.py needs, plus tool info.
use protobuf::Message;
use serde_json::json;

fn main() {
    let path = std::env::args().nth(1).expect("usage: scip2json index.scip");
    let bytes = std::fs::read(&path).unwrap();
    let idx = scip::types::Index::parse_from_bytes(&bytes).unwrap();
    let docs: Vec<_> = idx
        .documents
        .iter()
        .map(|d| {
            json!({
                "relative_path": d.relative_path,
                "occurrences": d.occurrences.iter().map(|o| json!({
                    "range": o.range, "symbol": o.symbol, "symbol_roles": o.symbol_roles
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let ti = &idx.metadata.tool_info;
    println!(
        "{}",
        json!({"tool": {"name": ti.name, "version": ti.version}, "project_root": idx.metadata.project_root, "documents": docs})
    );
}
