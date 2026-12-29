/// The start of each part of a file, as the game writes them.
fn gbx_file(body: &[u8]) -> Vec<u8> {
    let mut out = b"GBX\x06\x00BUUR".to_vec();
    gbx_numbers(&mut out, &[0x2400_3000, 0, 1, 0]);
    out.extend(body);
    out
}

fn gbx_numbers(out: &mut Vec<u8>, numbers: &[u32]) {
    numbers.iter().for_each(|n| out.extend(n.to_le_bytes()));
}

fn gbx_text(out: &mut Vec<u8>, text: &str) {
    gbx_numbers(out, &[text.len() as u32]);
    out.extend(text.as_bytes());
}

/// A small track: three checkpoints that turn left, right and left, and the finish line.
pub fn track_file() -> Vec<u8> {
    const BLOCKS: u32 = 0x0304_301f;
    const NEW: u32 = 0x4000_0000;
    let mut body = Vec::new();
    // The mark may stand somewhere else too.
    gbx_numbers(&mut body, &[BLOCKS, 7, BLOCKS]);
    for name in ["uid", "Stadium", "author"] {
        gbx_numbers(&mut body, &[NEW]);
        gbx_text(&mut body, name);
    }
    gbx_text(&mut body, "The track");
    gbx_numbers(&mut body, &[NEW]);
    gbx_text(&mut body, "Day");
    // The other two are known: Stadium and the author. Two texts came before.
    gbx_numbers(&mut body, &[NEW | 4, NEW | 5, 32, 32, 32, 0, 1, 6]);
    let mut block = |name: Option<&str>, known: u32, place: [u8; 4], flags: u32| {
        gbx_numbers(&mut body, &[NEW | known]);
        if let Some(name) = name {
            gbx_text(&mut body, name);
        }
        body.extend(place);
        gbx_numbers(&mut body, &[flags]);
    };
    block(Some("StadiumRoadMainCheckpoint"), 0, [1, 10, 2, 20], 0);
    block(Some("StadiumGrass"), 0, [0, 1, 1, 1], 0);
    // An empty place, which the game does not count.
    block(None, 8, [0, 1, 1, 1], u32::MAX);
    block(None, 8, [0, 2, 1, 1], 0);
    block(None, 7, [0, 11, 3, 21], 0);
    block(Some("StadiumPlatformCheckpointUp"), 0, [2, 12, 4, 22], 0);
    block(Some("StadiumRoadMainFinishLine"), 0, [3, 13, 5, 23], 0);
    gbx_file(&body)
}

/// Where this player was, each point 61 bytes long, or 17.
pub fn way_of(login: &str, points: &[(u32, [f32; 3])], size: usize) -> Vec<u8> {
    let count = points.len() as u32;
    let mut whole = Vec::new();
    gbx_numbers(&mut whole, &[0, 0, 0, 100, 0, size as u32 * count]);
    for (_, place) in points {
        let mut state = Vec::new();
        for metres in place {
            if size == 61 {
                state.extend(metres.to_le_bytes());
            } else {
                let steps = ((metres * 500.0) as u32 + 0x80_0000).to_le_bytes();
                state.extend([steps[2], steps[0], steps[1]]);
            }
        }
        state.resize(size, 0);
        whole.extend(state);
    }
    gbx_numbers(&mut whole, &[count, 0, size as u32, count]);
    points.iter().for_each(|(time, _)| gbx_numbers(&mut whole, &[*time]));
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut packed, &whole).unwrap();
    let packed = packed.finish().unwrap();
    let mut out = Vec::new();
    gbx_numbers(&mut out, &[0x0303_f006, 0, whole.len() as u32, packed.len() as u32]);
    out.extend(packed);
    gbx_numbers(&mut out, &[0x0309_200f]);
    gbx_text(&mut out, login);
    out
}

pub fn ways_file(ways: &[Vec<u8>]) -> Vec<u8> {
    gbx_file(&ways.concat())
}
