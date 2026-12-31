//! `BEATSEAM_TRUST_PROXY`, in the forms the TypeScript server (Express's `trust proxy`) takes it.

/// The proxies to trust, as the framework names them: addresses, networks, or `*` for whoever is calling.
///
/// A hop count above one has no equivalent. Only the proxy that calls the server is trusted then, so the address
/// seen is the previous proxy's rather than the client's.
pub fn trusted(setting: &str) -> Vec<String> {
    let setting = setting.trim();
    if setting.is_empty() || setting.eq_ignore_ascii_case("false") || setting == "0" {
        return Vec::new();
    }
    if setting.eq_ignore_ascii_case("true") || setting.parse::<u32>().is_ok() {
        return vec!["*".to_owned()];
    }
    setting
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .flat_map(|entry| match entry {
            "loopback" => vec!["127.0.0.0/8", "::1/128"],
            "linklocal" => vec!["169.254.0.0/16", "fe80::/10"],
            "uniquelocal" => vec!["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "fc00::/7"],
            other => vec![other],
        })
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::trusted;

    #[test]
    fn reads_every_form_express_does() {
        assert!(trusted("").is_empty());
        assert!(trusted("0").is_empty());
        assert_eq!(trusted("1"), ["*"]);
        assert_eq!(trusted("true"), ["*"]);
        assert_eq!(trusted("loopback"), ["127.0.0.0/8", "::1/128"]);
        assert_eq!(trusted("10.0.0.1, linklocal"), ["10.0.0.1", "169.254.0.0/16", "fe80::/10"]);
    }
}
