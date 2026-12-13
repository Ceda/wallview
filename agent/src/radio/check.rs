use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

use super::ezsp::{self, EchoReport};
use super::link::{self, Link, Serial};
use super::{FLASH_FILE, MODE_FILE};

const ECHO_ROUNDS: usize = 200;
const HELD_WAIT: Duration = Duration::from_millis(1500);
const RELEASED_WAIT: Duration = Duration::from_millis(1500);
const SAMPLE: Duration = Duration::from_millis(1);

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Counters {
    cts: libc::c_int,
    dsr: libc::c_int,
    rng: libc::c_int,
    dcd: libc::c_int,
    rx: libc::c_int,
    tx: libc::c_int,
    frame: libc::c_int,
    overrun: libc::c_int,
    parity: libc::c_int,
    brk: libc::c_int,
    buf_overrun: libc::c_int,
    reserved: [libc::c_int; 9],
}

fn counters(file: &File) -> io::Result<Counters> {
    let mut counters = Counters::default();
    if unsafe { libc::ioctl(file.as_raw_fd(), libc::TIOCGICOUNT, &mut counters) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(counters)
}

fn errors(before: &Counters, after: &Counters, hardware_flow: bool) -> String {
    let cts = if hardware_flow { format!("CTS changes {}, ", after.cts - before.cts) } else { String::new() };
    format!(
        "{cts}overrun {}, buffer overrun {}, framing {}, parity {}, break {}",
        after.overrun - before.overrun,
        after.buf_overrun - before.buf_overrun,
        after.frame - before.frame,
        after.parity - before.parity,
        after.brk - before.brk
    )
}

fn set_rts(file: &File, raised: bool) -> io::Result<()> {
    let rts: libc::c_int = libc::TIOCM_RTS;
    let request = if raised { libc::TIOCMBIS } else { libc::TIOCMBIC };
    if unsafe { libc::ioctl(file.as_raw_fd(), request, &rts) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn lines(file: &File) -> io::Result<String> {
    let lines = link::modem_lines(file)?;
    let named = [(libc::TIOCM_RTS, "RTS"), (libc::TIOCM_CTS, "CTS"), (libc::TIOCM_DTR, "DTR")];
    let raised: Vec<&str> = named.iter().filter(|(bit, _)| lines & bit != 0).map(|(_, name)| *name).collect();
    Ok(if raised.is_empty() { "none".into() } else { raised.join(" ") })
}

fn refusal() -> Option<String> {
    let mode = fs::read_to_string(MODE_FILE).unwrap_or_default();
    if !matches!(mode.trim(), "" | "off") {
        return Some(format!("Radio mode is {}; set it to Off first", mode.trim()));
    }
    if fs::metadata(FLASH_FILE).is_ok() {
        return Some(format!("{FLASH_FILE} exists: a radio flash is unfinished"));
    }
    None
}

struct HeldReset {
    held_bytes: usize,
    early_answer: bool,
    cts_low_samples: usize,
    cts_changes: usize,
    samples: usize,
    answered: bool,
    delay: Duration,
}

fn reset_held_back(serial: &mut Serial) -> io::Result<HeldReset> {
    set_rts(serial.file(), false)?;
    serial.discard_input();
    serial.send(&ezsp::reset_request())?;
    let mut held = HeldReset { held_bytes: 0, early_answer: false, cts_low_samples: 0, cts_changes: 0, samples: 0, answered: false, delay: Duration::ZERO };
    let mut buffer = [0u8; 256];
    let mut early = ezsp::Decoder::default();
    let mut last_cts = None;
    let deadline = Instant::now() + HELD_WAIT;
    while Instant::now() < deadline {
        let count = serial.receive(&mut buffer, SAMPLE)?;
        held.held_bytes += count;
        held.early_answer |= early.push(&buffer[..count]).contains(&ezsp::Frame::ResetAck);
        let cts = link::clear_to_send(serial.file())?;
        held.samples += 1;
        held.cts_low_samples += usize::from(!cts);
        held.cts_changes += usize::from(last_cts.is_some_and(|last| last != cts));
        last_cts = Some(cts);
    }
    let released = Instant::now();
    set_rts(serial.file(), true)?;
    let mut decoder = ezsp::Decoder::default();
    let deadline = Instant::now() + RELEASED_WAIT;
    while !held.answered && Instant::now() < deadline {
        let count = serial.receive(&mut buffer, SAMPLE)?;
        held.answered = decoder.push(&buffer[..count]).contains(&ezsp::Frame::ResetAck);
    }
    held.delay = released.elapsed();
    Ok(held)
}

fn echo_phase(serial: &mut Serial, hardware_flow: bool) -> io::Result<bool> {
    let name = if hardware_flow { "hardware" } else { "none" };
    println!("echo, flow control {name}: modem lines before {}", lines(serial.file())?);
    link::set_hardware_flow(serial.file(), hardware_flow)?;
    let before = counters(serial.file())?;
    let started = Instant::now();
    let report = ezsp::echo(serial, ECHO_ROUNDS, ezsp::MAX_ECHO)?;
    let elapsed = started.elapsed();
    let after = counters(serial.file())?;
    match report {
        Some(EchoReport { answered, wrong, lost, resets }) => {
            println!(
                "echo, flow control {name}: {answered} answered, {wrong} wrong, {lost} lost of {} sent ({ECHO_ROUNDS} planned), {resets} ASH resets, {:.1} s; {}",
                answered + wrong + lost,
                elapsed.as_secs_f32(),
                errors(&before, &after, hardware_flow)
            );
            Ok(answered == ECHO_ROUNDS)
        }
        None => {
            println!("echo, flow control {name}: the NCP did not answer the ASH reset; {}", errors(&before, &after, hardware_flow));
            Ok(false)
        }
    }
}

fn run() -> io::Result<bool> {
    let mut serial = Serial::open()?;
    println!("port {}: modem lines {}", link::serial_path(), lines(serial.file())?);
    let info = ezsp::probe(&mut serial)?;
    let Some(info) = info else {
        println!("probe: no EZSP answer at 115200");
        return Ok(false);
    };
    println!(
        "probe: EmberZNet {} (EZSP {}), XNCP flow control {}",
        info.stack_version,
        info.protocol,
        match info.flow_control {
            Some(ezsp::FlowControl::Hardware) => "hardware",
            Some(ezsp::FlowControl::Software) => "software",
            None => "not reported",
        }
    );
    let held = reset_held_back(&mut serial)?;
    println!(
        "ASH reset with RTS deasserted: {} bytes from the NCP in {:.1} s{}, CTS deasserted in {} of {} samples, {} CTS changes; after RTS asserted: reset {} in {} ms; modem lines {}",
        held.held_bytes,
        HELD_WAIT.as_secs_f32(),
        if held.early_answer { " including the reset acknowledgement" } else { "" },
        held.cts_low_samples,
        held.samples,
        held.cts_changes,
        if held.answered { "acknowledged" } else { "not acknowledged" },
        held.delay.as_millis(),
        lines(serial.file())?
    );
    let mut passed = held.answered;
    passed &= echo_phase(&mut serial, false)?;
    passed &= echo_phase(&mut serial, true)?;
    link::set_hardware_flow(serial.file(), false)?;
    set_rts(serial.file(), true)?;
    println!("modem lines at the end {}", lines(serial.file())?);
    Ok(passed)
}

pub fn command(arguments: &[String]) -> i32 {
    if !arguments.is_empty() {
        eprintln!("usage: wallview-agent radio-check");
        return 2;
    }
    if let Some(reason) = refusal() {
        eprintln!("radio-check: {reason}");
        return 1;
    }
    match run() {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(error) => {
            eprintln!("radio-check: {}: {error}", link::serial_path());
            1
        }
    }
}
