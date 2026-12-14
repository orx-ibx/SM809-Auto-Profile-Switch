use crate::config::Profile;

pub const REPORT_SIZE: usize = 9;
const PERMUTATION: [usize; 8] = [5, 4, 7, 6, 1, 0, 3, 2];
const KEY: &[u8; 6] = b"FB1570";
const OFFSET: [u8; 8] = [0x25, 0xf6, 0xe4, 0x76, 0x47, 0x54, 0xe6, 0x76];

fn encode(command: u8, argument: u8) -> [u8; REPORT_SIZE] {
    let packet = [
        command,
        argument,
        0,
        0,
        0,
        0,
        0,
        255u8.wrapping_sub(command).wrapping_sub(argument),
    ];
    let mut shuffled = PERMUTATION.map(|index| packet[index]);
    for (byte, key) in shuffled[1..7].iter_mut().zip(KEY) {
        *byte ^= key;
    }
    let rotated = u64::from_be_bytes(shuffled).rotate_left(3).to_be_bytes();
    let mut report = [0; REPORT_SIZE];
    for (output, (value, offset)) in report[1..].iter_mut().zip(rotated.into_iter().zip(OFFSET)) {
        *output = value.wrapping_add(offset);
    }
    report
}

fn decode(report: &[u8]) -> Result<[u8; 8], String> {
    if report.len() != REPORT_SIZE || report[0] != 0 {
        return Err(format!("Unexpected HID feature framing: {report:02X?}"));
    }
    let mut rotated = [0; 8];
    for (output, (value, offset)) in rotated.iter_mut().zip(report[1..].iter().zip(OFFSET)) {
        *output = value.wrapping_sub(offset);
    }
    let mut shuffled = u64::from_be_bytes(rotated).rotate_right(3).to_be_bytes();
    for (byte, key) in shuffled[1..7].iter_mut().zip(KEY) {
        *byte ^= key;
    }
    let mut packet = [0; 8];
    for (index, value) in PERMUTATION.into_iter().zip(shuffled) {
        packet[index] = value;
    }
    Ok(packet)
}

fn selector(report: &[u8]) -> Result<Profile, String> {
    let packet = decode(report)?;
    match packet {
        [0x82, profile @ (1 | 2), 0, 0, 0, 0, 0, 0] => Ok(Profile::try_from(profile).unwrap()),
        _ => Err(format!("Invalid selector response: {packet:02X?}")),
    }
}

pub trait FeatureReports {
    fn send(&mut self, report: &[u8; REPORT_SIZE]) -> Result<(), String>;
    fn receive(&mut self) -> Result<[u8; REPORT_SIZE], String>;
}

#[derive(Clone, Copy, Debug)]
pub enum Operation {
    Read,
    Select(Profile),
    Toggle,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Outcome {
    pub before: Profile,
    pub profile: Profile,
    pub changed: bool,
}

pub fn transaction(
    transport: &mut impl FeatureReports,
    operation: Operation,
    still_current: impl FnOnce() -> bool,
) -> Result<Option<Outcome>, String> {
    let query = |transport: &mut _| -> Result<Profile, String> {
        // One GET immediately consumes the fresh selector response from this query.
        let transport: &mut dyn FeatureReports = transport;
        transport.send(&encode(0x82, 0))?;
        selector(&transport.receive()?)
    };
    let before = query(transport)?;
    let desired = match operation {
        Operation::Read => before,
        Operation::Select(profile) => profile,
        Operation::Toggle => before.other(),
    };
    if !still_current() {
        return Ok(None);
    }
    if before != desired {
        transport
            .send(&encode(0x02, desired.into()))
            .map_err(|error| {
                format!("Select transfer failed. Hardware state uncertain. {error}")
            })?;
        let observed = query(transport).map_err(|error| {
            format!("Select readback failed. Hardware state uncertain. {error}")
        })?;
        if observed != desired {
            return Err(format!(
                "Select readback returned {}, expected {}. Hardware state uncertain.",
                observed.label(),
                desired.label()
            ));
        }
    }
    Ok(Some(Outcome {
        before,
        profile: desired,
        changed: before != desired,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    const QUERY: [u8; 9] = [0, 0x27, 0x27, 0xdd, 0xff, 0xf4, 0xfd, 0x66, 0x76];
    const SELECT_1: [u8; 9] = [0, 0x27, 0x2b, 0xd5, 0xff, 0xe8, 0xfd, 0x66, 0x76];
    const SELECT_2: [u8; 9] = [0, 0x27, 0x2b, 0xad, 0xff, 0x00, 0xfd, 0x66, 0x76];
    const REPLY_1: [u8; 9] = [0, 0x27, 0x28, 0xf5, 0xff, 0xec, 0xfd, 0x66, 0x76];
    const REPLY_2: [u8; 9] = [0, 0x27, 0x28, 0xf5, 0xff, 0x04, 0xfd, 0x66, 0x76];
    const IDLE: [u8; 9] = [0, 0x27, 0x28, 0xf5, 0xff, 0xf0, 0x0d, 0x66, 0x76];

    #[test]
    fn handoff_vectors() {
        for (report, plain) in [
            (QUERY, [0x82, 0, 0, 0, 0, 0, 0, 0x7d]),
            (SELECT_1, [2, 1, 0, 0, 0, 0, 0, 0xfc]),
            (SELECT_2, [2, 2, 0, 0, 0, 0, 0, 0xfb]),
            (REPLY_1, [0x82, 1, 0, 0, 0, 0, 0, 0]),
            (REPLY_2, [0x82, 2, 0, 0, 0, 0, 0, 0]),
            (IDLE, [0; 8]),
        ] {
            assert_eq!(decode(&report).unwrap(), plain);
            if plain[7] != 0 {
                assert_eq!(encode(plain[0], plain[1]), report);
            }
        }
        let mut wrong_id = REPLY_1;
        wrong_id[0] = 1;
        for report in [&IDLE[..], &REPLY_1[1..], &wrong_id[..], &[0; 10]] {
            assert!(selector(report).is_err());
        }
    }

    enum Call {
        Set([u8; 9]),
        Get([u8; 9]),
    }

    struct Script(VecDeque<Call>);
    impl FeatureReports for Script {
        fn send(&mut self, report: &[u8; 9]) -> Result<(), String> {
            assert!(matches!(self.0.pop_front(), Some(Call::Set(expected)) if expected == *report));
            Ok(())
        }
        fn receive(&mut self) -> Result<[u8; 9], String> {
            match self.0.pop_front() {
                Some(Call::Get(report)) => Ok(report),
                _ => panic!("unexpected GET"),
            }
        }
    }

    #[test]
    fn toggle_uses_live_state_and_verifies() {
        use Call::*;
        let mut script = Script(
            [
                Set(QUERY),
                Get(REPLY_2),
                Set(SELECT_1),
                Set(QUERY),
                Get(REPLY_1),
            ]
            .into(),
        );
        let result = transaction(&mut script, Operation::Toggle, || true)
            .unwrap()
            .unwrap();
        assert_eq!(
            result,
            Outcome {
                before: Profile::Two,
                profile: Profile::One,
                changed: true
            }
        );
        assert!(script.0.is_empty());
    }

    #[test]
    fn skips_redundant_and_stale_selects() {
        use Call::*;
        let mut script = Script([Set(QUERY), Get(REPLY_1), Set(QUERY), Get(REPLY_2)].into());
        assert!(
            !transaction(&mut script, Operation::Select(Profile::One), || true)
                .unwrap()
                .unwrap()
                .changed
        );
        assert!(
            transaction(&mut script, Operation::Select(Profile::One), || false)
                .unwrap()
                .is_none()
        );
        assert!(script.0.is_empty());
    }

    #[test]
    fn failed_readback_never_retries_the_write() {
        use Call::*;
        let mut script = Script(
            [
                Set(QUERY),
                Get(REPLY_1),
                Set(SELECT_2),
                Set(QUERY),
                Get(REPLY_1),
            ]
            .into(),
        );
        assert!(transaction(&mut script, Operation::Toggle, || true).is_err());
        assert!(script.0.is_empty());
    }
}
