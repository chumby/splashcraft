//! Runs a JSFL script without a window and prints what it traced, then its error:
//! `run_script <file.jsfl>` (development aid: tries things out for the manual).

fn main() {
    let file = std::env::args().nth(1).expect("usage: run_script <file>");
    let script = std::fs::read_to_string(file).expect("the script");
    let out = ide_jsfl::run(&script, Box::new(ide_jsfl::LocalFiles));
    print!("{}", out.output);
    if let Some(e) = out.error {
        println!("ERROR {e}");
    }
}
