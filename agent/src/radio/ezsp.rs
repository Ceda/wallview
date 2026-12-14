use std::io;
use std::time::{Duration, Instant};

use super::link::Link;

const FLAG: u8 = 0x7E;
const ESCAPE: u8 = 0x7D;
const XON: u8 = 0x11;
const XOFF: u8 = 0x13;
const SUBSTITUTE: u8 = 0x18;
const CANCEL: u8 = 0x1A;
const RESET: u8 = 0xC0;
const RESET_ACK: u8 = 0xC1;
const ERROR: u8 = 0xC2;
const RESET_TIMEOUT: Duration = Duration::from_secs(3);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
const LEGACY_PROTOCOL: u8 = 4;
const EXTENDED_FROM: u8 = 8;
const VERSION: u16 = 0x0000;
const LAUNCH_STANDALONE_BOOTLOADER: u16 = 0x008F;
const STANDALONE_BOOTLOADER_NORMAL_MODE: u8 = 1;
const CUSTOM_FRAME: u16 = 0x0047;
const GET_VALUE: u16 = 0x00AA;
const VALUE_VERSION_INFO: u8 = 0x11;
const ECHO: u16 = 0x0081;
const SUCCESS: u8 = 0x00;
const XNCP_FROM: u8 = 13;
const SL_STATUS_FROM: u8 = 14;
const SILENT_RESETS: usize = 3;
const XNCP_GET_SUPPORTED_FEATURES: u16 = 0x0000;
const XNCP_GET_FLOW_CONTROL_TYPE: u16 = 0x0004;
const XNCP_FEATURE_FLOW_CONTROL_TYPE: u32 = 1 << 4;
const XNCP_RESPONSE: u16 = 0x8000;
const XNCP_SOFTWARE: u8 = 0x00;
const XNCP_HARDWARE: u8 = 0x01;
pub const MAX_ECHO: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowControl {
    Software,
    Hardware,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub protocol: u8,
    pub stack_version: String,
    pub flow_control: Option<FlowControl>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct EchoReport {
    pub answered: usize,
    pub wrong: usize,
    pub lost: usize,
    pub resets: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    Data { number: u8, payload: Vec<u8> },
    Ack(u8),
    Nak(u8),
    Reset,
    ResetAck,
    Error,
}

pub fn crc(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

fn randomize(data: &mut [u8]) {
    let mut random: u8 = 0x42;
    for byte in data {
        *byte ^= random;
        random = if random & 1 == 0 { random >> 1 } else { (random >> 1) ^ 0xB8 };
    }
}

fn frame(body: Vec<u8>) -> Vec<u8> {
    let mut unstuffed = body;
    let check = crc(&unstuffed);
    unstuffed.extend_from_slice(&check.to_be_bytes());
    let mut encoded = Vec::with_capacity(unstuffed.len() + 4);
    for byte in unstuffed {
        if matches!(byte, FLAG | ESCAPE | XON | XOFF | SUBSTITUTE | CANCEL) {
            encoded.push(ESCAPE);
            encoded.push(byte ^ 0x20);
        } else {
            encoded.push(byte);
        }
    }
    encoded.push(FLAG);
    encoded
}

pub fn encode_data(number: u8, ack: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = vec![((number & 7) << 4) | (ack & 7)];
    let mut data = payload.to_vec();
    randomize(&mut data);
    body.extend_from_slice(&data);
    frame(body)
}

pub fn encode_ack(ack: u8) -> Vec<u8> {
    frame(vec![0x80 | (ack & 7)])
}

pub fn encode_control(control: u8) -> Vec<u8> {
    frame(vec![control])
}

pub fn reset_request() -> Vec<u8> {
    let mut request = vec![CANCEL];
    request.extend_from_slice(&encode_control(RESET));
    request
}

#[cfg(test)]
pub fn encode_reset_ack() -> Vec<u8> {
    frame(vec![RESET_ACK, 0x02, 0x0B])
}

#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
    escaped: bool,
    discard: bool,
}

impl Decoder {
    pub fn push(&mut self, input: &[u8]) -> Vec<Frame> {
        let mut frames = Vec::new();
        for &byte in input {
            match byte {
                CANCEL => {
                    self.buffer.clear();
                    self.escaped = false;
                    self.discard = false;
                }
                SUBSTITUTE => self.discard = true,
                XON | XOFF => {}
                FLAG => {
                    if !self.discard {
                        if let Some(frame) = parse(&self.buffer) {
                            frames.push(frame);
                        }
                    }
                    self.buffer.clear();
                    self.escaped = false;
                    self.discard = false;
                }
                ESCAPE => self.escaped = true,
                _ => {
                    self.buffer.push(if self.escaped { byte ^ 0x20 } else { byte });
                    self.escaped = false;
                }
            }
        }
        frames
    }
}

fn parse(buffer: &[u8]) -> Option<Frame> {
    if buffer.len() < 3 {
        return None;
    }
    let (body, check) = buffer.split_at(buffer.len() - 2);
    if crc(body) != u16::from_be_bytes([check[0], check[1]]) {
        return None;
    }
    let control = body[0];
    if control & 0x80 == 0 {
        let mut payload = body[1..].to_vec();
        randomize(&mut payload);
        return Some(Frame::Data { number: (control >> 4) & 7, payload });
    }
    match control {
        RESET => Some(Frame::Reset),
        RESET_ACK => Some(Frame::ResetAck),
        ERROR => Some(Frame::Error),
        _ if control & 0xE0 == 0x80 => Some(Frame::Ack(control & 7)),
        _ if control & 0xE0 == 0xA0 => Some(Frame::Nak(control & 7)),
        _ => None,
    }
}

fn stack_version(raw: u16, version_info: Option<[u8; 4]>) -> String {
    let reported = [(raw >> 12) as u8, ((raw >> 8) & 0xF) as u8, ((raw >> 4) & 0xF) as u8];
    let parts = match version_info {
        Some(release) if release[..3] == reported => release.to_vec(),
        Some(release) => reported.iter().zip(release).take_while(|(reported, release)| **reported == *release).map(|(part, _)| *part).collect(),
        None => reported.to_vec(),
    };
    if parts.is_empty() {
        return "unknown".into();
    }
    parts.iter().map(u8::to_string).collect::<Vec<_>>().join(".")
}

fn successful_value(response: &[u8], protocol: u8) -> Option<&[u8]> {
    let status_size = if protocol >= SL_STATUS_FROM { 4 } else { 1 };
    let (status, rest) = response.split_at_checked(status_size)?;
    if status.iter().any(|&byte| byte != SUCCESS) {
        return None;
    }
    let (&length, value) = rest.split_first()?;
    (length as usize == value.len()).then_some(value)
}

fn version_info(response: &[u8], protocol: u8) -> Option<[u8; 4]> {
    match successful_value(response, protocol)? {
        &[_, _, major, minor, patch, special, ..] => Some([major, minor, patch, special]),
        _ => None,
    }
}

struct Session<'a> {
    link: &'a mut dyn Link,
    decoder: Decoder,
    next_frame: u8,
    ack: u8,
    sequence: u8,
    protocol: u8,
}

impl<'a> Session<'a> {
    fn reset(link: &'a mut dyn Link) -> io::Result<Option<Session<'a>>> {
        link.discard_input();
        link.send(&reset_request())?;
        let mut session = Session { link, decoder: Decoder::default(), next_frame: 0, ack: 0, sequence: 0, protocol: LEGACY_PROTOCOL };
        let deadline = Instant::now() + RESET_TIMEOUT;
        while let Some(frames) = session.frames_until(deadline)? {
            if frames.contains(&Frame::ResetAck) {
                return Ok(Some(session));
            }
        }
        Ok(None)
    }

    fn frames_until(&mut self, deadline: Instant) -> io::Result<Option<Vec<Frame>>> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        let mut buffer = [0u8; 256];
        let count = self.link.receive(&mut buffer, left.min(Duration::from_millis(100)))?;
        Ok(Some(self.decoder.push(&buffer[..count])))
    }

    fn command(&mut self, frame_id: u16, parameters: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let sequence = self.sequence;
        self.sequence = self.sequence.wrapping_add(1);
        let mut payload = vec![sequence, 0x00];
        if self.protocol >= EXTENDED_FROM {
            payload.push(0x01);
            payload.extend_from_slice(&frame_id.to_le_bytes());
        } else {
            payload.push(frame_id as u8);
        }
        payload.extend_from_slice(parameters);
        let request = encode_data(self.next_frame, self.ack, &payload);
        self.next_frame = (self.next_frame + 1) & 7;
        self.link.send(&request)?;
        let deadline = Instant::now() + COMMAND_TIMEOUT;
        while let Some(frames) = self.frames_until(deadline)? {
            for frame in frames {
                let Frame::Data { number, payload } = frame else {
                    continue;
                };
                self.ack = (number + 1) & 7;
                self.link.send(&encode_ack(self.ack))?;
                if let Some(parameters) = self.response(&payload, sequence, frame_id) {
                    return Ok(Some(parameters));
                }
            }
        }
        Ok(None)
    }

    fn response(&self, payload: &[u8], sequence: u8, frame_id: u16) -> Option<Vec<u8>> {
        if payload.len() < 3 || payload[0] != sequence || payload[1] & 0x80 == 0 {
            return None;
        }
        if self.protocol >= EXTENDED_FROM {
            if payload.len() < 5 || payload[2] & 0x01 == 0 {
                return None;
            }
            return (u16::from_le_bytes([payload[3], payload[4]]) == frame_id).then(|| payload[5..].to_vec());
        }
        (payload[2] as u16 == frame_id).then(|| payload[3..].to_vec())
    }

    fn version(&mut self, desired: u8) -> io::Result<Option<(u8, u16)>> {
        let Some(response) = self.command(VERSION, &[desired])? else {
            return Ok(None);
        };
        if response.len() < 4 {
            return Ok(None);
        }
        Ok(Some((response[0], u16::from_le_bytes([response[2], response[3]]))))
    }

    fn version_info(&mut self) -> io::Result<Option<[u8; 4]>> {
        Ok(self.command(GET_VALUE, &[VALUE_VERSION_INFO])?.and_then(|response| version_info(&response, self.protocol)))
    }

    fn negotiate(&mut self) -> io::Result<Option<(u8, u16)>> {
        let Some((protocol, stack)) = self.version(LEGACY_PROTOCOL)? else {
            return Ok(None);
        };
        self.protocol = protocol;
        if protocol < EXTENDED_FROM {
            return Ok(Some((protocol, stack)));
        }
        self.version(protocol)
    }

    fn xncp(&mut self, command: u16) -> io::Result<Option<Vec<u8>>> {
        let mut request = vec![3];
        request.extend_from_slice(&command.to_le_bytes());
        request.push(SUCCESS);
        Ok(self.command(CUSTOM_FRAME, &request)?.and_then(|response| xncp_reply(&response, self.protocol, command)))
    }

    fn flow_control(&mut self) -> io::Result<Option<FlowControl>> {
        if self.protocol < XNCP_FROM {
            return Ok(None);
        }
        let Some(features) = self.xncp(XNCP_GET_SUPPORTED_FEATURES)? else {
            return Ok(None);
        };
        let [a, b, c, d, ..] = features[..] else {
            return Ok(None);
        };
        if u32::from_le_bytes([a, b, c, d]) & XNCP_FEATURE_FLOW_CONTROL_TYPE == 0 {
            return Ok(None);
        }
        Ok(self.xncp(XNCP_GET_FLOW_CONTROL_TYPE)?.as_deref().and_then(|reply| match reply.first() {
            Some(&XNCP_SOFTWARE) => Some(FlowControl::Software),
            Some(&XNCP_HARDWARE) => Some(FlowControl::Hardware),
            _ => None,
        }))
    }
}

fn xncp_reply(response: &[u8], protocol: u8, command: u16) -> Option<Vec<u8>> {
    match successful_value(response, protocol)? {
        &[low, high, SUCCESS, ref reply @ ..] if u16::from_le_bytes([low, high]) == command | XNCP_RESPONSE => Some(reply.to_vec()),
        _ => None,
    }
}

pub fn probe(link: &mut dyn Link) -> io::Result<Option<Info>> {
    let Some(mut session) = Session::reset(link)? else {
        return Ok(None);
    };
    let Some((protocol, stack)) = session.version(LEGACY_PROTOCOL)? else {
        return Ok(None);
    };
    let mut version_info = None;
    let mut flow_control = None;
    if protocol >= EXTENDED_FROM {
        session.protocol = protocol;
        if session.version(protocol)?.is_some() {
            version_info = session.version_info()?;
            flow_control = session.flow_control()?;
        }
    }
    Ok(Some(Info { protocol, stack_version: stack_version(stack, version_info), flow_control }))
}

fn echo_data(round: usize, size: usize) -> Vec<u8> {
    let mut request = vec![size as u8];
    request.extend((0..size).map(|index| (round * 31 + index * 7) as u8));
    request
}

pub fn echo(link: &mut dyn Link, rounds: usize, size: usize) -> io::Result<Option<EchoReport>> {
    let size = size.min(MAX_ECHO);
    let mut report = EchoReport::default();
    let mut round = 0;
    let mut silent_resets = 0;
    while round < rounds {
        let Some(mut session) = Session::reset(&mut *link)? else {
            return Ok((report.resets > 0).then_some(report));
        };
        report.resets += 1;
        if session.negotiate()?.is_none() {
            return Ok(Some(report));
        }
        let mut answered = false;
        while round < rounds {
            let request = echo_data(round, size);
            round += 1;
            match session.command(ECHO, &request)? {
                Some(response) if response == request => report.answered += 1,
                Some(_) => report.wrong += 1,
                None => {
                    report.lost += 1;
                    break;
                }
            }
            answered = true;
        }
        silent_resets = if answered { 0 } else { silent_resets + 1 };
        if silent_resets == SILENT_RESETS {
            break;
        }
    }
    Ok(Some(report))
}

pub fn launch_bootloader(link: &mut dyn Link) -> io::Result<Result<(), String>> {
    let Some(mut session) = Session::reset(link)? else {
        return Ok(Err("the EmberZNet NCP did not answer the ASH reset".into()));
    };
    if session.negotiate()?.is_none() {
        return Ok(Err("the EmberZNet NCP did not answer the version command".into()));
    }
    match session.command(LAUNCH_STANDALONE_BOOTLOADER, &[STANDALONE_BOOTLOADER_NORMAL_MODE])? {
        None => Ok(Ok(())),
        Some(status) if status.iter().all(|&byte| byte == 0) && !status.is_empty() => Ok(Ok(())),
        Some(status) => Ok(Err(format!("the EmberZNet NCP refused to start the bootloader (status {status:02x?})"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_frames_match_the_ash_specification() {
        assert_eq!(encode_control(RESET), vec![0xC0, 0x38, 0xBC, 0x7E]);
        assert_eq!(encode_reset_ack(), vec![0xC1, 0x02, 0x0B, 0x0A, 0x52, 0x7E]);
    }

    #[test]
    fn data_frames_round_trip_with_stuffing_and_randomisation() {
        let payload: Vec<u8> = (0..=255).collect();
        let encoded = encode_data(5, 3, &payload);
        assert!(!encoded[..encoded.len() - 1].contains(&FLAG));
        let mut decoder = Decoder::default();
        assert_eq!(decoder.push(&encoded), vec![Frame::Data { number: 5, payload }]);
    }

    #[test]
    fn decoder_drops_bad_crc_cancelled_and_substituted_frames() {
        let mut decoder = Decoder::default();
        let mut corrupted = encode_ack(2);
        corrupted[0] ^= 1;
        assert!(decoder.push(&corrupted).is_empty());
        let mut cancelled = vec![0x12, 0x34, CANCEL];
        cancelled.extend_from_slice(&encode_ack(4));
        assert_eq!(decoder.push(&cancelled), vec![Frame::Ack(4)]);
        let mut substituted = vec![0x80, SUBSTITUTE];
        substituted.push(FLAG);
        substituted.extend_from_slice(&[XON]);
        substituted.extend_from_slice(&encode_ack(1));
        assert_eq!(decoder.push(&substituted), vec![Frame::Ack(1)]);
    }

    #[test]
    fn xncp_replies_are_read_with_the_status_width_of_the_protocol() {
        let flow = XNCP_GET_FLOW_CONTROL_TYPE;
        assert_eq!(xncp_reply(&[0, 0, 0, 0, 0x04, 0x04, 0x80, 0x00, 0x01], 19, flow), Some(vec![0x01]));
        assert_eq!(xncp_reply(&[0x00, 0x04, 0x04, 0x80, 0x00, 0x00], 13, flow), Some(vec![0x00]));
        assert_eq!(xncp_reply(&[0x00, 0x04, 0x04, 0x80, 0x00, 0x01], 19, flow), None);
        assert_eq!(xncp_reply(&[0, 0, 0, 0, 0x04, 0x04, 0x80, 0x00, 0x01], 13, flow), None);
        assert_eq!(xncp_reply(&[0x70, 0, 0, 0, 0x00], 19, flow), None);
        assert_eq!(xncp_reply(&[0, 0, 0, 0, 0x04, 0xFF, 0xFF, 0x00, 0x01], 19, flow), None);
        assert_eq!(xncp_reply(&[0, 0, 0, 0, 0x04, 0x04, 0x80, 0x2D, 0x01], 19, flow), None);
        assert_eq!(xncp_reply(&[0, 0, 0, 0, 0x05, 0x04, 0x80, 0x00, 0x01], 19, flow), None);
        assert_eq!(xncp_reply(&[0, 0, 0, 0, 0x07, 0x00, 0x80, 0x00, 0x10, 0, 0, 0], 19, XNCP_GET_SUPPORTED_FEATURES), Some(vec![0x10, 0, 0, 0]));
    }

    #[test]
    fn stack_versions_take_the_fourth_part_only_from_version_info() {
        assert_eq!(stack_version(0x9110, Some([9, 1, 1, 2])), "9.1.1.2");
        assert_eq!(stack_version(0x6A10, Some([6, 10, 1, 0])), "6.10.1.0");
        assert_eq!(stack_version(0x9110, None), "9.1.1");
        assert_eq!(stack_version(0x9112, None), "9.1.1");
        assert_eq!(stack_version(0x9110, Some([9, 2, 0, 0])), "9");
        assert_eq!(stack_version(0x9100, Some([9, 1, 1, 2])), "9.1");
        assert_eq!(stack_version(0x9110, Some([8, 1, 1, 2])), "unknown");
    }

    #[test]
    fn version_info_is_read_with_the_status_width_of_the_protocol() {
        assert_eq!(version_info(&[0, 0, 0, 0, 7, 0x00, 0x00, 9, 1, 1, 2, 0xAA], 19), Some([9, 1, 1, 2]));
        assert_eq!(version_info(&[0x00, 7, 0x34, 0x12, 6, 10, 1, 0, 0xAA], 8), Some([6, 10, 1, 0]));
        assert_eq!(version_info(&[0x00, 7, 0x00, 0x00, 9, 1, 1, 2, 0xAA], 19), None);
        assert_eq!(version_info(&[0, 0, 0, 0, 7, 0x00, 0x00, 9, 1, 1, 2, 0xAA], 13), None);
        assert_eq!(version_info(&[0x0C, 0, 0, 0, 0], 19), None);
        assert_eq!(version_info(&[0, 0, 0, 0, 8, 0x00, 0x00, 9, 1, 1, 2, 0xAA], 19), None);
        assert_eq!(version_info(&[0, 0, 0, 0, 3, 0x00, 0x00, 9], 19), None);
        assert_eq!(version_info(&[0, 0], 19), None);
    }
}
