//! Bluetooth devices and networks for the quick panel. Windows often takes its time here, so every job has a thread of its own.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher};
use windows::Foundation::Collections::{IIterable, IMapView};
use windows::Foundation::{IReference, TypedEventHandler};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, w};

#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub name: String,
    pub connected: bool,
    /// Has sound, so Windows lets programs connect it. Everything else connects by itself when it is turned on.
    pub sound: bool,
    /// In percent, for what tells it to Windows while it is connected.
    pub battery: Option<u8>,
    container: GUID,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lock {
    Open,
    /// What Windows calls the kind of password and encryption.
    Password(&'static str, &'static str),
    /// Needs more than a password, for example at a company.
    Other,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Network {
    pub name: String,
    ssid: Vec<u8>,
    /// 0 to 100.
    pub signal: u32,
    pub lock: Lock,
    pub connected: bool,
    /// The name under which Windows remembers it. Empty for a new one.
    pub profile: String,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Nearby {
    /// None until somebody has looked.
    pub devices: Option<Vec<Device>>,
    pub networks: Option<Vec<Network>>,
    /// Windows hides the networks from programs that may not know where the computer is.
    pub hidden: bool,
    pub cable: bool,
    /// What went wrong, for the user.
    pub message: &'static str,
}

impl Network {
    pub fn accepts(&self, password: &str) -> bool {
        let long = password.chars().count();
        (8..=63).contains(&long) || long == 64 && password.chars().all(|c| c.is_ascii_hexdigit())
    }
}

pub enum Job {
    Devices,
    Connect(Device, bool),
    Networks { scan: bool },
    Join(Network, String),
    Leave,
}

pub type Shared = Arc<Mutex<Nearby>>;

/// Does the job, looks again and then posts `message` to `window`. WPARAM is 1 after something the user has asked for.
pub fn start(window: HWND, message: u32, shared: Shared, job: Job) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let asked = !matches!(job, Job::Devices | Job::Networks { .. });
        let devices_wanted = matches!(job, Job::Devices | Job::Connect(..));
        let result = match job {
            Job::Connect(device, on) => connect(&device, on),
            Job::Join(network, password) => join(&network, &password),
            Job::Leave => leave(),
            Job::Networks { scan: true } => {
                scan();
                Ok(())
            }
            _ => Ok(()),
        };
        if devices_wanted {
            let devices = devices();
            shared.lock().unwrap().devices = Some(devices);
        } else {
            let (networks, cable) = (networks(), on_cable());
            let mut nearby = shared.lock().unwrap();
            (nearby.hidden, nearby.cable) = (networks.is_err(), cable);
            nearby.networks = Some(networks.unwrap_or_default());
        }
        if asked {
            shared.lock().unwrap().message = result.err().unwrap_or_default();
        }
        _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(asked as usize), LPARAM(0)) };
    });
}

/// Looks every now and then until it is true or the time is up.
fn wait_for(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let began = Instant::now();
    while !done() {
        if began.elapsed() > Duration::from_secs(seconds) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    true
}

// ---------- Bluetooth ----------

fn devices() -> Vec<Device> {
    let sounds: Vec<GUID> = sound_devices().unwrap_or_default().into_iter().map(|s| s.0).collect();
    let mut found: Vec<Device> = vec![];
    for selector in [BluetoothDevice::GetDeviceSelectorFromPairingState(true), BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)].into_iter().flatten() {
        for device in paired(&selector).unwrap_or_default() {
            // The same thing can be there twice, once for each kind of Bluetooth.
            match found.iter_mut().find(|f| f.container == device.container) {
                Some(same) => same.connected |= device.connected,
                None => found.push(Device { sound: sounds.contains(&device.container), ..device }),
            }
        }
    }
    found.iter_mut().filter(|d| d.connected).for_each(|d| d.battery = battery(d.container));
    found.sort_by_key(|d| (!d.connected, d.name.to_lowercase()));
    found
}

fn paired(selector: &HSTRING) -> Result<Vec<Device>> {
    let wanted: IIterable<HSTRING> = vec![HSTRING::from(CONNECTED), HSTRING::from(CONTAINER)].into();
    let found = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(selector, &wanted)?.join()?;
    Ok(found.into_iter().filter_map(|about| {
        let (name, properties) = (about.Name().ok()?.to_string_lossy(), about.Properties().ok()?);
        let container = properties.Lookup(&HSTRING::from(CONTAINER)).and_then(|v| v.cast::<IReference<GUID>>()?.Value()).ok()?;
        (!name.is_empty()).then_some(Device { name, connected: connected(&properties).unwrap_or(false), sound: false, battery: None, container })
    }).collect())
}

const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";

/// None when they do not say.
fn connected(properties: &IMapView<HSTRING, windows::core::IInspectable>) -> Option<bool> {
    properties.Lookup(&HSTRING::from(CONNECTED)).and_then(|v| v.cast::<IReference<bool>>()?.Value()).ok()
}

/// What Windows shows in its own settings. One of the parts of the thing knows it.
fn battery(container: GUID) -> Option<u8> {
    const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
    let selector = HSTRING::from(format!("System.Devices.ContainerId:=\"{{{container:?}}}\""));
    let wanted: IIterable<HSTRING> = vec![HSTRING::from(BATTERY)].into();
    let parts = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&selector, &wanted, DeviceInformationKind::Device).ok()?.join().ok()?;
    parts.into_iter().filter_map(|part| part.Properties().ok()?.Lookup(&HSTRING::from(BATTERY)).ok()?.cast::<IReference<u8>>().ok()?.Value().ok()).find(|percent| *percent <= 100)
}

/// Something that has just been connected: its name and its battery.
pub type Arrived = Arc<Mutex<Vec<(String, Option<u8>)>>>;

/// Puts what connects from now on in `arrived`, and posts `message` to `window` each time.
pub fn watch(window: HWND, message: u32, arrived: Arrived) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // The same thing can be there twice, once for each kind of Bluetooth, and is only told about once.
        let told: Arc<Mutex<HashMap<GUID, Instant>>> = Default::default();
        let tell = move |device: Device| {
            let before = told.lock().unwrap().insert(device.container, Instant::now());
            if before.is_some_and(|at| at.elapsed() < Duration::from_secs(20)) {
                return;
            }
            let arrived = arrived.clone();
            std::thread::spawn(move || {
                _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                // The battery comes a moment after the connection.
                let mut percent = None;
                wait_for(4, || {
                    std::thread::sleep(Duration::from_millis(700));
                    percent = battery(device.container);
                    percent.is_some()
                });
                arrived.lock().unwrap().push((device.name, percent));
                _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            });
        };
        let tell = Arc::new(tell);
        let watchers: Vec<_> = [BluetoothDevice::GetDeviceSelectorFromPairingState(true), BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)].into_iter().flatten().filter_map(|selector| watcher(&selector, tell.clone()).ok()).collect();
        while !watchers.is_empty() {
            std::thread::park(); // they live as long as Glimt
        }
    });
}

fn watcher(selector: &HSTRING, tell: Arc<impl Fn(Device) + Send + Sync + 'static>) -> Result<DeviceWatcher> {
    let wanted: IIterable<HSTRING> = vec![HSTRING::from(CONNECTED), HSTRING::from(CONTAINER)].into();
    let watcher = DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(selector, &wanted)?;
    // What is there at the start is known and not told about.
    let known: Arc<Mutex<HashMap<String, Device>>> = Default::default();
    let (added, removed) = (known.clone(), known.clone());
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, about| {
        if let Some(about) = about.as_ref() {
            let (id, name, properties) = (about.Id()?.to_string_lossy(), about.Name()?.to_string_lossy(), about.Properties()?);
            let container = properties.Lookup(&HSTRING::from(CONTAINER)).and_then(|v| v.cast::<IReference<GUID>>()?.Value())?;
            added.lock().unwrap().insert(id, Device { name, connected: connected(&properties).unwrap_or(false), sound: false, battery: None, container });
        }
        Ok(())
    }))?;
    watcher.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, about| {
        if let Some(about) = about.as_ref() && let Some(now) = connected(&about.Properties()?) {
            let mut known = known.lock().unwrap();
            if let Some(device) = known.get_mut(&about.Id()?.to_string_lossy()) && std::mem::replace(&mut device.connected, now) != now && now && !device.name.is_empty() {
                let device = device.clone();
                drop(known);
                tell(device);
            }
        }
        Ok(())
    }))?;
    // Without this one Windows may tell nothing at all after the start.
    watcher.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, about| {
        if let Some(about) = about.as_ref() {
            removed.lock().unwrap().remove(&about.Id()?.to_string_lossy());
        }
        Ok(())
    }))?;
    watcher.Start()?;
    Ok(watcher)
}

/// Everything with sound, also what is not connected, and the thing it belongs to.
fn sound_devices() -> Result<Vec<(GUID, IMMDevice)>> {
    const CONTAINER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = all.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
        let mut found = vec![];
        for device in (0..list.GetCount()?).filter_map(|i| list.Item(i).ok()) {
            let Ok(mut value) = device.OpenPropertyStore(STGM_READ).and_then(|store| store.GetValue(&CONTAINER)) else { continue };
            let inside = &value.Anonymous.Anonymous;
            if inside.vt == VT_CLSID && !inside.Anonymous.puuid.is_null() {
                found.push((*inside.Anonymous.puuid, device));
            }
            _ = PropVariantClear(&mut value);
        }
        Ok(found)
    }
}

fn connect(device: &Device, on: bool) -> std::result::Result<(), &'static str> {
    let what = if on { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
    let asked = sound_devices().unwrap_or_default().iter().filter(|s| s.0 == device.container).filter(|s| order(&s.1, what, KSPROPERTY_TYPE_GET).is_ok()).count();
    if asked > 0 && wait_for(12, || devices().iter().any(|d| d.container == device.container && d.connected == on)) {
        return Ok(());
    }
    Err(if on { "Den svarar inte. Är den på och i närheten?" } else { "Den ville inte koppla från" })
}

fn order(sound: &IMMDevice, what: KSPROPERTY_BTAUDIO, how: u32) -> Result<u32> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let parts: IDeviceTopology = sound.Activate(CLSCTX_ALL, None)?;
        let id = parts.GetConnector(0)?.GetDeviceIdConnectedTo()?;
        let radio = all.GetDevice(PCWSTR(id.0));
        CoTaskMemFree(Some(id.0 as *const c_void));
        let control: IKsControl = radio?.Activate(CLSCTX_ALL, None)?;
        let (mut order, mut answer, mut size) = (KSIDENTIFIER::default(), 0u32, 0);
        (order.Anonymous.Anonymous.Set, order.Anonymous.Anonymous.Id, order.Anonymous.Anonymous.Flags) = (KSPROPSETID_BtAudio, what.0 as u32, how);
        let room = if how == KSPROPERTY_TYPE_GET { 0 } else { size_of::<u32>() as u32 };
        control.KsProperty(&order, size_of::<KSIDENTIFIER>() as u32, if room == 0 { std::ptr::null_mut() } else { (&raw mut answer).cast() }, room, &mut size)?;
        Ok(answer)
    }
}

// ---------- networks ----------

fn on_cable() -> bool {
    const ETHERNET: u32 = 6;
    NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.NetworkAdapter()?.IanaInterfaceType()).is_ok_and(|kind| kind == ETHERNET)
}

/// The connection to Windows' own Wi-Fi service, and the first adapter.
struct Wlan(HANDLE, GUID);

impl Drop for Wlan {
    fn drop(&mut self) {
        _ = unsafe { WlanCloseHandle(self.0, None) };
    }
}

impl Wlan {
    // shortcut: the first adapter only, add a choice if someone has two
    fn open() -> Option<Self> {
        unsafe {
            let (mut handle, mut version, mut list) = (HANDLE::default(), 0, std::ptr::null_mut());
            if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
                return None;
            }
            let mut wlan = Wlan(handle, GUID::default());
            if WlanEnumInterfaces(handle, None, &mut list) != 0 {
                return None;
            }
            let found = (*list).dwNumberOfItems > 0;
            wlan.1 = (*list).InterfaceInfo[0].InterfaceGuid;
            WlanFreeMemory(list as *const c_void);
            found.then_some(wlan)
        }
    }

    /// The name of the profile in use, and whether the connection is ready.
    fn connection(&self) -> Option<(String, bool)> {
        unsafe {
            let (mut size, mut data) = (0, std::ptr::null_mut());
            if WlanQueryInterface(self.0, &self.1, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None) != 0 {
                return None;
            }
            let now = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
            let answer = (text(&now.strProfileName), now.isState == wlan_interface_state_connected);
            WlanFreeMemory(data);
            Some(answer)
        }
    }
}

fn text(letters: &[u16]) -> String {
    String::from_utf16_lossy(letters.split(|c| *c == 0).next().unwrap_or_default())
}

/// Windows counts the networks nearby as a place. If that is turned off, only asking for them brings up a notice from Windows over everything.
fn place_is_secret() -> bool {
    // For the whole computer, for this user, and for this user's ordinary programs.
    let place = w!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location");
    let programs = w!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\NonPackaged");
    [(HKEY_LOCAL_MACHINE, place), (HKEY_CURRENT_USER, place), (HKEY_CURRENT_USER, programs)].into_iter().any(|(whose, key)| {
        let (mut letters, mut size) = ([0u16; 16], 32);
        unsafe { RegGetValueW(whose, key, w!("Value"), RRF_RT_REG_SZ, None, Some(letters.as_mut_ptr() as *mut c_void), Some(&mut size)) }.is_ok() && text(&letters) == "Deny"
    })
}

/// Asks the adapter to listen. That takes a few seconds, so what it hears shows at a later look.
fn scan() {
    if let Some(wlan) = Wlan::open().filter(|_| !place_is_secret()) {
        unsafe { WlanScan(wlan.0, &wlan.1, None, None, None) };
    }
}

/// The strongest first. An error when Windows keeps them secret.
fn networks() -> std::result::Result<Vec<Network>, ()> {
    let Some(wlan) = Wlan::open() else { return Ok(vec![]) };
    if place_is_secret() {
        return Err(());
    }
    let mut list = std::ptr::null_mut();
    match WIN32_ERROR(unsafe { WlanGetAvailableNetworkList(wlan.0, &wlan.1, 0, None, &mut list) }) {
        ERROR_SUCCESS => {}
        ERROR_ACCESS_DENIED => return Err(()),
        _ => return Ok(vec![]), // for example while the radio is off
    }
    // SAFETY: Windows has put `dwNumberOfItems` networks after each other, and they live until WlanFreeMemory.
    let all = unsafe { std::slice::from_raw_parts(&raw const (*list).Network as *const WLAN_AVAILABLE_NETWORK, (*list).dwNumberOfItems as usize) };
    let found = all.iter().map(|n| {
        let ssid = n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)].to_vec();
        Network {
            name: String::from_utf8_lossy(&ssid).into_owned(),
            ssid,
            signal: n.wlanSignalQuality,
            lock: lock(n.bSecurityEnabled.as_bool(), n.dot11DefaultAuthAlgorithm, n.dot11DefaultCipherAlgorithm),
            connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
            profile: text(&n.strProfileName),
        }
    }).collect();
    unsafe { WlanFreeMemory(list as *const c_void) };
    Ok(tidy(found))
}

/// Networks without a name go, and each name stays once: the one in use or remembered before the others.
fn tidy(mut found: Vec<Network>) -> Vec<Network> {
    found.retain(|n| !n.name.trim_matches('\0').is_empty());
    found.sort_by_key(|n| (!n.connected, n.profile.is_empty(), std::cmp::Reverse(n.signal)));
    let mut seen = vec![];
    found.retain(|n| !seen.contains(&n.ssid) && { seen.push(n.ssid.clone()); true });
    found
}

fn lock(secure: bool, kind: DOT11_AUTH_ALGORITHM, cipher: DOT11_CIPHER_ALGORITHM) -> Lock {
    let cipher = if cipher == DOT11_CIPHER_ALGO_TKIP { "TKIP" } else { "AES" };
    match kind {
        _ if !secure => Lock::Open,
        DOT11_AUTH_ALGO_RSNA_PSK => Lock::Password("WPA2PSK", cipher),
        DOT11_AUTH_ALGO_WPA_PSK => Lock::Password("WPAPSK", cipher),
        DOT11_AUTH_ALGO_WPA3_SAE => Lock::Password("WPA3SAE", "AES"),
        _ => Lock::Other,
    }
}

/// How Windows wants to have a new network described.
fn profile(network: &Network, password: &str) -> Option<String> {
    let safe = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;");
    let hex: String = network.ssid.iter().map(|b| format!("{b:02X}")).collect();
    let (kind, cipher, key) = match network.lock {
        Lock::Open => ("open", "none", String::new()),
        Lock::Password(kind, cipher) => {
            // 64 signs are the key itself instead of a password.
            let sort = if password.len() == 64 { "networkKey" } else { "passPhrase" };
            (kind, cipher, format!("<sharedKey><keyType>{sort}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", safe(password)))
        }
        Lock::Other => return None,
    };
    let name = safe(&network.name);
    // Anybody can give an open network the same name, so Windows may not join one by itself.
    let mode = if network.lock == Lock::Open { "manual" } else { "auto" };
    Some(format!(
        r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode><MSM><security><authEncryption><authentication>{kind}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>"#
    ))
}

fn join(network: &Network, password: &str) -> std::result::Result<(), &'static str> {
    const FAILED: &str = "Det gick inte att ansluta";
    let wlan = Wlan::open().ok_or(FAILED)?;
    let new = network.profile.is_empty();
    let name = if new { &network.name } else { &network.profile };
    let wide = HSTRING::from(name);
    if new {
        let description = profile(network, password).ok_or(FAILED)?;
        if unsafe { WlanSetProfile(wlan.0, &wlan.1, 0, &HSTRING::from(description), PCWSTR::null(), false, None, &mut 0) } != 0 {
            return Err("Windows godtog inte lösenordet");
        }
    }
    let how = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(wide.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() };
    if unsafe { WlanConnect(wlan.0, &wlan.1, &how, None) } == 0 && wait_for(15, || wlan.connection().is_some_and(|(now, ready)| ready && now == *name)) {
        return Ok(());
    }
    if new {
        // Windows would try the wrong password again and again otherwise.
        _ = unsafe { WlanDeleteProfile(wlan.0, &wlan.1, &wide, None) };
        return Err(if network.lock == Lock::Open { FAILED } else { "Det gick inte att ansluta. Kolla lösenordet" });
    }
    Err(FAILED)
}

fn leave() -> std::result::Result<(), &'static str> {
    let wlan = Wlan::open().ok_or("Hittar inget Wi-Fi")?;
    if unsafe { WlanDisconnect(wlan.0, &wlan.1, None) } == 0 && wait_for(5, || wlan.connection().is_none()) { Ok(()) } else { Err("Det gick inte att koppla från") }
}

/// Made up, for the pictures in the tests.
#[cfg(test)]
pub fn made_up() -> Nearby {
    let network = |name: &str, signal, lock, connected, profile: &str| Network { name: name.into(), ssid: name.into(), signal, lock, connected, profile: profile.into() };
    let password = Lock::Password("WPA2PSK", "AES");
    let device = |name: &str, connected, sound| Device { name: name.into(), connected, sound, battery: connected.then_some(82), container: GUID::default() };
    Nearby {
        devices: Some(vec![device("Hörlurar", true, true), device("Högtalare", false, true), device("Handkontroll", false, false)]),
        networks: Some(vec![network("Hemma", 92, password, true, "Hemma"), network("Grannen", 61, password, false, ""), network("Kafé", 38, Lock::Open, false, ""), network("Jobbet", 20, Lock::Other, false, "")]),
        hidden: false,
        cable: true,
        message: "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks_are_listed_once() {
        let network = |name: &str, signal, profile: &str| Network { name: name.into(), ssid: name.into(), signal, lock: Lock::Open, connected: false, profile: profile.into() };
        let found = tidy(vec![network("", 99, ""), network("A", 80, ""), network("B", 90, ""), network("A", 40, "A")]);
        assert_eq!(found.iter().map(|n| (n.name.as_str(), n.profile.as_str())).collect::<Vec<_>>(), [("A", "A"), ("B", "")]);
    }

    #[test]
    fn names_and_passwords_cannot_break_out_of_the_profile() {
        let network = Network { name: "<a>&\"b'".into(), ssid: b"<a>".to_vec(), signal: 1, lock: Lock::Password("WPA2PSK", "AES"), connected: false, profile: String::new() };
        let text = profile(&network, "</keyMaterial>&12").unwrap();
        assert!(text.contains("<name>&lt;a&gt;&amp;&quot;b&apos;</name>") && text.contains("<hex>3C613E</hex>") && text.contains("<keyMaterial>&lt;/keyMaterial&gt;&amp;12</keyMaterial>"));
        assert!(profile(&Network { lock: Lock::Other, ..network }, "").is_none());
    }

    /// Asks whether the things with sound understand the order to connect, without giving it.
    #[test]
    fn sound_devices_answer() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for device in devices().iter().filter(|d| d.sound) {
            for sound in sound_devices().unwrap().iter().filter(|s| s.0 == device.container) {
                println!("understands: {:?}", order(&sound.1, KSPROPERTY_ONESHOT_RECONNECT, KSPROPERTY_TYPE_BASICSUPPORT));
            }
        }
    }

    /// Where Windows says no, the networks count as hidden and nobody asks for them.
    #[test]
    fn a_secret_place_is_left_alone() {
        println!("place is secret: {}", place_is_secret());
        assert!(!place_is_secret() || Wlan::open().is_none() || networks().is_err());
    }

    /// Only looks, so it is safe to run anywhere. Prints how many, never the names.
    #[test]
    #[ignore = "asks the devices of this computer"]
    fn real_batteries() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for d in devices() { println!("device: connected {} sound {} battery {:?}", d.connected, d.sound, battery(d.container)); }
    }

    #[test]
    fn looks_around() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (devices, networks) = (devices(), networks());
        println!("devices {:?}, networks {:?}, cable {}", devices.iter().map(|d| (d.connected, d.sound)).collect::<Vec<_>>(), networks.map(|n| n.iter().map(|n| (n.signal, n.lock, n.connected, !n.profile.is_empty())).collect::<Vec<_>>()), on_cable());
    }
}
