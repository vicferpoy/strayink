//! Revoke a live source on desktop lock or sleep, including static screens where no new
//! PipeWire frame would otherwise wake the reader.

use futures_lite::StreamExt;
use zbus::{Connection, MatchRule, MessageStream, Proxy, message::Type};

const FREEDESKTOP: &str = "org.freedesktop.ScreenSaver";

pub struct Lock {
    session: MessageStream,
    system: Option<MessageStream>,
    login: Option<zbus::OwnedObjectPath>,
}

async fn signals(bus: &Connection, member: Option<&str>) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder().msg_type(Type::Signal);
    let rule = match member {
        Some(name) => rule.member(name),
        None => rule.sender("org.freedesktop.login1").path_namespace("/org/freedesktop/login1"),
    };
    MessageStream::for_match_rule(rule.build()?, bus, None).await
}

// Do not infer the graphical login from an environment variable or the foreground seat.
// Service-launched apps and nested desktops may have no identifiable login session.
async fn login(bus: &Connection) -> Option<zbus::OwnedObjectPath> {
    let service = "org.freedesktop.login1";
    let manager = Proxy::new(bus, service, "/org/freedesktop/login1", "org.freedesktop.login1.Manager").await.ok()?;
    let path: zbus::OwnedObjectPath = manager.call("GetSessionByPID", &(std::process::id(),)).await.ok()?;
    let session = Proxy::new(bus, service, path.as_str(), "org.freedesktop.login1.Session").await.ok()?;
    let kind: String = session.get_property("Type").await.ok()?;
    (kind == "wayland" && std::env::var("XDG_SESSION_TYPE").ok()? == kind).then_some(path)
}

// GNOME and Cinnamon provide an inhibition proxy without lock state. Normalize both
// MethodError and the typed FDO replies returned by zbus before checking the two exceptions.
fn can_continue(service: &str, active: zbus::Result<bool>) -> bool {
    use zbus::fdo::Error;
    match active.map_err(Error::from) {
        Ok(active) => !active,
        Err(Error::NotSupported(_) | Error::UnknownMethod(_)) => service == FREEDESKTOP,
        Err(_) => false,
    }
}

impl Lock {
    pub async fn subscribe() -> Option<Self> {
        let bus = Connection::session().await.ok()?;
        let session = signals(&bus, Some("ActiveChanged")).await.ok()?;
        let (system, login) = match Connection::system().await {
            Ok(bus) => (Some(signals(&bus, None).await.ok()?), login(&bus).await),
            Err(_) => (None, None),
        };
        let names = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
        for (service, path) in [
            (FREEDESKTOP, "/ScreenSaver"),
            ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
            ("org.xfce.ScreenSaver", "/org/xfce/ScreenSaver"),
            ("org.cinnamon.ScreenSaver", "/org/cinnamon/ScreenSaver"),
        ] {
            if names.name_has_owner(service.try_into().ok()?).await.ok()? {
                let proxy = Proxy::new(&bus, service, path, service).await.ok()?;
                if !can_continue(service, proxy.call("GetActive", &()).await) { return None }
            }
        }
        Some(Self { session, system, login })
    }

    pub async fn locked(&mut self) {
        loop {
            tokio::select! {
                event = self.session.next() => {
                    let Some(Ok(message)) = event else { return };
                    let header = message.header();
                    if header.interface().is_some_and(|s| s.as_str().ends_with(".ScreenSaver"))
                        && message.body().deserialize::<bool>().unwrap_or(true) { return }
                }
                event = async {
                    match &mut self.system {
                        Some(system) => system.next().await,
                        None => std::future::pending().await,
                    }
                } => {
                    let Some(Ok(message)) = event else { return };
                    let header = message.header();
                    match header.member().map(|name| name.as_str()) {
                        Some("Lock") if self.login.as_ref().is_none_or(|login| {
                            header.path().is_none_or(|path| path.as_str() == login.as_str())
                        }) => return,
                        Some("PrepareForSleep" | "PrepareForShutdown") => return,
                        _ => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::{Error, Message};

    #[test]
    fn only_the_inhibition_proxy_can_lack_get_active() {
        let call = Message::method_call("/ScreenSaver", "GetActive").build(&()).unwrap();
        for name in ["org.freedesktop.DBus.Error.NotSupported", "org.freedesktop.DBus.Error.UnknownMethod"] {
            let reply = Message::error(&call.header(), name).build(&"").unwrap();
            let typed = Error::from(reply.clone());
            assert!(matches!(typed, Error::FDO(_)));
            let raw = Error::MethodError(name.try_into().unwrap(), None, reply);
            for error in [typed, raw] {
                assert!(can_continue(FREEDESKTOP, Err(error.clone())));
                for service in ["org.gnome.ScreenSaver", "org.xfce.ScreenSaver", "org.cinnamon.ScreenSaver"] {
                    assert!(!can_continue(service, Err(error.clone())));
                }
            }
        }
        assert!(can_continue(FREEDESKTOP, Ok(false)));
        assert!(!can_continue(FREEDESKTOP, Ok(true)));
        assert!(!can_continue(FREEDESKTOP, Err(zbus::fdo::Error::AccessDenied(String::new()).into())));
        assert!(!can_continue(FREEDESKTOP, Err(zbus::fdo::Error::ServiceUnknown(String::new()).into())));
        assert!(!can_continue(FREEDESKTOP, Err(Error::InvalidReply)));
    }
}
