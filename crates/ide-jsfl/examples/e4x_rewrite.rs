//! Runs the E4X rewrite over JSFL files and says which it changed or couldn't read, and whether Boa
//! parses the result (a check on real scripts, such as legacy 5.5's own Commands).
//!
//!   cargo run -p ide-jsfl --example e4x_rewrite -- FILE.jsfl... [--show]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show = args.iter().any(|a| a == "--show");
    for path in args.iter().filter(|a| *a != "--show") {
        let src = match std::fs::read(path) {
            // Legacy 5.5's scripts are UTF-8 or Latin-1.
            Ok(b) => String::from_utf8(b.clone())
                .unwrap_or_else(|_| b.iter().map(|&c| c as char).collect()),
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        match ide_jsfl::e4x::rewrite(&ide_jsfl::preprocess(&src)) {
            Err(e) => println!("{path}: rewrite: {e}"),
            Ok(js) => {
                let parsed = boa_engine::Script::parse(
                    boa_engine::Source::from_bytes(&js),
                    None,
                    &mut boa_engine::Context::default(),
                );
                let state = match parsed {
                    Ok(_) => "parses".to_owned(),
                    Err(e) => format!("PARSE ERROR {e}"),
                };
                let changed = if js == src { "unchanged" } else { "rewritten" };
                println!("{path}: {changed}, {state}");
                if show && js != src {
                    println!("{js}");
                }
            }
        }
    }
}
