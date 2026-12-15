use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex};

use base64::Engine;

use super::{mdns, Device, KeySession, KeyStore};
use crate::storage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pairing {
    Paired,
    Unprovisioned,
    Locked,
}

impl Pairing {
    pub fn name(self) -> &'static str {
        match self {
            Self::Paired => "paired",
            Self::Unprovisioned => "unprovisioned",
            Self::Locked => "locked",
        }
    }
}

#[derive(PartialEq)]
enum Startup {
    WaitingForStorage,
    Ready,
    Locked,
}

pub(super) struct Access {
    startup: Mutex<Startup>,
    changed: Condvar,
}

fn settings_directory(path: &Path) -> io::Result<&Path> {
    let directory = path.parent().ok_or_else(|| io::Error::other("missing settings directory"))?;
    let metadata = fs::symlink_metadata(directory)?;
    if !metadata.is_dir() || metadata.dev() != fs::metadata(directory.join(".."))?.dev() {
        return Err(io::Error::other("settings directory is outside the settings volume"));
    }
    Ok(directory)
}

fn check_writable(directory: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).mode(0o600).custom_flags(libc::O_TMPFILE).open(directory)?;
    Ok(())
}

fn read_key(path: &Path) -> io::Result<Option<[u8; 32]>> {
    let directory = settings_directory(path)?;
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            check_writable(directory)?;
            return Ok(None);
        }
        Ok(metadata) if !metadata.is_file() || metadata.mode() & 0o444 == 0 => {
            return Err(io::Error::other("expected a readable regular key file"));
        }
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let file = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)?;
    storage::make_private(path)?;
    let mut text = String::new();
    file.take(65).read_to_string(&mut text)?;
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid API key");
    if text.len() > 64 {
        return Err(invalid());
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| invalid())?;
    let key: [u8; 32] = decoded.try_into().map_err(|_| invalid())?;
    if key == [0; 32] {
        return Err(invalid());
    }
    Ok(Some(key))
}

impl KeyStore {
    pub fn open() -> Self {
        if storage::ready() {
            Self::load(crate::API_KEY)
        } else {
            crate::log_warning!("ESPHome pairing locked: settings storage is not ready");
            Self::waiting(crate::API_KEY)
        }
    }

    pub(super) fn load(path: &str) -> Self {
        let keys = Self::waiting(path);
        keys.read_from_volume();
        keys
    }

    fn waiting(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            key: Arc::new(Mutex::new(None)),
            generation: Arc::new(AtomicU64::new(0)),
            access: Arc::new(Access { startup: Mutex::new(Startup::WaitingForStorage), changed: Condvar::new() }),
            advertisement: Arc::new(Mutex::new(None)),
        }
    }

    fn read_from_volume(&self) {
        let mut startup = self.access.startup.lock().unwrap();
        if *startup != Startup::WaitingForStorage {
            return;
        }
        match read_key(Path::new(&self.path)) {
            Ok(key) => {
                *self.key.lock().unwrap() = key;
                *startup = Startup::Ready;
            }
            Err(error) => {
                *startup = Startup::Locked;
                crate::log_err!("ESPHome pairing locked: cannot load {}: {error}", self.path);
            }
        }
    }

    pub fn pairing(&self) -> Pairing {
        if *self.access.startup.lock().unwrap() != Startup::Ready {
            Pairing::Locked
        } else if self.current().is_some() {
            Pairing::Paired
        } else {
            Pairing::Unprovisioned
        }
    }

    pub(super) fn wait_for_access(&self) {
        if *self.access.startup.lock().unwrap() == Startup::WaitingForStorage {
            storage::wait_until_ready("ESPHome");
            self.read_from_volume();
        }
        let mut startup = self.access.startup.lock().unwrap();
        while *startup != Startup::Ready {
            startup = self.access.changed.wait(startup).unwrap();
        }
    }

    pub(super) fn advertise(&self, device: &Device) {
        let mut advertisement = self.advertisement.lock().unwrap();
        *advertisement = None;
        *advertisement = mdns::Advertisement::start(device, self.current().is_some());
    }

    pub(super) fn remove_pairing(&self, device: &Device, session: KeySession) -> io::Result<()> {
        device.invalidate_sign_in()?;
        self.clear(session)?;
        crate::radio::forget_rest_client();
        device.tokens.sign_out();
        Ok(())
    }

    #[expect(dead_code)]
    pub fn clear_after_local_confirmation(&self, device: &Device) -> io::Result<()> {
        let already_serving = self.confirm_removal(storage::ready(), |session| {
            self.remove_pairing(device, session)?;
            device.restart_kiosk_signed_out();
            Ok(())
        })?;
        if already_serving {
            self.advertise(device);
        }
        Ok(())
    }

    fn confirm_removal(&self, ready: bool, remove: impl FnOnce(KeySession) -> io::Result<()>) -> io::Result<bool> {
        let mut startup = self.access.startup.lock().unwrap();
        if !ready || *startup == Startup::WaitingForStorage {
            return Err(io::Error::other("settings storage is not ready"));
        }
        check_writable(settings_directory(Path::new(&self.path))?)?;
        remove(self.snapshot())?;
        let already_serving = *startup == Startup::Ready;
        *startup = Startup::Ready;
        self.access.changed.notify_all();
        Ok(already_serving)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("wallview-pairing-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn only_a_missing_key_in_a_writable_settings_directory_is_unprovisioned() {
        let directory = scratch("missing");
        let path = directory.join("api.key");
        let load = || KeyStore::load(path.to_str().unwrap());
        assert_eq!(load().pairing(), Pairing::Unprovisioned);
        for data in [b"".as_slice(), b"broken", &[0xff], &[b'x'; 65]] {
            fs::write(&path, data).unwrap();
            assert_eq!(load().pairing(), Pairing::Locked);
        }
        fs::write(&path, base64::engine::general_purpose::STANDARD.encode([9; 32])).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0)).unwrap();
        assert_eq!(load().pairing(), Pairing::Locked);
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(load().pairing(), Pairing::Locked);
        fs::remove_dir_all(&directory).unwrap();
        assert_eq!(load().pairing(), Pairing::Locked);
    }

    #[test]
    fn late_storage_loads_the_existing_pairing_before_serving() {
        let directory = scratch("delayed");
        let path = directory.join("api.key");
        let keys = KeyStore::waiting(path.to_str().unwrap());
        assert_eq!(keys.pairing(), Pairing::Locked);
        assert!(keys.confirm_removal(true, |_| panic!()).is_err());
        fs::write(&path, base64::engine::general_purpose::STANDARD.encode([8; 32])).unwrap();
        keys.read_from_volume();
        assert_eq!(keys.pairing(), Pairing::Paired);
        assert_eq!(keys.current(), Some([8; 32]));
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn local_removal_requires_storage_and_success_before_releasing_the_listener() {
        let directory = scratch("recovery");
        let path = directory.join("api.key");
        fs::write(&path, b"broken").unwrap();
        let keys = KeyStore::load(path.to_str().unwrap());
        let stale = keys.snapshot();
        assert_eq!(keys.pairing(), Pairing::Locked);
        assert!(keys.confirm_removal(false, |_| panic!()).is_err());
        assert!(keys.confirm_removal(true, |_| Err(io::Error::other("cannot clear"))).is_err());
        assert_eq!(keys.pairing(), Pairing::Locked);
        assert_eq!(fs::read(&path).unwrap(), b"broken");
        assert!(!keys.confirm_removal(true, |session| keys.clear(session)).unwrap());
        assert_eq!(keys.pairing(), Pairing::Unprovisioned);
        assert!(!path.exists());
        assert!(keys.store(stale, [8; 32]).is_err());
        keys.store(keys.snapshot(), [8; 32]).unwrap();
        assert_eq!(keys.pairing(), Pairing::Paired);
        assert!(keys.confirm_removal(true, |session| keys.clear(session)).unwrap());
        assert_eq!(keys.pairing(), Pairing::Unprovisioned);
        fs::remove_dir_all(&directory).unwrap();
    }
}
