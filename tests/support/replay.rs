const REPLAY_PART: u32 = 0x0309_3000;
const CHECKPOINTS_PART: u32 = 0x0309_200b;

/// A small replay, laid out like those of the game.
pub fn replay_file(uid: &str, login: &str, checkpoints: &[u32], packed: bool) -> Vec<u8> {
    let int = |v: u32| v.to_le_bytes().to_vec();
    let text = |s: &str| [int(s.len() as u32), s.into()].concat();
    let id = |s: &str| [int(0x4000_0000), text(s)].concat();
    let time = *checkpoints.last().unwrap();
    let summary =
        [int(7), int(3), id(uid), id("Stadium"), id("author"), int(time), text("$f00X"), text(login)].concat();
    let header = [int(1), int(REPLAY_PART), int(summary.len() as u32), summary].concat();
    let ghost = |times: &[u32]| {
        let list: Vec<u8> = times.iter().flat_map(|&t| [int(t), int(0)].concat()).collect();
        [int(CHECKPOINTS_PART), b"PIKS".to_vec(), int(list.len() as u32 + 4), int(times.len() as u32), list].concat()
    };
    // Another ghost comes first: its time tells it apart.
    let body = [b"start".to_vec(), ghost(&[5, time + 10]), ghost(checkpoints), b"end".to_vec()].concat();
    let rest = if packed {
        let small = lzokay_native::compress(&body).unwrap();
        [int(body.len() as u32), int(small.len() as u32), small].concat()
    } else {
        body
    };
    let format = if packed { b"BUCR" } else { b"BUUR" };
    [&b"GBX\x06\0"[..], format, &int(0x2407_e000), &int(header.len() as u32), &header, &int(1), &int(0), &rest].concat()
}
