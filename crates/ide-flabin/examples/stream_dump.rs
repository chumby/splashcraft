//! Writes one stream of a binary FLA to a file: `stream_dump FILE.fla STREAM OUT`
//! (development aid).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("read");
    let c = ide_flabin::read_streams(&b).expect("ole");
    if a.len() < 4 {
        for s in &c.streams {
            println!("{}\t{}", s.path, s.data.len());
        }
        return;
    }
    let s = c.streams.iter().find(|s| s.path == a[2]).expect("stream");
    std::fs::write(&a[3], &s.data).expect("write");
}
