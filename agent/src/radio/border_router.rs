use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const PROGRAM: &str = "/usr/sbin/otbr-agent";
const PROGRAM_ENV: &str = "WALLVIEW_OTBR_AGENT";
const DATA_DIRECTORY: &str = "/data/wallview/thread";
const RUN_DIRECTORY: &str = "/run/wallview";
const PIDFILE: &str = "/run/wallview/otbr-agent.pid";
const NAME: &str = "otbr-agent";
const THREAD_INTERFACE: &str = "wpan0";
const BACKBONE_INTERFACE: &str = "wlan0";
pub const REST_PORT: u16 = 8081;
const LOG_LEVEL: &str = "5";
const IPV6_CONF: &str = "/proc/sys/net/ipv6/conf";
const STOP_LIMIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(50);

pub fn program() -> String {
    std::env::var(PROGRAM_ENV).unwrap_or_else(|_| PROGRAM.to_string())
}

pub fn arguments(serial: &str, hardware_flow: bool) -> Vec<String> {
    let mut radio = format!("spinel+hdlc+uart://{serial}?uart-baudrate=115200&uart-exclusive");
    if hardware_flow {
        radio.push_str("&uart-flow-control");
    }
    let port = REST_PORT.to_string();
    [
        "-I",
        THREAD_INTERFACE,
        "-B",
        BACKBONE_INTERFACE,
        "--data-path",
        DATA_DIRECTORY,
        "--rest-listen-address",
        "0.0.0.0",
        "--rest-listen-port",
        &port,
        "-d",
        LOG_LEVEL,
        &radio,
        &format!("trel://{BACKBONE_INTERFACE}"),
    ]
    .iter()
    .map(|argument| argument.to_string())
    .collect()
}

fn write_ipv6(setting: &str, value: &str) -> io::Result<()> {
    let path = format!("{IPV6_CONF}/{setting}");
    fs::write(&path, value).map_err(|error| io::Error::new(error.kind(), format!("{path}: {error}")))
}

fn enable_ipv6() -> io::Result<()> {
    write_ipv6("default/disable_ipv6", "0")?;
    write_ipv6("all/disable_ipv6", "0")?;
    write_ipv6("all/forwarding", "1")?;
    write_ipv6(&format!("{BACKBONE_INTERFACE}/accept_ra"), "2")?;
    write_ipv6(&format!("{BACKBONE_INTERFACE}/accept_ra_rt_info_max_plen"), "64")
}

fn disable_ipv6() {
    if !Path::new(IPV6_CONF).exists() {
        return;
    }
    for (setting, value) in [("all/forwarding", "0"), ("default/disable_ipv6", "1"), ("all/disable_ipv6", "1")] {
        if let Err(error) = write_ipv6(setting, value) {
            crate::log_warning!("radio: cannot restore IPv6 after the Thread border router: {error}");
        }
    }
}

fn leftover_in(pidfile: &Path, proc: &Path) -> Option<u32> {
    let pid: u32 = fs::read_to_string(pidfile).ok()?.trim().parse().ok().filter(|pid| *pid > 1)?;
    let comm = fs::read_to_string(proc.join(pid.to_string()).join("comm")).ok()?;
    (comm.trim_end() == NAME).then_some(pid)
}

fn wait_for_exit(pid: u32, deadline: Instant) -> bool {
    while leftover_in(Path::new(PIDFILE), Path::new("/proc")) == Some(pid) {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(POLL);
    }
    true
}

pub fn stop_leftover() {
    if let Some(pid) = leftover_in(Path::new(PIDFILE), Path::new("/proc")) {
        crate::log_warning!("radio: stopping otbr-agent {pid} left over from an earlier agent");
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }
        if !wait_for_exit(pid, Instant::now() + STOP_LIMIT) {
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
            if !wait_for_exit(pid, Instant::now() + STOP_LIMIT) {
                crate::log_warning!("radio: otbr-agent {pid} does not exit");
                return;
            }
        }
    }
    let _ = fs::remove_file(PIDFILE);
    disable_ipv6();
}

fn prepare_data() -> io::Result<()> {
    fs::create_dir_all(DATA_DIRECTORY)?;
    fs::set_permissions(DATA_DIRECTORY, fs::Permissions::from_mode(0o700))
}

pub struct BorderRouter {
    child: Child,
    status: Option<ExitStatus>,
}

impl BorderRouter {
    pub fn start(serial: &str, hardware_flow: bool) -> io::Result<BorderRouter> {
        prepare_data()?;
        if let Err(error) = enable_ipv6() {
            disable_ipv6();
            return Err(error);
        }
        let parent = std::process::id();
        let mut command = Command::new(program());
        command.args(arguments(serial, hardware_flow)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit());
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() as u32 != parent {
                    return Err(io::Error::other("the agent has exited"));
                }
                Ok(())
            });
        }
        match command.spawn() {
            Ok(child) => {
                if let Err(error) = fs::create_dir_all(RUN_DIRECTORY).and_then(|()| fs::write(PIDFILE, format!("{}\n", child.id()))) {
                    crate::log_warning!("radio: {PIDFILE}: {error}");
                }
                Ok(BorderRouter { child, status: None })
            }
            Err(error) => {
                disable_ipv6();
                Err(io::Error::new(error.kind(), format!("cannot start {}: {error}", program())))
            }
        }
    }

    pub fn exited(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.status.is_none() {
            self.status = self.child.try_wait()?;
        }
        Ok(self.status)
    }

    fn signal(&self, signal: libc::c_int) {
        unsafe {
            libc::kill(self.child.id() as libc::pid_t, signal);
        }
    }

    fn wait_until(&mut self, deadline: Instant) -> bool {
        loop {
            match self.exited() {
                Ok(Some(_)) => return true,
                Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
                Ok(None) => return false,
                Err(error) => {
                    crate::log_warning!("radio: waiting for otbr-agent: {error}");
                    return false;
                }
            }
        }
    }
}

impl Drop for BorderRouter {
    fn drop(&mut self) {
        if !matches!(self.exited(), Ok(Some(_))) {
            self.signal(libc::SIGTERM);
            if !self.wait_until(Instant::now() + STOP_LIMIT) {
                crate::log_warning!("radio: otbr-agent did not stop within {} s, killing it", STOP_LIMIT.as_secs());
                let _ = self.child.kill();
                match self.child.wait() {
                    Ok(status) => self.status = Some(status),
                    Err(error) => crate::log_warning!("radio: waiting for otbr-agent: {error}"),
                }
            }
        }
        let _ = fs::remove_file(PIDFILE);
        disable_ipv6();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_radio_url_names_the_uart_its_rate_and_the_exclusive_lock() {
        let plain = arguments("/dev/ttyS5", false);
        assert!(plain.contains(&"spinel+hdlc+uart:///dev/ttyS5?uart-baudrate=115200&uart-exclusive".to_string()));
        let flow = arguments("/dev/ttyS5", true);
        assert!(flow.contains(&"spinel+hdlc+uart:///dev/ttyS5?uart-baudrate=115200&uart-exclusive&uart-flow-control".to_string()));
        assert_eq!(plain.last().map(String::as_str), Some("trel://wlan0"));
        let pair = |name: &str| plain.iter().position(|argument| argument == name).map(|index| plain[index + 1].as_str());
        assert_eq!(pair("-I"), Some("wpan0"));
        assert_eq!(pair("-B"), Some("wlan0"));
        assert_eq!(pair("--data-path"), Some("/data/wallview/thread"));
        assert_eq!(pair("--rest-listen-address"), Some("0.0.0.0"));
        assert_eq!(pair("--rest-listen-port"), Some("8081"));
    }

    #[test]
    fn a_leftover_counts_only_when_its_pid_is_a_live_otbr_agent() {
        let root = std::env::temp_dir().join(format!("wallview-otbr-pid-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (pidfile, proc) = (root.join("otbr-agent.pid"), root.join("proc"));
        fs::create_dir_all(proc.join("812")).unwrap();
        assert_eq!(leftover_in(&pidfile, &proc), None);
        fs::write(&pidfile, "812\n").unwrap();
        assert_eq!(leftover_in(&pidfile, &proc), None);
        fs::write(proc.join("812/comm"), "sh\n").unwrap();
        assert_eq!(leftover_in(&pidfile, &proc), None);
        fs::write(proc.join("812/comm"), "otbr-agent\n").unwrap();
        assert_eq!(leftover_in(&pidfile, &proc), Some(812));
        for text in ["0\n", "1\n", "-812\n", "812 1\n", ""] {
            fs::write(&pidfile, text).unwrap();
            assert_eq!(leftover_in(&pidfile, &proc), None, "{text:?}");
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
