// Deterministic test inputs (shared by the unit tests and the vector generator).
fn xorshift(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}

fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let words = [
        "the ",
        "quick ",
        "brown ",
        "fox ",
        "jumps ",
        "over ",
        "lazy ",
        "dog",
        ". ",
        "\n",
        "<tag attr=\"1\">",
        "</tag>",
    ];
    let mut text = Vec::new();
    while text.len() < 100_000 {
        text.extend_from_slice(words[(xorshift(&mut s) % words.len() as u64) as usize].as_bytes());
    }
    let random: Vec<u8> = (0..70_000).map(|_| xorshift(&mut s) as u8).collect();
    let mut runs = Vec::new();
    while runs.len() < 150_000 {
        let n = (xorshift(&mut s) % 400) as usize;
        let b = (xorshift(&mut s) % 3) as u8;
        runs.extend(std::iter::repeat_n(b, n));
    }
    let mut far = Vec::new();
    while far.len() < 200_000 {
        if far.len() > 40_000 && xorshift(&mut s).is_multiple_of(4) {
            let st = far.len() - 32_700 - (xorshift(&mut s) % 100) as usize;
            let n = 3 + (xorshift(&mut s) % 255) as usize;
            for k in 0..n {
                far.push(far[st + k]);
            }
        } else {
            far.push(b'a' + (xorshift(&mut s) % 7) as u8);
        }
    }
    let small: Vec<u8> = (0..300)
        .map(|_| b'a' + (xorshift(&mut s) % 3) as u8)
        .collect();
    vec![
        ("text", text),
        ("random", random),
        ("runs", runs),
        ("far", far),
        ("small", small),
    ]
}
