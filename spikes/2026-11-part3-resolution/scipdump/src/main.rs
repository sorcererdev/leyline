// Prints every field of an index.scip in protobuf text format (scip2json keeps only
// paths, ranges, symbols and roles). Used to diff two indexes completely.
// With --encodings, prints instead each document's position_encoding (including the
// default value, which text format leaves out) and the metadata's text_document_encoding.
use protobuf::{Enum, Message};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (enc, path) = match args.as_slice() {
        [_, flag, p] if flag == "--encodings" => (true, p.clone()),
        [_, p] => (false, p.clone()),
        _ => panic!("usage: scipdump [--encodings] index.scip"),
    };
    let bytes = std::fs::read(&path).unwrap();
    let idx = scip::types::Index::parse_from_bytes(&bytes).unwrap();
    if enc {
        let m = idx.metadata.text_document_encoding.enum_value_or_default();
        println!("metadata.text_document_encoding = {:?} ({})", m, m.value());
        for d in &idx.documents {
            let p = d.position_encoding.enum_value_or_default();
            println!("{}: position_encoding = {:?} ({}), language = {:?}", d.relative_path, p, p.value(), d.language);
        }
    } else {
        print!("{}", protobuf::text_format::print_to_string_pretty(&idx));
    }
}
