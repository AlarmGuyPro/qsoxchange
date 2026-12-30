//! TP-Link Tapo smart plugs (the P100, P105, P110 and their kin), switched on the network, as the Tapo app does on
//! the same network: each plug signs in with the Tapo account's email and password, through the `tapo` crate, which
//! speaks each firmware's sign-in (the older one, KLAP, and the newest, TPAP).

use super::PlugConfig;
use serde::Serialize;
use std::time::Duration;

/// How long a plug is given to answer.
const WAIT: Duration = Duration::from_secs(8);

/// A plug: where it is, the name it has in the Tapo app, and whether it's on.
#[derive(Debug, Clone, Serialize)]
pub struct Plug {
    pub address: String,
    pub name: String,
    pub on: bool,
}

/// The plugs' addresses, from a list separated by commas or spaces.
fn addresses(config: &PlugConfig) -> Vec<String> {
    config.addresses.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).map(str::trim).filter(|a| !a.is_empty()).map(String::from).collect()
}

async fn open(config: &PlugConfig, address: &str) -> Result<tapo::PlugHandler, String> {
    tapo::ApiClient::new(config.username.trim(), config.password.as_str())
        .with_timeout(WAIT)
        .p100(address)
        .await
        .map_err(|e| format!("The plug at {address}: {e}"))
}

async fn look(config: &PlugConfig, address: &str) -> Result<Plug, String> {
    let plug = open(config, address).await?;
    let info = plug.get_device_info().await.map_err(|e| format!("The plug at {address}: {e}"))?;
    Ok(Plug { address: address.to_string(), name: info.nickname, on: info.device_on })
}

fn check(config: &PlugConfig) -> Result<Vec<String>, String> {
    let list = addresses(config);
    if list.is_empty() {
        return Err("Set the plug's address first".into());
    }
    if config.username.trim().is_empty() || config.password.is_empty() {
        return Err("Set the Tapo account's email and password first: the plugs sign in with them".into());
    }
    Ok(list)
}

/// Each plug as it is now.
pub async fn read(config: &PlugConfig) -> Result<Vec<Plug>, String> {
    let mut plugs = Vec::new();
    for a in check(config)? {
        plugs.push(look(config, &a).await?);
    }
    Ok(plugs)
}

/// Every plug switched on or off. Each is tried, even when one fails; what became of them is said.
pub async fn switch(config: &PlugConfig, on: bool) -> Result<String, String> {
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for a in check(config)? {
        let r = async {
            let plug = open(config, &a).await?;
            if on { plug.on().await } else { plug.off().await }.map_err(|e| format!("The plug at {a}: {e}"))?;
            let name = plug.get_device_info().await.map(|i| i.nickname).unwrap_or_default();
            Ok::<String, String>(if name.trim().is_empty() { a.clone() } else { name })
        }
        .await;
        match r {
            Ok(name) => done.push(name),
            Err(e) => failed.push(e),
        }
    }
    let word = if on { "on" } else { "off" };
    match (done.is_empty(), failed.is_empty()) {
        (_, true) => Ok(format!("Power {word}: {}", done.join(", "))),
        (true, false) => Err(failed.join("; ")),
        (false, false) => Err(format!("Power {word}: {}; but {}", done.join(", "), failed.join("; "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_what_must_be_set() {
        let mut c = PlugConfig { addresses: "192.168.1.50, 192.168.1.51 ;shack-plug".into(), ..Default::default() };
        assert_eq!(addresses(&c), ["192.168.1.50", "192.168.1.51", "shack-plug"]);
        assert!(check(&c).unwrap_err().contains("email and password"));
        c.username = "me@example.com".into();
        c.password = "secret".into();
        assert_eq!(check(&c).unwrap().len(), 3);
        c.addresses = " , ".into();
        assert!(check(&c).unwrap_err().contains("address"));
    }

    #[test]
    fn a_plug_that_isnt_there_is_said() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let c = PlugConfig { addresses: "127.0.0.1:1".into(), username: "me@example.com".into(), password: "secret".into(), ..Default::default() };
        let e = rt.block_on(switch(&c, false)).unwrap_err();
        assert!(e.starts_with("The plug at 127.0.0.1:1"), "{e}");
    }
}
