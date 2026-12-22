//! The Wi-Fi network's name and the mobile hotspot.

use windows::Networking::Connectivity::{ConnectionProfile, NetworkConnectivityLevel, NetworkInformation};
use windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager, TetheringCapability, TetheringOperationStatus, TetheringOperationalState,
};

/// How far a connection reaches.
pub fn reaches(p: &ConnectionProfile) -> NetworkConnectivityLevel {
    p.GetNetworkConnectivityLevel().unwrap_or(NetworkConnectivityLevel::None)
}

/// Every connection that is up, with internet or without.
pub fn connected() -> Vec<ConnectionProfile> {
    let all = NetworkInformation::GetConnectionProfiles().map(|v| v.into_iter().collect::<Vec<_>>()).unwrap_or_default();
    all.into_iter().filter(|p| reaches(p) != NetworkConnectivityLevel::None).collect()
}

pub fn internet() -> Option<ConnectionProfile> {
    NetworkInformation::GetInternetConnectionProfile().ok()
}

/// The connected Wi-Fi network, shown under the Wi-Fi tile like Windows does.
pub fn wifi_name() -> Option<String> {
    let wifi = |p: &ConnectionProfile| p.IsWlanConnectionProfile().unwrap_or(false);
    let p = match internet() {
        Some(p) if reaches(&p) == NetworkConnectivityLevel::InternetAccess => Some(p).filter(wifi),
        // Connected, but without internet (this fork): it has its name too.
        _ => connected().into_iter().find(wifi),
    }?;
    p.ProfileName().ok().map(|s| s.to_string_lossy()).filter(|s| !s.is_empty())
}

fn tethering() -> Option<NetworkOperatorTetheringManager> {
    let p = internet()?;
    let cap = NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&p).ok()?;
    if cap != TetheringCapability::Enabled {
        return None;
    }
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(&p).ok()
}

/// None when this PC (or its current connection) can't share a hotspot.
pub fn hotspot() -> Option<bool> {
    Some(tethering()?.TetheringOperationalState().ok()? == TetheringOperationalState::On)
}

pub fn set_hotspot(on: bool) -> Result<(), String> {
    let m = tethering().ok_or_else(|| k!("Mobile hotspot isn't available on this connection").to_string())?;
    let op = if on { m.StartTetheringAsync() } else { m.StopTetheringAsync() };
    let r = op.and_then(|op| op.join()).map_err(|e| e.message().to_string())?;
    match r.Status() {
        Ok(TetheringOperationStatus::Success) => Ok(()),
        _ => Err(k!("Windows didn't change the mobile hotspot").into()),
    }
}

const MIRACAST_PROTOCOL: &str = "{0407d24e-53de-4c9a-9ba1-9ced54641188}";

/// Wireless displays Windows has found for casting.
pub fn cast_targets() -> Vec<String> {
    let aqs = format!("System.Devices.Aep.ProtocolId:=\"{MIRACAST_PROTOCOL}\"");
    let mut names: Vec<String> = super::bluetooth::aep_find(&aqs, &[])
        .iter()
        .filter_map(|d| d.Name().ok().map(|n| n.to_string_lossy()))
        .filter(|n| !n.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}
