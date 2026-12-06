//! The network troubleshooter: checks, step by step, where the connection
//! to the internet stops, and says what to do about it in plain words.

use std::process::Command;

/// One step of the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub name: &'static str,
    pub ok: bool,
    /// What was found, or what to do when it failed.
    pub detail: String,
}

/// Runs every step until one fails. Takes up to about 15 seconds.
pub fn check() -> Vec<Step> {
    let mut steps = Vec::new();

    let link = crate::system::status().link;
    let connected = !matches!(link, crate::system::Link::Offline | crate::system::Link::Unknown);
    steps.push(Step {
        name: "Connected to a network",
        ok: connected,
        detail: match &link {
            crate::system::Link::Wifi { name } => format!("Wi-Fi \u{201c}{name}\u{201d}"),
            crate::system::Link::Wired => "Network cable".into(),
            _ => "Not connected. Turn Wi-Fi on and choose your network, or plug in a network cable. \
                  If Airplane mode is on, turn it off."
                .into(),
        },
    });
    if !connected {
        return steps;
    }

    let gateway = run(&["ip", "route", "show", "default"]).and_then(|text| parse_gateway(&text));
    let router_ok = gateway.as_deref().is_some_and(ping);
    steps.push(Step {
        name: "Router answers",
        ok: router_ok,
        detail: match (&gateway, router_ok) {
            (Some(ip), true) => format!("The router ({ip}) answers."),
            (Some(ip), false) => format!(
                "The router ({ip}) does not answer. Restart the router (unplug it for 30 seconds), \
                 or move closer to it."
            ),
            (None, _) => {
                "The network gave no router address. Disconnect and connect again, or restart the router."
                    .into()
            }
        },
    });
    if !router_ok && gateway.is_none() {
        return steps;
    }

    let internet = ping("1.1.1.1") || ping("8.8.8.8");
    steps.push(Step {
        name: "Internet reachable",
        ok: internet,
        detail: if internet {
            "The internet answers.".into()
        } else {
            "The router is reached, but not the internet. The internet line may be down: restart \
             the router, or call your internet provider. Some networks (hotels, cafés) need you to \
             sign in on a web page first: open Firefox."
                .into()
        },
    });
    if !internet {
        return steps;
    }

    let names = run(&["timeout", "6", "getent", "hosts", "archlinux.org"]).is_some();
    steps.push(Step {
        name: "Web addresses work (DNS)",
        ok: names,
        detail: if names {
            "Web addresses are found. The internet works.".into()
        } else {
            "The internet answers, but web addresses are not found (DNS). Disconnect and connect \
             again; if it stays, restart the router."
                .into()
        },
    });
    steps
}

/// `default via 192.168.1.1 dev wlan0 proto dhcp ...`
fn parse_gateway(text: &str) -> Option<String> {
    let mut words = text.lines().next()?.split_whitespace();
    words.find(|w| *w == "via")?;
    words.next().map(str::to_string)
}

fn ping(address: &str) -> bool {
    Command::new("ping")
        .args(["-c", "1", "-W", "3", address])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn run(args: &[&str]) -> Option<String> {
    let output = Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The Wi-Fi networks this computer remembers.
pub fn saved_wifi() -> Vec<String> {
    run(&["nmcli", "-t", "-f", "NAME,TYPE", "connection", "show"])
        .map(|text| {
            text.lines()
                .filter_map(|line| line.rsplit_once(':'))
                .filter(|(_, kind)| *kind == "802-11-wireless")
                .map(|(name, _)| name.replace("\\:", ":"))
                .filter(|name| name != "Hotspot")
                .collect()
        })
        .unwrap_or_default()
}

pub fn forget_saved(name: &str) -> Result<(), String> {
    let output = Command::new("nmcli")
        .args(["connection", "delete", "id", name])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_router() {
        assert_eq!(
            parse_gateway("default via 192.168.1.1 dev wlan0 proto dhcp src 192.168.1.5 metric 600\n"),
            Some("192.168.1.1".into())
        );
        assert_eq!(parse_gateway(""), None);
    }
}
