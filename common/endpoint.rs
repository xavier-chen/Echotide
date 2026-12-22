use anyhow::{Result, ensure};
use url::{Host, Url};

pub fn endpoint(base: &str) -> Result<Url> {
    let u = Url::parse(base.trim())?;
    let local = matches!(u.host(),Some(Host::Ipv4(ip)) if ip.is_loopback())
        || matches!(u.host(),Some(Host::Ipv6(ip)) if ip.is_loopback());
    ensure!(
        u.host().is_some()
            && (u.scheme() == "https" || (u.scheme() == "http" && local))
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        "请填写 HTTPS 地址或本机 http://127.0.0.1:端口/v1"
    );
    Ok(u)
}
