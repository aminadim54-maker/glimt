//! Bluetooth devices and networks for the quick panel. Windows often takes its time here, so every job has a thread of its own.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use crate::view::buds::Shape;
use windows::Devices::Bluetooth::GenericAttributeProfile::{GattCharacteristicUuids, GattServiceUuids};
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::*;
use windows::Foundation::Collections::{IIterable, IMapView};
use windows::Foundation::{IReference, TypedEventHandler};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Networking::{HostName, HostNameType};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{GUID, HSTRING, IInspectable, Interface, PCWSTR, Result, w};

/// In percent. Headphones in two parts may have a battery for each.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Battery {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub whole: Option<u8>,
}

impl Battery {
    /// What runs out first.
    pub fn least(&self) -> u8 {
        self.left.into_iter().chain(self.right).min().or(self.whole).unwrap_or(0)
    }

    /// Both letters are the ones that are printed on headphones everywhere.
    pub fn sides(&self) -> Option<String> {
        let side = |name: &str, percent: Option<u8>| percent.map(|percent| format!("{name} {percent}%"));
        let sides: Vec<_> = side("L", self.left).into_iter().chain(side("R", self.right)).collect();
        (!sides.is_empty()).then(|| sides.join("  "))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub name: String,
    pub connected: bool,
    /// Has sound, so Windows lets programs connect it. Everything else connects by itself when it is turned on.
    pub sound: bool,
    /// In percent, for what tells it to Windows while it is connected.
    pub battery: Option<Battery>,
    /// What a drawing of it looks like.
    pub shape: Shape,
    pub container: GUID,
    /// What Windows calls it, once for each kind of Bluetooth.
    pub ids: Vec<String>,
}

/// Something nearby that is not paired yet.
#[derive(Clone, PartialEq, Debug)]
pub struct Fresh {
    pub name: String,
    id: String,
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
    pub fresh: Option<Vec<Fresh>>,
    /// Windows hides the networks from programs that may not know where the computer is.
    pub hidden: bool,
    pub cable: bool,
    /// The computer's own address on the network in use.
    pub address: String,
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
    Search,
    Pair(Fresh),
    Unpair(Device),
    Networks { scan: bool },
    Join(Network, String),
    Leave,
    Forget(Network),
}

pub type Shared = Arc<Mutex<Nearby>>;

/// Does the job, looks again and then posts `message` to `window`. WPARAM is 1 after something the user has asked for.
pub fn start(window: HWND, message: u32, shared: Shared, job: Job) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let asked = !matches!(job, Job::Devices | Job::Search | Job::Networks { .. });
        let devices_wanted = matches!(job, Job::Devices | Job::Connect(..) | Job::Pair(_) | Job::Unpair(_));
        let search_wanted = matches!(job, Job::Search);
        let result = match job {
            Job::Connect(device, on) => connect(&device, on),
            Job::Join(network, password) => join(&network, &password),
            Job::Leave => leave(),
            Job::Pair(fresh) => pair(&fresh),
            Job::Unpair(device) => unpair(&device),
            Job::Forget(network) => forget(&network),
            Job::Networks { scan: true } => {
                scan();
                Ok(())
            }
            _ => Ok(()),
        };
        if search_wanted {
            let fresh = fresh();
            shared.lock().unwrap().fresh = Some(fresh);
        } else if devices_wanted {
            let devices = devices();
            shared.lock().unwrap().devices = Some(devices);
        } else {
            let (networks, cable, address) = (networks(), on_cable(), address().unwrap_or_default());
            let mut nearby = shared.lock().unwrap();
            (nearby.hidden, nearby.cable, nearby.address) = (networks.is_err(), cable, address);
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
                Some(same) => {
                    same.connected |= device.connected;
                    same.ids.extend(device.ids);
                }
                None => found.push(Device { sound: sounds.contains(&device.container), ..device }),
            }
        }
    }
    found.iter_mut().filter(|d| d.connected).for_each(|d| d.battery = battery(d.container));
    found.iter_mut().for_each(|d| d.shape = Shape::of(&d.name, class(d.container), d.battery));
    found.sort_by_key(|d| (!d.connected, d.name.to_lowercase()));
    found
}

fn paired(selector: &HSTRING) -> Result<Vec<Device>> {
    let wanted: IIterable<HSTRING> = vec![HSTRING::from(CONNECTED), HSTRING::from(CONTAINER)].into();
    let found = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(selector, &wanted)?.join()?;
    Ok(found.into_iter().filter_map(|about| {
        let (name, properties) = (about.Name().ok()?.to_string_lossy(), about.Properties().ok()?);
        let container = properties.Lookup(&HSTRING::from(CONTAINER)).and_then(|v| v.cast::<IReference<GUID>>()?.Value()).ok()?;
        (!name.is_empty()).then_some(Device { name, connected: connected(&properties).unwrap_or(false), sound: false, battery: None, shape: Shape::Other, container, ids: vec![about.Id().ok()?.to_string_lossy()] })
    }).collect())
}

/// What each thing says that it is, as long as Glimt runs, so that the panel does not ask every device again each time.
static CLASSES: LazyLock<Mutex<HashMap<GUID, Option<(i32, i32)>>>> = LazyLock::new(Default::default);

/// The major and minor class that Windows remembers, without connecting. Only for the worker threads, as Windows takes its time.
fn class(container: GUID) -> Option<(i32, i32)> {
    if let Some(known) = CLASSES.lock().unwrap().get(&container) {
        return *known;
    }
    let ask = || -> Result<Option<(i32, i32)>> {
        let classic = paired(&BluetoothDevice::GetDeviceSelectorFromPairingState(true)?)?;
        let Some(device) = classic.into_iter().find(|d| d.container == container) else { return Ok(None) };
        let kind = BluetoothDevice::FromIdAsync(&HSTRING::from(&device.ids[0]))?.join()?.ClassOfDevice()?;
        Ok(Some((kind.MajorClass()?.0, kind.MinorClass()?.0)))
    };
    // After an error it is asked again, but not after "it says nothing".
    let found = ask().ok()?;
    CLASSES.lock().unwrap().insert(container, found);
    found
}

/// What can be paired right now. Windows listens for a while before it answers.
fn fresh() -> Vec<Fresh> {
    let mut found: Vec<Fresh> = vec![];
    for selector in [BluetoothDevice::GetDeviceSelectorFromPairingState(false), BluetoothLEDevice::GetDeviceSelectorFromPairingState(false)].into_iter().flatten() {
        let Ok(all) = DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|a| a.join()) else { continue };
        for about in all {
            let (Ok(name), Ok(id)) = (about.Name(), about.Id()) else { continue };
            let (name, id) = (name.to_string_lossy(), id.to_string_lossy());
            // Many things nearby only send a number. The same thing can be there twice, once for each kind of Bluetooth.
            if !name.trim().is_empty() && found.iter().all(|f| f.name != name) && about.Pairing().and_then(|p| p.CanPair()).unwrap_or(false) {
                found.push(Fresh { name, id });
            }
        }
    }
    found.sort_by_key(|f| f.name.to_lowercase());
    found
}

/// Only what pairs without a code. The click on it is the user's yes.
fn pair(fresh: &Fresh) -> std::result::Result<(), &'static str> {
    let ask = || -> Result<DevicePairingResultStatus> {
        let how = DeviceInformation::CreateFromIdAsync(&HSTRING::from(&fresh.id))?.join()?.Pairing()?.Custom()?;
        how.PairingRequested(&TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(|_, about| about.as_ref().map_or(Ok(()), |about| about.Accept())))?;
        how.PairAsync(DevicePairingKinds::ConfirmOnly)?.join()?.Status()
    };
    match ask() {
        Ok(DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired) => Ok(()),
        _ => Err("Det gick inte. Kräver den en kod, lägg till den i Windows"),
    }
}

fn unpair(device: &Device) -> std::result::Result<(), &'static str> {
    let gone = |id: &String| -> Result<bool> {
        let status = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.join()?.Pairing()?.UnpairAsync()?.join()?.Status()?;
        Ok(matches!(status, DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired))
    };
    // Every one is tried, also when the first does not want to.
    let gone: Vec<bool> = device.ids.iter().map(|id| gone(id).unwrap_or(false)).collect();
    if !gone.is_empty() && gone.into_iter().all(|gone| gone) { Ok(()) } else { Err("Det gick inte att ta bort den") }
}

const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";

/// None when they do not say.
fn connected(properties: &IMapView<HSTRING, windows::core::IInspectable>) -> Option<bool> {
    properties.Lookup(&HSTRING::from(CONNECTED)).and_then(|v| v.cast::<IReference<bool>>()?.Value()).ok()
}

/// The meters in the thing itself, which Windows' own number does not follow. Each side has one and says which it is.
fn meters(container: GUID) -> Option<Battery> {
    let mut found = Battery::default();
    for device in paired(&BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).ok()?).ok()?.into_iter().filter(|d| d.container == container) {
        let Ok(device) = BluetoothLEDevice::FromIdAsync(&HSTRING::from(&device.ids[0])).and_then(|d| d.join()) else { continue };
        // Asking one that is away would wake it up, or take a long time.
        if device.ConnectionStatus() != Ok(BluetoothConnectionStatus::Connected) {
            continue;
        }
        let mut look = || -> Result<()> {
            for service in device.GetGattServicesForUuidAsync(GattServiceUuids::Battery()?)?.join()?.Services()? {
                for meter in service.GetCharacteristicsForUuidAsync(GattCharacteristicUuids::BatteryLevel()?)?.join()?.Characteristics()? {
                    let Ok(value) = meter.ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached).and_then(|v| v.join()?.Value()) else { continue };
                    let percent = DataReader::FromBuffer(&value)?.ReadByte()?;
                    let side = meter.PresentationFormats()?.into_iter().find_map(|format| format.Description().ok()).unwrap_or(0);
                    note(&mut found, side, percent);
                }
            }
            Ok(())
        };
        _ = look();
    }
    (found != Battery::default()).then_some(found)
}

/// A side that lies in its box says nothing or 0. The same side can be told about by both.
fn note(found: &mut Battery, side: u16, percent: u8) {
    const LEFT: u16 = 0x010D; // the numbers of Bluetooth's own list
    const RIGHT: u16 = 0x010E;
    let place = match side {
        LEFT => &mut found.left,
        RIGHT => &mut found.right,
        _ => &mut found.whole,
    };
    if (1..=100).contains(&percent) {
        *place = Some(place.map_or(percent, |before| before.min(percent)));
    }
}

fn battery(container: GUID) -> Option<Battery> {
    meters(container).or_else(|| Some(Battery { whole: Some(told(container)?), ..Default::default() }))
}

/// What Windows remembers. The parts of one thing can say different numbers, and then the lowest promises the least.
fn told(container: GUID) -> Option<u8> {
    const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
    let selector = HSTRING::from(format!("System.Devices.ContainerId:=\"{{{container:?}}}\""));
    let wanted: IIterable<HSTRING> = vec![HSTRING::from(BATTERY)].into();
    let parts = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&selector, &wanted, DeviceInformationKind::Device).ok()?.join().ok()?;
    parts.into_iter().filter_map(|part| part.Properties().ok()?.Lookup(&HSTRING::from(BATTERY)).ok()?.cast::<IReference<u8>>().ok()?.Value().ok()).filter(|percent| *percent <= 100).min()
}

/// What has just been connected or disconnected.
pub type Arrived = Arc<Mutex<Vec<Device>>>;

/// What the watchers have seen, under Windows' own name for each.
type Known = Arc<Mutex<HashMap<String, Device>>>;

fn is_there(known: &HashMap<String, Device>, container: GUID) -> bool {
    known.values().any(|d| d.container == container && d.connected)
}

/// What a change under one name means for the thing. Nothing while its other kind of Bluetooth still holds it, or already did.
fn changed(known: &mut HashMap<String, Device>, id: &str, now: bool) -> Option<Device> {
    let container = known.get(id)?.container;
    let before = is_there(known, container);
    known.get_mut(id)?.connected = now;
    (before != is_there(known, container)).then(|| Device { connected: !before, ..known[id].clone() }).filter(|d| !d.name.is_empty())
}

/// Windows has a name more. What is paired while it is connected has come just now.
fn came(known: &mut HashMap<String, Device>, id: String, device: Device) -> Option<Device> {
    let now = device.connected;
    known.insert(id.clone(), Device { connected: false, ..device });
    changed(known, &id, now)
}

/// Windows has a name less, as when a thing is removed while it is connected.
fn went(known: &mut HashMap<String, Device>, id: &str) -> Option<Device> {
    let news = changed(known, id, false);
    known.remove(id);
    news
}

/// How many times each thing has come or gone, and which of the two was told last.
type Changes = HashMap<GUID, (u32, bool)>;

fn count(changes: &mut Changes, device: &Device) -> u32 {
    let thing = changes.entry(device.container).or_insert((0, !device.connected));
    thing.0 += 1;
    thing.0
}

/// Whether this change is still the latest one and says something new. What jumps between this computer and a phone leaves and comes back in a moment.
fn settles(changes: &mut Changes, device: &Device, number: u32) -> bool {
    let news = changes.get_mut(&device.container).filter(|thing| **thing == (number, !device.connected));
    news.map(|thing| thing.1 = device.connected).is_some()
}

/// Puts what connects or disconnects from now on in `arrived`, and posts `message` to `window` each time.
pub fn watch(window: HWND, message: u32, arrived: Arrived) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // One list for both kinds of Bluetooth, so that a thing that is there twice is only told about once.
        let known = Known::default();
        let changes = Arc::new(Mutex::new(Changes::new()));
        let tell = move |mut device: Device| {
            let (arrived, changes) = (arrived.clone(), changes.clone());
            let number = count(&mut changes.lock().unwrap(), &device);
            std::thread::spawn(move || {
                _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                if device.connected {
                    // The battery comes a moment after the connection.
                    let (mut percent, mut asked) = (None, 0);
                    wait_for(4, || {
                        std::thread::sleep(Duration::from_millis(700));
                        percent = battery(device.container);
                        asked += 1;
                        // Windows' own number is there at once, but not always right. Most things have no other, so it does not wait long for one.
                        percent.is_some_and(|b: Battery| b.sides().is_some() || asked >= 3)
                    });
                    device.battery = percent;
                    device.sound = sound_devices().unwrap_or_default().iter().any(|s| s.0 == device.container);
                } else {
                    std::thread::sleep(Duration::from_secs(2)); // it may be back at once
                }
                if !settles(&mut changes.lock().unwrap(), &device, number) {
                    return;
                }
                device.shape = Shape::of(&device.name, class(device.container), device.battery);
                arrived.lock().unwrap().push(device);
                _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            });
        };
        let tell = Arc::new(tell);
        let watchers: Vec<_> = [BluetoothDevice::GetDeviceSelectorFromPairingState(true), BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)].into_iter().flatten().filter_map(|selector| watcher(&selector, known.clone(), tell.clone()).ok()).collect();
        while !watchers.is_empty() {
            std::thread::park(); // they live as long as Glimt
        }
    });
}

fn watcher(selector: &HSTRING, known: Known, tell: Arc<impl Fn(Device) + Send + Sync + 'static>) -> Result<DeviceWatcher> {
    let wanted: IIterable<HSTRING> = vec![HSTRING::from(CONNECTED), HSTRING::from(CONTAINER)].into();
    let watcher = DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(selector, &wanted)?;
    // What is there at the start is known and not told about.
    let begun = Arc::new(AtomicBool::new(false));
    let begins = begun.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::<DeviceWatcher, IInspectable>::new(move |_, _| {
        begins.store(true, Relaxed);
        Ok(())
    }))?;
    let (added, removed) = (known.clone(), known.clone());
    let (tell_added, tell_removed) = (tell.clone(), tell.clone());
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, about| {
        if let Some(about) = about.as_ref() {
            let (id, name, properties) = (about.Id()?.to_string_lossy(), about.Name()?.to_string_lossy(), about.Properties()?);
            let container = properties.Lookup(&HSTRING::from(CONTAINER)).and_then(|v| v.cast::<IReference<GUID>>()?.Value())?;
            let device = Device { name, connected: connected(&properties).unwrap_or(false), sound: false, battery: None, shape: Shape::Other, container, ids: vec![] };
            let news = came(&mut added.lock().unwrap(), id, device);
            if let Some(device) = news.filter(|_| begun.load(Relaxed)) {
                tell_added(device);
            }
        }
        Ok(())
    }))?;
    watcher.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, about| {
        if let Some(about) = about.as_ref() && let Some(now) = connected(&about.Properties()?) {
            let news = changed(&mut known.lock().unwrap(), &about.Id()?.to_string_lossy(), now);
            if let Some(device) = news {
                tell(device);
            }
        }
        Ok(())
    }))?;
    // Without this one Windows may tell nothing at all after the start.
    watcher.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, about| {
        if let Some(about) = about.as_ref() {
            let news = went(&mut removed.lock().unwrap(), &about.Id()?.to_string_lossy());
            if let Some(device) = news {
                tell_removed(device);
            }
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

fn address() -> Result<String> {
    let adapter = NetworkInformation::GetInternetConnectionProfile()?.NetworkAdapter()?.NetworkAdapterId()?;
    let ours = |name: &HostName| -> Result<bool> { Ok(name.Type()? == HostNameType::Ipv4 && name.IPInformation()?.NetworkAdapter()?.NetworkAdapterId()? == adapter) };
    Ok(NetworkInformation::GetHostNames()?.into_iter().find(|name| ours(name).unwrap_or(false)).map(|name| name.CanonicalName()).transpose()?.unwrap_or_default().to_string_lossy())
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

fn forget(network: &Network) -> std::result::Result<(), &'static str> {
    let wlan = Wlan::open().ok_or("Hittar inget Wi-Fi")?;
    if unsafe { WlanDeleteProfile(wlan.0, &wlan.1, &HSTRING::from(&network.profile), None) } == 0 { Ok(()) } else { Err("Det gick inte att glömma nätverket") }
}

/// Made up, for the pictures in the tests.
#[cfg(test)]
pub fn made_up() -> Nearby {
    let network = |name: &str, signal, lock, connected, profile: &str| Network { name: name.into(), ssid: name.into(), signal, lock, connected, profile: profile.into() };
    let password = Lock::Password("WPA2PSK", "AES");
    let device = |name: &str, connected, sound, shape| Device { name: name.into(), connected, sound, battery: connected.then_some(Battery { left: Some(82), right: Some(64), whole: None }), shape, container: GUID::default(), ids: vec![] };
    Nearby {
        devices: Some(vec![device("Mina hörlurar", true, true, Shape::Buds), device("Högtalare", false, true, Shape::Speaker), device("Handkontroll", false, false, Shape::Other)]),
        networks: Some(vec![network("Hemma", 92, password, true, "Hemma"), network("Grannen", 61, password, false, ""), network("Kafé", 38, Lock::Open, false, ""), network("Jobbet", 20, Lock::Other, false, "")]),
        hidden: false,
        cable: true,
        address: "192.168.1.20".into(),
        fresh: Some(vec![Fresh { name: "Logi MX".into(), id: "1".into() }, Fresh { name: "Högtalare i köket".into(), id: "2".into() }]),
        message: "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_has_its_own_battery() {
        let mut found = Battery::default();
        for (side, percent) in [(0x010D, 80), (0x010E, 63), (0x010D, 79), (0x010E, 0), (0, 255)] {
            note(&mut found, side, percent);
        }
        assert_eq!(found, Battery { left: Some(79), right: Some(63), whole: None });
        assert!(found.least() == 63 && found.sides().as_deref() == Some("L 79%  R 63%"));
        let one = Battery { whole: Some(50), ..Default::default() };
        assert!(one.least() == 50 && one.sides().is_none());
        assert_eq!(Battery { right: Some(40), ..one }.sides().as_deref(), Some("R 40%"), "one of them lies in its box");
    }

    #[test]
    fn both_kinds_of_bluetooth_are_one_thing() {
        let device = || Device { name: "x".into(), connected: false, sound: false, battery: None, shape: Shape::Other, container: GUID::default(), ids: vec![] };
        let mut known = HashMap::from([("classic".to_string(), device()), ("small".to_string(), device())]);
        let mut news = |id, now| changed(&mut known, id, now).map(|d| d.connected);
        let told = [news("classic", true), news("small", true), news("classic", false), news("small", false), news("classic", true), news("unknown", true)];
        assert_eq!(told, [Some(true), None, None, Some(false), Some(true), None]);
        // Paired while it is connected, and removed while it is.
        let (mut known, here) = (HashMap::new(), || Device { connected: true, ..device() });
        assert!(came(&mut known, "classic".into(), here()).is_some_and(|d| d.connected) && came(&mut known, "small".into(), here()).is_none());
        assert!(went(&mut known, "small").is_none() && went(&mut known, "classic").is_some_and(|d| !d.connected) && known.is_empty());
    }

    #[test]
    fn only_what_stays_changed_is_told() {
        let device = |connected| Device { name: "x".into(), connected, sound: true, battery: None, shape: Shape::Buds, container: GUID::from_u128(1), ids: vec![] };
        let (here, gone) = (device(true), device(false));
        let mut all = Changes::new();
        let one = count(&mut all, &here);
        assert!(settles(&mut all, &here, one) && !settles(&mut all, &here, one), "once");
        // Taken by a phone, and given back before the wait was over.
        let (one, two) = (count(&mut all, &gone), count(&mut all, &here));
        assert!(!settles(&mut all, &gone, one) && !settles(&mut all, &here, two), "nothing has changed for the user");
        let one = count(&mut all, &gone);
        assert!(settles(&mut all, &gone, one));
        // The other way round: seen for a moment, and gone before anything was told.
        let (one, two) = (count(&mut all, &here), count(&mut all, &gone));
        assert!(!settles(&mut all, &here, one) && !settles(&mut all, &gone, two));
        // One that was there already when Glimt began.
        let mut all = Changes::new();
        let one = count(&mut all, &gone);
        assert!(settles(&mut all, &gone, one));
    }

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

    /// Only listens. Prints how many, never the names.
    #[test]
    #[ignore = "listens for a while"]
    fn listens_for_new_devices() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let began = Instant::now();
        println!("{} can be paired, after {:?}; an address: {}", fresh().len(), began.elapsed(), address().is_ok_and(|a| a.split('.').count() == 4));
        assert!(pair(&Fresh { name: "x".into(), id: "finns inte".into() }).is_err() && unpair(&Device { name: "x".into(), connected: false, sound: false, battery: None, shape: Shape::Other, container: GUID::default(), ids: vec!["finns inte".into()] }).is_err());
    }

    #[test]
    fn looks_around() {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (devices, networks) = (devices(), networks());
        println!("devices {:?}, networks {:?}, cable {}", devices.iter().map(|d| (d.connected, d.sound)).collect::<Vec<_>>(), networks.map(|n| n.iter().map(|n| (n.signal, n.lock, n.connected, !n.profile.is_empty())).collect::<Vec<_>>()), on_cable());
    }
}
