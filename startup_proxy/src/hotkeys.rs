pub const SCRIPT: &str = "partialscreenhooks_spectator.lua";
const SETUP: &str = "BASE_Initialize();";
const ONCE: &str = "Events.InputActionTriggered.Remove(OnInputActionTriggered); ";

pub fn patch(src: &[u8]) -> Option<Vec<u8>> {
    let mut setups = src.windows(SETUP.len()).enumerate().filter(|(_, w)| *w == SETUP.as_bytes());
    let (at, _) = setups.next()?;
    let event = b"InputActionTriggered";
    if setups.next().is_some() || src.windows(event.len()).any(|w| w == event) {
        return None;
    }
    Some([&src[..at], ONCE.as_bytes(), &src[at..]].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_handler_before_the_second_setup() {
        let src = b"function Initialize()\r\n\tBASE_Initialize();\r\n\tEvents.TurnBegin.Add( OnTurnBegin );\r\nend\r\n";
        let out = patch(src).unwrap();
        assert_eq!(out.len(), src.len() + ONCE.len());
        assert!(String::from_utf8(out.clone()).unwrap().contains("(OnInputActionTriggered); BASE_Initialize();\r\n"));
        assert!(patch(&out).is_none(), "once");
        assert!(patch(b"Initialize()").is_none(), "fixed or changed by the mod");
        assert!(patch(b"BASE_Initialize(); BASE_Initialize();").is_none());
    }

    #[test]
    fn installed_mod() {
        let path = r"C:\Program Files (x86)\Steam\steamapps\workshop\content\289070\1916397407\UI\PartialScreenHooks_Spectator.lua";
        let Ok(src) = std::fs::read(path) else { return };
        assert!(patch(&src).is_some());
    }
}
