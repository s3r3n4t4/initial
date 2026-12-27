//! Drivers que Windows Update ofrece. La app nunca descarga ni instala nada.
use super::pnp;
use crate::logic::{civil, newer, title_version};
use crate::model::DriverUpdate;
use windows::Win32::Foundation::VARIANT_BOOL;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::UpdateAgent::*;
use windows::core::{BSTR, Interface, Result};

/// Con `online = false` solo se lee lo que Windows ya encontró: no hay tráfico.
/// Con `online = true` es Windows quien consulta a Microsoft.
pub fn search(online: bool) -> Result<Vec<DriverUpdate>> {
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_ALL)?;
        let searcher = session.CreateUpdateSearcher()?;
        searcher.SetOnline(VARIANT_BOOL::from(online))?;
        let found = searcher.Search(&BSTR::from("IsInstalled=0 and Type='Driver'"))?.Updates()?;
        let mut out = vec![];
        for i in 0..found.Count()? {
            let u = found.get_Item(i)?;
            let title = String::from_utf16_lossy(&u.Title()?);
            let Ok(d) = u.cast::<IWindowsDriverUpdate>() else { continue };
            // Fecha de automatización: días desde 1899-12-30.
            let date = d.DriverVerDate().map(|v| civil(v as i64 - 25_569)).unwrap_or_default();
            out.push(DriverUpdate {
                version: title_version(&title).into(),
                title,
                hw_id: d.DriverHardwareID().map(|b| String::from_utf16_lossy(&b)).unwrap_or_default(),
                date,
                now: None,
                optional: u.DeploymentAction().is_ok_and(|a| a == daOptionalInstallation),
            });
        }
        if !out.is_empty() {
            let ids: Vec<String> = out.iter().map(|u| u.hw_id.clone()).collect();
            for (u, now) in out.iter_mut().zip(pnp::installed(&ids)) {
                u.now = now;
            }
            out.retain(|u| u.now.as_ref().is_none_or(|n| newer(&u.version, n)));
        }
        Ok(out)
    }
}
