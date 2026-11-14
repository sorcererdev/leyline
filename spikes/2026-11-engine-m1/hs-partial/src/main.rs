// Spike: parse every tracked *.hs file of a repo and count error-bearing declarations.
// Usage: hs-partial <repo-dir>
use std::process::Command;

fn main() {
    let repo = std::env::args().nth(1).expect("usage: hs-partial <repo-dir>");
    let out = Command::new("git").args(["-C", &repo, "ls-files", "*.hs"]).output().unwrap();
    let files: Vec<String> = String::from_utf8(out.stdout).unwrap().lines().map(String::from).collect();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_haskell::LANGUAGE.into()).unwrap();

    let (mut parsed, mut files_err, mut decls, mut decls_err) = (0, 0, 0, 0);
    // (path, error declarations, total declarations, first few offending snippets)
    let mut per_file: Vec<(String, usize, usize, Vec<String>)> = vec![];
    for f in &files {
        let src = match std::fs::read(format!("{repo}/{f}")) { Ok(s) => s, Err(_) => continue };
        let tree = parser.parse(&src, None).unwrap();
        parsed += 1;
        let root = tree.root_node();
        let mut cur = root.walk();
        let mut n = 0usize;
        let mut e = 0usize;
        let mut snippets = vec![];
        for child in root.children(&mut cur) {
            if child.kind() != "declarations" { continue; }
            let mut c2 = child.walk();
            for d in child.children(&mut c2) {
                n += 1;
                if d.has_error() {
                    e += 1;
                    if snippets.len() < 3 {
                        let t = String::from_utf8_lossy(&src[d.start_byte()..d.end_byte()]);
                        let first = t.lines().next().unwrap_or("").chars().take(90).collect::<String>();
                        snippets.push(format!("L{} {} :: {}", d.start_position().row + 1, d.kind(), first));
                    }
                }
            }
        }
        if root.has_error() {
            files_err += 1;
            let mut st = vec![root];
            let mut shown = 0;
            while let Some(nd) = st.pop() {
                if (nd.is_error() || nd.is_missing()) && shown < 3 {
                    shown += 1;
                    let t = String::from_utf8_lossy(&src[nd.start_byte()..nd.end_byte().min(nd.start_byte() + 80)]);
                    println!("ERROR NODE in {f} L{} (parent {}): {:?}", nd.start_position().row + 1, nd.parent().map(|p| p.kind()).unwrap_or("-"), t);
                } else { for i in (0..nd.child_count()).rev() { st.push(nd.child(i).unwrap()); } }
            }
        }
        decls += n;
        decls_err += e;
        per_file.push((f.clone(), e, n, snippets));
    }
    println!("files parsed: {parsed}");
    println!("files with any error (root.has_error): {files_err}");
    println!("declarations: {decls}");
    println!("declarations with an error: {decls_err}");
    println!("declaration error rate: {:.2}%", 100.0 * decls_err as f64 / decls as f64);
    per_file.sort_by(|a, b| b.1.cmp(&a.1));
    println!("ten files with the most error declarations:");
    for (f, e, n, s) in per_file.iter().take(10) {
        println!("  {e}/{n} {f}");
        for x in s { println!("      {x}"); }
    }
}
