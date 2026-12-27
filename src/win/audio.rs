//! Salidas y micrófonos: lista, volumen y dispositivo predeterminado.
use super::pnp::{self, BtMap, Node};
use crate::logic;
use crate::model::*;
use std::collections::{BTreeSet, HashMap};
use std::ffi::c_void;
use std::sync::mpsc::Sender;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::*;

const DEVICE_DESC: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
const INTERFACE_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };

/// Interfaz interna de Windows para cambiar el dispositivo predeterminado.
/// No está documentada. El orden de los métodos es parte del contrato.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
    fn get_device_format(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
    fn reset_device_format(&self, id: PCWSTR) -> HRESULT;
    fn set_device_format(&self, id: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
    fn get_processing_period(&self, id: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
    fn set_processing_period(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
    fn get_share_mode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn set_share_mode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn get_property_value(&self, id: PCWSTR, fx: i32, key: *const c_void, value: *mut c_void) -> HRESULT;
    fn set_property_value(&self, id: PCWSTR, fx: i32, key: *const c_void, value: *mut c_void) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    fn set_endpoint_visibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
}
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Avisa que cambió algo del audio. No hace trabajo dentro del aviso de Windows.
#[implement(IMMNotificationClient)]
struct Listener(Sender<()>);

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Avisa al instante si alguien quita el silencio de un micrófono bloqueado.
#[implement(IAudioEndpointVolumeCallback)]
struct MuteWatch(Sender<()>);

impl IAudioEndpointVolumeCallback_Impl for MuteWatch_Impl {
    fn OnNotify(&self, n: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if unsafe { n.as_ref() }.is_some_and(|n| !n.bMuted.as_bool()) {
            let _ = self.0.send(());
        }
        Ok(())
    }
}

/// Vigilancia de un micrófono bloqueado. Termina al soltarla.
pub struct MuteGuard {
    volume: IAudioEndpointVolume,
    watch: IAudioEndpointVolumeCallback,
}

impl Drop for MuteGuard {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.watch) };
    }
}

pub struct Audio {
    changed: Sender<()>,
    list: IMMDeviceEnumerator,
    _listener: IMMNotificationClient,
}

fn text(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    unsafe { store.GetValue(key) }.map(|v| v.to_string()).unwrap_or_default()
}

fn id_of(d: &IMMDevice) -> Option<String> {
    unsafe {
        let p = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

impl Audio {
    pub fn new(changed: Sender<()>) -> Result<Audio> {
        unsafe {
            let list: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let listener: IMMNotificationClient = Listener(changed.clone()).into();
            list.RegisterEndpointNotificationCallback(&listener)?;
            Ok(Audio { changed, list, _listener: listener })
        }
    }

    pub fn devices(&self, bt: &BtMap) -> Vec<Device> {
        let mut out = vec![];
        for flow in [eRender, eCapture] {
            let Ok(all) = (unsafe { self.list.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }) else { continue };
            for i in 0..unsafe { all.GetCount() }.unwrap_or(0) {
                if let Some(d) = unsafe { all.Item(i) }.ok().and_then(|d| describe(&d, flow, bt)) {
                    out.push(d);
                }
            }
        }
        out
    }

    /// Audífonos, bocinas y micrófonos que Windows recuerda y no están conectados.
    pub fn past(&self, bt: &BtMap) -> Vec<Past> {
        let mut out = vec![];
        for flow in [eRender, eCapture] {
            let Ok(all) = (unsafe { self.list.EnumAudioEndpoints(flow, DEVICE_STATE(DEVICE_STATE_NOTPRESENT.0 | DEVICE_STATE_UNPLUGGED.0)) }) else { continue };
            for i in 0..unsafe { all.GetCount() }.unwrap_or(0) {
                let Some(d) = unsafe { all.Item(i) }.ok() else { continue };
                let gone = unsafe { d.GetState() }.is_ok_and(|s| s == DEVICE_STATE_NOTPRESENT);
                let Some(device) = describe(&d, flow, bt) else { continue };
                // Un conector vacío de la PC no es un accesorio anterior, y sin dirección no se podría reconocer al volver.
                let ours = match device.conn {
                    Conn::Virtual | Conn::Internal | Conn::Jack => false,
                    Conn::Bluetooth => logic::bt_address(&device.key).is_some(),
                    _ => gone,
                };
                // Sin fecha, Windows ya borró el accesorio y solo queda un rastro de su salida.
                let seen = Node::find_any(&format!(r"SWD\MMDEVAPI\{}", device.sys_id)).and_then(|n| n.seen());
                if ours && !device.name.is_empty() && seen.is_some() {
                    out.push(Past { seen, device });
                }
            }
        }
        // El modo de llamada de unos audífonos no es otro accesorio.
        out.sort_by_key(|p| p.device.name.ends_with("Hands-Free"));
        for p in &mut out {
            p.device.name = p.device.name.trim_end_matches("Hands-Free").trim().to_string();
        }
        let mut seen = BTreeSet::new();
        out.retain(|p| seen.insert(logic::base(&p.device.key).to_string()));
        out
    }

    /// El dispositivo en uso. `calls`: el de llamadas, que Windows guarda aparte.
    pub fn default_id(&self, input: bool, calls: bool) -> Option<String> {
        let role = if calls { eCommunications } else { eConsole };
        let flow = if input { eCapture } else { eRender };
        unsafe { self.list.GetDefaultAudioEndpoint(flow, role) }.ok().and_then(|d| id_of(&d))
    }

    pub fn set_default(&self, id: &str, calls: bool) -> Result<()> {
        unsafe {
            let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
            let wide = HSTRING::from(id);
            policy.set_default_endpoint(PCWSTR(wide.as_ptr()), eConsole).ok()?;
            policy.set_default_endpoint(PCWSTR(wide.as_ptr()), eMultimedia).ok()?;
            if calls {
                policy.set_default_endpoint(PCWSTR(wide.as_ptr()), eCommunications).ok()?;
            }
        }
        Ok(())
    }

    /// Solo para llamadas, sin tocar lo demás.
    pub fn set_calls(&self, id: &str) -> Result<()> {
        self.set_default_role(id, eCommunications)
    }

    /// Cambia un solo uso del dispositivo, sin tocar los demás.
    pub fn set_default_role(&self, id: &str, role: ERole) -> Result<()> {
        unsafe {
            let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
            policy.set_default_endpoint(PCWSTR(HSTRING::from(id).as_ptr()), role).ok()
        }
    }

    fn volume_of(&self, id: &str) -> Result<IAudioEndpointVolume> {
        unsafe { self.list.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None) }
    }

    /// Silencia todos los micrófonos activos, físicos y virtuales. Devuelve los que
    /// tenían sonido al empezar a vigilarlos y si todos quedaron en silencio.
    pub fn mute_all_mics(&self, guards: &mut HashMap<String, MuteGuard>) -> (Vec<String>, bool) {
        let (mut muted, mut present, mut ok) = (vec![], BTreeSet::new(), true);
        let Ok(all) = (unsafe { self.list.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) }) else { return (muted, false) };
        for i in 0..unsafe { all.GetCount() }.unwrap_or(0) {
            let Some(id) = unsafe { all.Item(i) }.ok().and_then(|d| id_of(&d)) else {
                ok = false;
                continue;
            };
            present.insert(id.clone());
            match self.mute_mic(&id, guards) {
                Ok(true) => muted.push(id),
                Ok(false) => {}
                Err(_) => ok = false,
            }
        }
        guards.retain(|k, _| present.contains(k));
        (muted, ok)
    }

    fn mute_mic(&self, id: &str, guards: &mut HashMap<String, MuteGuard>) -> Result<bool> {
        unsafe {
            // Si ya se vigilaba, reponer el silencio no cambia cómo lo tenía el usuario.
            let first = !guards.contains_key(id);
            if first {
                let volume = self.volume_of(id)?;
                let watch: IAudioEndpointVolumeCallback = MuteWatch(self.changed.clone()).into();
                volume.RegisterControlChangeNotify(&watch)?;
                guards.insert(id.to_string(), MuteGuard { volume, watch });
            }
            let volume = &guards[id].volume;
            if volume.GetMute()?.as_bool() {
                return Ok(false);
            }
            volume.SetMute(true, std::ptr::null())?;
            if volume.GetMute()?.as_bool() { Ok(first) } else { Err(Error::empty()) }
        }
    }

    pub fn muted(&self, id: &str) -> Option<bool> {
        Some(unsafe { self.volume_of(id).ok()?.GetMute().ok()? }.as_bool())
    }

    /// Falla si el micrófono no está conectado.
    pub fn set_mute(&self, id: &str, on: bool) -> Result<()> {
        unsafe { self.volume_of(id)?.SetMute(on, std::ptr::null()) }
    }

    pub fn volume(&self, id: &str) -> Option<u8> {
        let v = unsafe { self.volume_of(id).ok()?.GetMasterVolumeLevelScalar().ok()? };
        Some((v * 100.0).round() as u8)
    }

    /// Hay audífonos que no dejan a Windows mover su volumen: lo aceptan y no pasa nada.
    pub fn fixed_volume(&self, id: &str) -> bool {
        let (mut min, mut max, mut step) = (0.0, 0.0, 0.0);
        self.volume_of(id).is_ok_and(|v| unsafe { v.GetVolumeRange(&mut min, &mut max, &mut step) }.is_ok()) && max <= min
    }

    pub fn set_volume(&self, id: &str, percent: u8) -> Result<()> {
        unsafe { self.volume_of(id)?.SetMasterVolumeLevelScalar(f32::from(percent.min(100)) / 100.0, std::ptr::null()) }
    }
}

fn describe(d: &IMMDevice, flow: EDataFlow, bt: &BtMap) -> Option<Device> {
    let id = id_of(d)?;
    let store = unsafe { d.OpenPropertyStore(STGM_READ) }.ok()?;
    let form = unsafe { store.GetValue(&PKEY_AudioEndpoint_FormFactor) }.ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(10);
    let desc = text(&store, &DEVICE_DESC);
    let full = text(&store, &PKEY_Device_FriendlyName);
    let iface = logic::strip_counter(&text(&store, &INTERFACE_NAME)).to_string();

    let media = Node::find_any(&format!(r"SWD\MMDEVAPI\{id}")).and_then(|n| n.parent());
    let media_id = media.map(|m| m.id().to_ascii_uppercase()).unwrap_or_default();
    let phys = media.and_then(|m| m.physical());
    let internal = media.is_some_and(|m| m.internal());
    let form_is = |f: EndpointFormFactor| form as i32 == f.0;
    let headset = form_is(Headphones) || form_is(Headset) || form_is(Handset);
    let screen = form_is(DigitalAudioDisplayDevice);

    let conn = if screen {
        Conn::Other // El motor lo completa con el monitor del mismo nombre.
    } else if media_id.starts_with("BTH") {
        Conn::Bluetooth
    } else if media_id.starts_with(r"ROOT\") || media_id.starts_with(r"SWD\") || media_id.is_empty() {
        Conn::Virtual
    } else if internal || phys.is_none() {
        // Un conector de la tarjeta de sonido del equipo.
        let low = full.to_lowercase();
        let mic_jack = flow == eCapture && !low.contains("array") && !low.contains("intern");
        if headset || mic_jack { Conn::Jack } else { Conn::Internal }
    } else {
        pnp::connection(&phys?, &iface)
    };
    let kind = match (flow == eCapture, screen, headset) {
        (true, ..) => Kind::Microphone,
        (_, true, _) => Kind::MonitorAudio,
        (_, _, true) => Kind::Headphones,
        _ => Kind::Speakers,
    };
    let name = match conn {
        _ if screen => desc.clone(),
        Conn::Jack => format!("Jack de la PC ({iface})"),
        Conn::Internal | Conn::Virtual => desc.clone(),
        _ => iface.clone(),
    };
    let paired = media.and_then(|m| m.container()).and_then(|c| bt.get(&c)).filter(|_| conn == Conn::Bluetooth);
    let base = match (&phys, conn) {
        (Some(p), _) if !matches!(conn, Conn::Jack | Conn::Internal) => logic::physical_key(&p.id()),
        // El audio Bluetooth cuelga de un servicio; la dirección está en otra parte del mismo accesorio.
        (_, Conn::Bluetooth) => {
            format!("bt:{}", paired.as_ref().and_then(|b| b.address.clone()).unwrap_or_else(|| iface.to_lowercase()))
        }
        _ => format!("{}:{}", iface.to_lowercase(), desc.to_lowercase()),
    };
    let dir = if flow == eCapture { "in" } else { "out" };
    let mut hw_ids = media.map(|m| m.hw_ids()).unwrap_or_default();
    hw_ids.extend(phys.map(|p| p.hw_ids()).unwrap_or_default());
    hw_ids.extend(paired.and_then(|b| b.hw_id.clone()));
    Some(Device {
        key: format!("{dir}:{base}:{form}"),
        sys_id: id,
        name,
        kind,
        conn,
        detail: full,
        battery: paired.and_then(|b| b.battery),
        driver: media.and_then(|m| m.driver()),
        hw_ids,
    })
}
