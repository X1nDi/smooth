//! Night light uses two nested CloudStore Compact Binary records. Only accept
//! the known layouts, since Windows owns the format and may extend it.
use std::time::Duration;

const HEADER: &[u8] = &[0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6];
const BODY: &[u8] = &[0x43, 0x42, 1, 0];
const ON: &[u8] = &[0x10, 0];
const MANUAL: &[u8] = &[0xd0, 0x0a, 2];
const TIME: &[u8] = &[0xc6, 0x14];

fn number(bytes: &[u8]) -> Option<u64> {
    let (&last, rest) = bytes.split_last()?;
    if !(1..128).contains(&last) || rest.iter().any(|b| *b < 128) {
        return None;
    }
    Some(rest.iter().rev().fold(last as u64, |n, b| n << 7 | (b & 127) as u64))
}

fn put(out: &mut Vec<u8>, mut n: u64) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

pub struct State {
    pub active: bool,
    modified: u64,
}

pub fn parse(data: &[u8]) -> Option<State> {
    let (stamp, rest) = data.strip_prefix(HEADER)?.split_at_checked(5)?;
    let modified = number(stamp)?;
    let (&size, body) = rest.strip_prefix(&[0x2a, 0x2b, 0x0e])?.strip_suffix(&[0; 3])?.split_first()?;
    if body.len() != size as usize {
        return None;
    }
    let body = body.strip_prefix(BODY)?;
    let active = body.starts_with(ON);
    let body = body.strip_prefix(ON).unwrap_or(body);
    // A scheduled transition omits the manual cause.
    let time = body.strip_prefix(MANUAL).unwrap_or(body).strip_prefix(TIME)?.strip_suffix(&[0])?;
    if time.len() != 9 || time[8] != 1 {
        return None;
    }
    number(time)?;
    Some(State { active, modified })
}

impl State {
    pub fn toggled(&self, now: Duration) -> Vec<u8> {
        let mut out = HEADER.to_vec();
        // CloudStore needs a newer timestamp even for rapid clicks.
        put(&mut out, now.as_secs().max(self.modified + 2));
        out.extend([0x2a, 0x2b, 0x0e, 0]);
        let start = out.len();
        out.extend(BODY);
        if !self.active {
            out.extend(ON);
        }
        out.extend(MANUAL);
        out.extend(TIME);
        // FILETIME in 100 ns units since 1601.
        put(&mut out, 116_444_736_000_000_000 + (now.as_nanos() / 100) as u64);
        out.push(0);
        out[start - 1] = (out.len() - start) as u8;
        out.extend([0; 3]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: &[u8] = &[67, 66, 1, 0, 10, 2, 1, 0, 42, 6, 163, 131, 187, 217, 6, 42, 43, 14, 21, 67, 66, 1, 0, 16, 0, 208, 10, 2, 198, 20, 167, 153, 169, 215, 204, 148, 229, 238, 1, 0, 0, 0, 0];

    #[test]
    fn rapid_toggles() {
        let on = parse(ACTIVE).unwrap();
        assert!(on.active);
        let now = Duration::from_secs(on.modified);
        let off = parse(&on.toggled(now)).unwrap();
        assert!(!off.active);
        let back = parse(&off.toggled(now)).unwrap();
        assert!(back.active);
        assert!(back.modified > off.modified && off.modified > on.modified);
    }

    #[test]
    fn scheduled_to_manual() {
        let mut scheduled = ACTIVE.to_vec();
        scheduled.drain(23..28);
        scheduled[18] -= 5;
        let off = parse(&scheduled).unwrap();
        assert!(!off.active);
        let data = off.toggled(Duration::from_secs(off.modified));
        assert_eq!(&data[18..30], &ACTIVE[18..30]);
    }

    #[test]
    fn reject_unknown_data() {
        for end in 0..ACTIVE.len() {
            assert!(parse(&ACTIVE[..end]).is_none());
        }
        for index in [0, 10, 18, 24, 27, 38, 42] {
            let mut bad = ACTIVE.to_vec();
            bad[index] = 127;
            assert!(parse(&bad).is_none());
        }
    }
}
